use crate::models::*;
use darling::FromGenerics;
use proc_macro2::TokenStream;
use syn::{punctuated::Punctuated, visit::Visit, *};

use super::CustomType;

create_tokenstream_wrapper!(=>ImplGenerics);
create_tokenstream_wrapper!(=>TypeGenerics);
create_tokenstream_wrapper!(=>WhereClause);

#[derive(Clone, Debug, Default)]
pub(crate) struct CustomGenerics {
    original_generics: Generics,
}

impl CustomGenerics {
    pub(crate) fn new(original_generics: Generics) -> Self {
        CustomGenerics { original_generics }
    }

    pub(crate) fn inner(&self) -> &Generics {
        &self.original_generics
    }

    pub(crate) fn params(&self) -> &Punctuated<syn::GenericParam, Token![,]> {
        &self.original_generics.params
    }

    pub(crate) fn split_for_impl(&self) -> (ImplGenerics, TypeGenerics, WhereClause) {
        let filter_static = |param: &GenericParam| match param {
            GenericParam::Lifetime(lifetime_def) => lifetime_def.lifetime.ident != "static",
            _ => true,
        };

        let generics_without_static_in_impl_params = self
            .original_generics
            .clone()
            .params
            .into_iter()
            .filter(filter_static)
            .collect();

        let generics_without_static_in_impl = Generics {
            params: generics_without_static_in_impl_params,
            ..self.original_generics.clone()
        };

        let (impl_gen, ty_gen, wh) = generics_without_static_in_impl.split_for_impl();
        (
            quote!(#impl_gen).into(),
            quote!(#ty_gen).into(),
            quote!(#wh).into(),
        )
    }

    pub(crate) fn to_angle_bracketed(&self) -> AngleBracketedGenericArguments {
        let args = self
            .inner()
            .params
            .iter()
            .map(|param| match param {
                syn::GenericParam::Type(type_param) => {
                    let ident = &type_param.ident;
                    let ty: Type = syn::parse_quote!(#ident);
                    GenericArgument::Type(ty)
                }
                syn::GenericParam::Lifetime(lifetime_def) => {
                    let lifetime = &lifetime_def.lifetime;
                    GenericArgument::Lifetime(Lifetime::new(&lifetime.to_string(), lifetime.span()))
                }
                syn::GenericParam::Const(const_param) => {
                    let ident = &const_param.ident;
                    let ty = &const_param.ty;
                    let expr: Expr = syn::parse_quote!(#ident as #ty);
                    GenericArgument::Const(expr)
                }
            })
            .collect();

        AngleBracketedGenericArguments {
            colon2_token: None,
            lt_token: Token![<](proc_macro2::Span::call_site()),
            args,
            gt_token: Token![>](proc_macro2::Span::call_site()),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StructGenerics(pub CustomGenerics);

impl FromGenerics for StructGenerics {
    /// The model's generics. A const parameter is a spanned error (UMB-029): supporting one would
    /// thread its argument through every generated type, and no model needs one.
    fn from_generics(generics: &Generics) -> darling::Result<Self> {
        if let Some(GenericParam::Const(param)) = generics
            .params
            .iter()
            .find(|param| matches!(param, GenericParam::Const(_)))
        {
            return Err(syn::Error::new_spanned(
                param,
                "a model cannot have const generic parameters; use a type parameter or a \
                 constant instead",
            )
            .into());
        }
        Ok(Self(CustomGenerics::new(generics.clone())))
    }
}

impl std::ops::Deref for StructGenerics {
    type Target = CustomGenerics;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The marker generated types hold for the model's generics, `PhantomData<(fn() -> &'a (), T)>`:
/// a lifetime is held through a function pointer, which is `Send` and `Sync`, so a model with a
/// lifetime stays both (UMB-035).
#[derive(Clone, Debug)]
pub(crate) struct PhantomDataType(Type);

impl ToTokens for PhantomDataType {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        tokens.extend(self.0.to_token_stream());
    }
}

impl StructGenerics {
    pub(crate) fn phantom_marker_type(&self) -> PhantomDataType {
        let args = self
            .to_basic_generics_ref()
            .params
            .iter()
            .map(|param| match param {
                syn::GenericParam::Type(type_param) => {
                    let ident = &type_param.ident;
                    let ty: Type = syn::parse_quote!(#ident);
                    quote!(#ty)
                }
                syn::GenericParam::Lifetime(lifetime_def) => {
                    let lifetime = &lifetime_def.lifetime;
                    quote!(fn() -> & #lifetime ())
                }
                // invariant: `StructGenerics::from_generics` rejects const parameters.
                syn::GenericParam::Const(_) => unreachable!("a model has no const parameters"),
            })
            .collect::<Vec<TokenStream>>();

        let marker = quote! (::std::marker::PhantomData<( #( #args ),* )>);
        let marker: Type = parse_quote!(#marker);
        PhantomDataType(marker)
    }

    pub(crate) fn to_basic_generics_ref(&self) -> &Generics {
        self.0.inner()
    }

    pub(crate) fn split_for_impl(&self) -> (ImplGenerics, TypeGenerics, WhereClause) {
        self.0.split_for_impl()
    }

    pub(crate) fn to_angle_bracketed(&self) -> AngleBracketedGenericArguments {
        self.0.to_angle_bracketed()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FieldGenerics(pub CustomGenerics);

impl FieldGenerics {
    pub(crate) fn into_inner(self) -> CustomGenerics {
        self.0
    }

    pub(crate) fn to_basic_generics_ref(&self) -> &Generics {
        self.0.inner()
    }

    pub(crate) fn to_basic_generics_ref_mut(&mut self) -> &mut Generics {
        &mut self.0.original_generics
    }
}

pub(crate) struct GenericTypeExtractor<'a> {
    pub struct_generics: &'a StructGenerics,
    pub field_generics: FieldGenerics,
}

impl<'a> GenericTypeExtractor<'a> {
    pub(crate) fn sync_field_type_to_current_struct_generics(
        model_attributes: &'a ModelAttributes,
        field_ty: &CustomType,
    ) -> CustomGenerics {
        let mut generics = Self {
            struct_generics: model_attributes.generics(),
            field_generics: FieldGenerics::default(),
        };
        generics.visit_type(field_ty.inner());

        generics.field_generics.into_inner()
    }

    fn add_lifetime_if_not_exists(&mut self, lt: &Lifetime) {
        let lifetime_exists = self
            .field_generics.to_basic_generics_ref()
            .params
            .iter()
            .any(|param| matches!(param, GenericParam::Lifetime(lifetime_def) if lifetime_def.lifetime == *lt));

        if !lifetime_exists {
            self.field_generics
                .to_basic_generics_ref_mut()
                .params
                .push(GenericParam::Lifetime(LifetimeParam {
                    attrs: Vec::new(),
                    lifetime: lt.clone(),
                    colon_token: None,
                    bounds: syn::punctuated::Punctuated::new(),
                }));
        }
    }
}

impl<'a> Visit<'a> for GenericTypeExtractor<'a> {
    // Visit types and extract generics
    fn visit_type_path(&mut self, i: &'a TypePath) {
        for segment in &i.path.segments {
            // Check if segment matches a generic parameter of the struct
            if let Some(gen_param) = self.struct_generics.params().iter().find(|param| {
                matches!(param, GenericParam::Type(type_param) if segment.ident == type_param.ident)
            }) {
                self.field_generics.to_basic_generics_ref_mut().params.push(gen_param.clone());

                // Handle constraints on the generic parameter
                if let Some(where_clause) = &self.struct_generics.to_basic_generics_ref().where_clause {
                    for predicate in &where_clause.predicates {
                        if let WherePredicate::Type(predicate_type) = predicate
                            && let syn::Type::Path(type_path) = &predicate_type.bounded_ty
                            && type_path.path.is_ident(&segment.ident)
                        {
                            self.field_generics.to_basic_generics_ref_mut().make_where_clause().predicates.push(predicate.clone());
                        }
                    }
                }
            }
            if let PathArguments::AngleBracketed(args) = &segment.arguments {
                for arg in &args.args {
                    if let syn::GenericArgument::Lifetime(lt) = arg {
                        self.add_lifetime_if_not_exists(lt);
                    }
                }
            }
        }

        // default visitation of this type path
        syn::visit::visit_type_path(self, i);
    }
    // Visit tuple types like (T, U, V)
    fn visit_type_tuple(&mut self, i: &'a TypeTuple) {
        for elem in &i.elems {
            self.visit_type(elem);
        }
        syn::visit::visit_type_tuple(self, i);
    }

    // Visit array types like [T; N]
    fn visit_type_array(&mut self, i: &'a TypeArray) {
        self.visit_type(&i.elem);
        syn::visit::visit_type_array(self, i);
    }

    // Visit slice types like [T]
    fn visit_type_slice(&mut self, i: &'a TypeSlice) {
        self.visit_type(&i.elem);
        syn::visit::visit_type_slice(self, i);
    }

    // Visit raw pointer types like *const T and *mut T
    fn visit_type_ptr(&mut self, i: &'a TypePtr) {
        self.visit_type(&i.elem);
        syn::visit::visit_type_ptr(self, i);
    }

    // Visit reference types like &T and &mut T
    fn visit_type_reference(&mut self, i: &'a TypeReference) {
        if let Some(lifetime) = &i.lifetime {
            self.add_lifetime_if_not_exists(lifetime);
        }
        syn::visit::visit_type_reference(self, i);
    }

    // Visit impl Trait types used in return position or as standalone types
    fn visit_type_impl_trait(&mut self, i: &'a TypeImplTrait) {
        for bound in &i.bounds {
            self.visit_type_param_bound(bound);
        }
        syn::visit::visit_type_impl_trait(self, i);
    }

    // Visit grouped types, which are used to control the order of evaluation in complex type expressions
    fn visit_type_group(&mut self, i: &'a TypeGroup) {
        self.visit_type(&i.elem);
        syn::visit::visit_type_group(self, i);
    }
}
