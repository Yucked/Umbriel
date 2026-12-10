use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Meta, Token, punctuated::Punctuated};

use crate::{helpers::option_tokens, models::*};

/// Expands `#[umbriel::model(node | edge | view | object, table = "…", value = manual)]`.
///
/// The struct gains the SDK's `SurrealValue` derive (unless `value = manual`) and the hidden
/// `ModelCodegen` derive, which receives the model kind and table as `#[orm(..)]`.
pub(crate) fn model_attribute(args: TokenStream, item: &TokenStream) -> TokenStream {
    match expand_model_attribute(args, item) {
        Ok(tokens) => tokens,
        Err(error) => {
            let error = error.to_compile_error();
            quote!(#error #item)
        }
    }
}

fn expand_model_attribute(args: TokenStream, item: &TokenStream) -> syn::Result<TokenStream> {
    let crate_name = get_crate_name();
    let args = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;

    let mut kind = None;
    let mut table = None;
    let mut table_prefix = None;
    let mut manual_value = false;
    for arg in &args {
        match arg {
            Meta::Path(path)
                if path.is_ident("node")
                    || path.is_ident("edge")
                    || path.is_ident("view")
                    || path.is_ident("object") =>
            {
                if kind.replace(path.clone()).is_some() {
                    return Err(syn::Error::new_spanned(
                        path,
                        "a model is exactly one of `node`, `edge`, `view` or `object`",
                    ));
                }
            }
            Meta::NameValue(name_value) if name_value.path.is_ident("table") => {
                table = Some(name_value.value.clone());
            }
            Meta::NameValue(name_value) if name_value.path.is_ident("table_prefix") => {
                table_prefix = Some(name_value.value.clone());
            }
            Meta::NameValue(name_value) if name_value.path.is_ident("value") => {
                match &name_value.value {
                    Expr::Path(path) if path.path.is_ident("manual") => manual_value = true,
                    value => {
                        return Err(syn::Error::new_spanned(
                            value,
                            "the only `value` setting is `manual`, for a hand-written `SurrealValue`",
                        ));
                    }
                }
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "expected `node`, `edge`, `view` or `object`, `table = \"…\"`, \
                     `table_prefix = \"…\"` or `value = manual`",
                ));
            }
        }
    }

    let kind = kind.ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "expected the model kind: `node`, `edge`, `view` or `object`",
        )
    })?;
    let table = table.map(|table| quote!(, table = #table));
    let table_prefix = table_prefix.map(|prefix| quote!(, table_prefix = #prefix));

    // `SurrealValue` names its runtime through the consumer's own path to Umbriel, so a
    // renamed dependency works without a direct `surrealdb` dependency. The derive writes
    // `impl SurrealValue for …` unqualified, so the trait is brought into scope through a glob:
    // an explicit import of it shadows the glob, and repeated globs name the same trait.
    let (surreal_value_scope, surreal_value) = if manual_value {
        (None, None)
    } else {
        let types_path = quote!(#crate_name::types).to_string();
        (
            Some(quote!(
                #[allow(unused_imports)]
                use #crate_name::__private::surreal_value::*;
            )),
            Some(quote!(
                #[derive(#crate_name::types::SurrealValue)]
                #[surreal(crate = #types_path)]
            )),
        )
    };

    Ok(quote!(
        #surreal_value_scope
        #surreal_value
        #[derive(#crate_name::__private::ModelCodegen)]
        #[orm(#kind #table #table_prefix)]
        #item
    ))
}

/// What a model whose derive failed still implements, beside the derive's error: a stub
/// `SchemaGetter` for any struct, whose schema is `()`, and a stub `Model` for a struct with an
/// `id` (a node, edge or view), so its `RecordId<Self>` field and code naming the model or
/// getting its schema raise no errors of their own (UMB-042). Nothing else is generated.
pub(crate) fn failed_model_stub(input: &syn::DeriveInput) -> TokenStream {
    let syn::Data::Struct(data) = &input.data else {
        return TokenStream::new();
    };
    let crate_name = get_crate_name();
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    // invariant: the derive's error fails the crate's compilation, so no stub method runs.
    let unreachable = quote!(::std::unreachable!(
        "`{}` failed to derive",
        ::std::stringify!(#ident)
    ));
    let schema_getter = quote!(
        impl #impl_generics #crate_name::SchemaGetter for #ident #ty_generics #where_clause {
            type Schema = ();

            fn schema() -> Self::Schema {
                #unreachable
            }

            fn schema_prefixed(_prefix: impl ::std::convert::Into<#crate_name::Field>) -> Self::Schema {
                #unreachable
            }
        }
    );
    let has_id = data
        .fields
        .iter()
        .any(|field| field.ident.as_ref().is_some_and(|ident| ident == "id"));
    if !has_id {
        return schema_getter;
    }
    quote!(
        #schema_getter

        impl #impl_generics #crate_name::Model for #ident #ty_generics #where_clause {
            type StructRenamedCreator = ();
            const TABLE: &'static str = "";
            const TABLE_PREFIX: ::std::option::Option<&'static str> = ::std::option::Option::None;

            fn record_id(&self) -> &#crate_name::RecordId<Self> {
                #unreachable
            }

            fn get_serializable_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn get_linked_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn get_link_one_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn get_link_self_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn get_link_one_and_self_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn get_link_many_fields() -> ::std::vec::Vec<#crate_name::Field> {
                #unreachable
            }

            fn define_table() -> #crate_name::Raw {
                #unreachable
            }

            fn define_fields() -> ::std::vec::Vec<#crate_name::Raw> {
                #unreachable
            }

            fn get_field_meta() -> ::std::vec::Vec<#crate_name::FieldMetadata> {
                #unreachable
            }
        }
    )
}

impl ModelReceiver {
    /// The model's generated code.
    ///
    /// # Errors
    ///
    /// Every spanned error of the model's attributes and fields.
    #[expect(clippy::too_many_lines, reason = "the expansion assembles every generated item of a model in one place")]
    pub(crate) fn expand(&self) -> ExtractorResult<TokenStream> {
        let crate_name = get_crate_name();
        let model_attributes = ModelAttributes::new(self)?;
        let data_type = model_attributes.to_data_type();
        let struct_name_ident = &self.ident();
        let (impl_generics, ty_generics, where_clause) = self.generics().split_for_impl();
        let struct_marker = self.generics().phantom_marker_type();
        let explicit_generics = model_attributes.explicit_fully_qualified_generics_path();
        let VariablesModelMacro {
            ___________path,
            __________connect,
            _____struct_marker_ident,
            _____table,
            _____placement,
        } = VariablesModelMacro::new();

        let code_gen = Codegen::parse_fields(&model_attributes)?;
        let Codegen {
            schema_struct_fields_types_kv,
            schema_struct_fields_names_kv,
            field_wrapper_type_custom_implementations,
            static_assertions,
            record_link_fields_methods,
            serialized_fmt_db_field_names_instance: own_stored_fields,
            flattened_objects,
            field_metadata,
            nested_field_metadata,
            schema_field_idents,
            ..
        } = &code_gen;

        let CommonIdents {
            schema,
            stored_fields,
            table_name_checker,
            test_function_name,
            ..
        } = code_gen.common_idents();

        let record_model = match data_type {
            DataType::Node | DataType::Edge => Some(self.record_model_tokens(&code_gen)?),
            DataType::Object => None,
        };

        let merge_ident = struct_name_ident.merge_ident();
        let merge_struct = self.merge_struct_tokens(&code_gen)?;

        // A view implements `Model` but not `Node`: `create`, `insert` and graph traversals start
        // from nodes, and a view's records are never written.
        let model_kind_impl = match data_type {
            DataType::Node if self.view => quote!(),
            DataType::Node => self.node_tokens(&code_gen)?,
            DataType::Edge => self.edge_tokens(&code_gen)?,
            DataType::Object => quote!(
                impl #impl_generics #crate_name::Object for #struct_name_ident #ty_generics #where_clause {
                    const STORED_FIELDS: #crate_name::StoredFields = #stored_fields;

                    type Merge = #merge_ident #ty_generics;

                    fn field_meta_on(#_____placement: &#crate_name::FieldPlacement) -> ::std::vec::Vec<#crate_name::FieldMetadata> {
                        let #_____table = #_____placement.table.clone();
                        ::std::iter::IntoIterator::into_iter([#( #field_metadata ),*])
                            #( .chain(<#flattened_objects as #crate_name::Object>::field_meta_on(#_____placement)) )*
                            #( .chain(#nested_field_metadata) )*
                            .collect()
                    }
                }
            ),
        };

        // The stored names are string literals and the flattened objects are concrete types, so
        // these constants never name the model's generic parameters and the check is evaluated
        // for every model, used or not.
        let stored_fields_definition = quote!(
            #[doc(hidden)]
            #[allow(non_upper_case_globals)]
            const #stored_fields: #crate_name::StoredFields = #crate_name::StoredFields::new(
                &[#( #own_stored_fields ),*],
                &[#( &<#flattened_objects as #crate_name::Object>::STORED_FIELDS ),*],
            );
            const _: () = #stored_fields.assert_valid();
        );

        // Lets `assert_fields!` check that relations name a real node or edge table.
        let table_name_checker_definition = model_attributes.table()?.map(|table| {
            quote!(
                // The field is the table's name as written, e.g. `assignedTo`.
                #[doc(hidden)]
                #[allow(non_snake_case)]
                pub struct #table_name_checker {
                    pub #table: ::std::string::String,
                }
            )
        });

        self.check_lightweight(&code_gen)?;
        // Every typed write requires `Writable`, which only nodes and edges that store records
        // have; a lightweight edge's relations can still be deleted.
        let records = matches!(data_type, DataType::Node | DataType::Edge) && !self.view;
        let deletable = records.then(|| {
            quote!(
                impl #impl_generics #crate_name::Deletable for #struct_name_ident #ty_generics #where_clause {}
            )
        });
        let writable = (records && !self.is_lightweight()).then(|| {
            quote!(
                impl #impl_generics #crate_name::Writable for #struct_name_ident #ty_generics #where_clause {}
            )
        });
        // A traversal ending at this model's schema reaches its records (Q25a).
        let graph_target = matches!(data_type, DataType::Node | DataType::Edge).then(|| {
            quote!(
                impl #impl_generics #crate_name::GraphTarget<#struct_name_ident #ty_generics> for #schema #ty_generics #where_clause {}
            )
        });
        let stored_edge = (matches!(data_type, DataType::Edge) && !self.is_lightweight()).then(|| {
            quote!(
                impl #impl_generics #crate_name::StoredEdge for #struct_name_ident #ty_generics #where_clause {}
            )
        });

        let node_only = (matches!(data_type, DataType::Node) && !self.view).then(|| {
            let Codegen {
                aliases_struct_fields_types_kv,
                aliases_struct_fields_names_kv,
                node_edge_metadata,
                ..
            } = &code_gen;
            let aliases_struct_name = &code_gen.common_idents().aliases_struct_name;
            quote!(
                /// The aliases of the node's relations, named after the relation fields.
                #[derive(Debug, Clone)]
                #[allow(non_snake_case)]
                pub struct #aliases_struct_name {
                   #( #aliases_struct_fields_types_kv) *
                }

                impl #aliases_struct_name {
                    /// The aliases, each the relation field's stored name.
                    #[must_use]
                    pub fn new() -> Self {
                        Self {
                           #( #aliases_struct_fields_names_kv) *
                        }
                    }
                }

                #node_edge_metadata
            )
        });

        // Everything is generated next to the model, outside any module: a module cannot see
        // items declared in a function, so a model declared there could not be named from one.
        Ok(quote!(
            impl #impl_generics #crate_name::SchemaGetter for #struct_name_ident #ty_generics #where_clause {
                type Schema = #schema #ty_generics;

                fn schema() -> Self::Schema {
                    #schema #explicit_generics ::new()
                }

                fn schema_prefixed(prefix: impl ::std::convert::Into<#crate_name::Field>) -> Self::Schema {
                    #schema #explicit_generics ::new_prefixed(prefix)
                }
            }

            #model_kind_impl

            #deletable

            #writable

            #stored_edge

            #graph_target

            #record_model

            #merge_struct

            #stored_fields_definition

            #table_name_checker_definition

            #( #field_wrapper_type_custom_implementations) *

            /// Paths to the model's fields, from the query root or a graph traversal.
            #[allow(non_snake_case)]
            pub struct #schema #ty_generics #where_clause {
               #( #schema_struct_fields_types_kv) *
                #___________path: #crate_name::Field,
                #_____struct_marker_ident: #struct_marker,
            }

            // Fieldwise and hand-written: derives would require the model's generics, and the
            // type arguments of flattened objects, to be `Debug`/`Clone`. Every field is a field
            // wrapper or another schema, which implement both without bounds.
            impl #impl_generics ::std::fmt::Debug for #schema #ty_generics #where_clause {
                fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    f.debug_struct(::std::stringify!(#schema))
                        #( .field(stringify!(#schema_field_idents), &self.#schema_field_idents) )*
                        .field("path", &self.#___________path)
                        .finish()
                }
            }

            // A clone keeps fields the caller reassigned.
            impl #impl_generics ::std::clone::Clone for #schema #ty_generics #where_clause {
                fn clone(&self) -> Self {
                    Self {
                        #( #schema_field_idents: ::std::clone::Clone::clone(&self.#schema_field_idents), )*
                        #___________path: ::std::clone::Clone::clone(&self.#___________path),
                        #_____struct_marker_ident: ::std::marker::PhantomData,
                    }
                }
            }

            impl #impl_generics #crate_name::Render for #schema #ty_generics #where_clause {
                fn render(&self, out: &mut #crate_name::Renderer) {
                    out.push(&self.#___________path);
                }
            }

            impl #impl_generics #crate_name::Aliasable for #schema #ty_generics #where_clause {}

            impl #impl_generics ::std::convert::From<&#schema #ty_generics> for #crate_name::Field #where_clause {
                fn from(schema: &#schema #ty_generics) -> Self {
                    schema.#___________path.clone()
                }
            }

            impl #impl_generics ::std::convert::From<#schema #ty_generics> for #crate_name::Field #where_clause {
                fn from(schema: #schema #ty_generics) -> Self {
                    schema.#___________path
                }
            }

            impl #impl_generics ::std::convert::From<#schema #ty_generics> for #crate_name::ValueLike #where_clause {
                fn from(schema: #schema #ty_generics) -> Self {
                    #crate_name::ValueLike::from(schema.#___________path)
                }
            }

            // Link methods are named after the stored field, like the schema's fields.
            #[allow(non_snake_case)]
            impl #impl_generics #schema #ty_generics #where_clause {
                /// The paths from the query root.
                #[must_use]
                pub fn new() -> Self {
                    Self::___________with_path(#crate_name::Field::default())
                }

                /// The paths below `prefix`.
                #[must_use]
                pub fn new_prefixed(prefix: impl ::std::convert::Into<#crate_name::Field>) -> Self {
                    Self::___________with_path(prefix.into())
                }

                /// The schema at the end of `path` extended by `clause`.
                #[doc(hidden)]
                pub fn #__________connect(
                    path: impl ::std::convert::Into<#crate_name::Field>,
                    clause: #crate_name::Clause,
                ) -> Self {
                    let mut path = path.into();
                    path.push_clause(clause);
                    Self::___________with_path(path)
                }

                fn ___________with_path(#___________path: #crate_name::Field) -> Self {
                    Self {
                       #( #schema_struct_fields_names_kv) *
                        #___________path,
                        #_____struct_marker_ident: ::std::marker::PhantomData,
                    }
                }

                #( #record_link_fields_methods) *
            }

            #node_only

            #[allow(non_snake_case, unreachable_code, dead_code)]
            fn #test_function_name #impl_generics() #where_clause {
                #( #static_assertions) *
            }
        ))
    }

    /// `Model`, its patch type and the helpers `object!` checks keys with.
    #[expect(clippy::too_many_lines, reason = "one pass over the model's parts, emitting the record model's impls in order")]
    fn record_model_tokens(&self, code_gen: &Codegen) -> ExtractorResult<TokenStream> {
        let crate_name = get_crate_name();
        let struct_name_ident = &self.ident();
        let (impl_generics, ty_generics, where_clause) = self.generics().split_for_impl();
        let struct_marker = self.generics().phantom_marker_type();
        let vis = &self.vis;
        let table = self.record_table()?.as_string();
        let table_prefix = option_tokens(self.table_prefix()?);
        let table_definitions = self.get_table_definition_token()?;
        // SurrealDB rejects any field definition on a `LIGHTWEIGHT` table, `id`, `in` and `out`
        // included: it has no record to hold them.
        let define_fields = if self.is_lightweight() {
            quote!(::std::vec::Vec::new())
        } else {
            quote!(
                <Self as #crate_name::Model>::get_field_meta()
                    .into_iter()
                    .flat_map(|meta| meta.definition)
                    .collect()
            )
        };
        let patch_ident = struct_name_ident.patch_ident();
        let VariablesModelMacro {
            _____struct_marker_ident,
            _____table,
            _____placement,
            ..
        } = VariablesModelMacro::new();
        // A SCHEMAFULL table refuses fields without definitions, so there embedded objects get
        // definitions of their own fields (UMB-014).
        let defines_nested = self.schemafull == Some(true);
        let Codegen {
            object_field_names,
            linked_fields,
            link_one_fields,
            link_self_fields,
            link_one_and_self_fields,
            link_many_fields,
            field_metadata,
            nested_field_metadata,
            flattened_objects,
            flattened_field_keys,
            renamed_serialized_fields_kv,
            patch_fields,
            patch_defaults,
            patch_setters,
            record_id_field,
            link_path_fields,
            link_path_inits,
            ..
        } = code_gen;
        let links_ident = struct_name_ident.links_ident();
        let links_doc = format!(
            "The typed link paths of [`{}`], from `Links::links()`: one per link field.",
            self.ident
        );
        let CommonIdents {
            struct_with_renamed_serialized_fields,
            stored_fields,
            ..
        } = code_gen.common_idents();
        let object_keys_count = object_field_names.len() + flattened_field_keys.len();
        let record_id_field = record_id_field.as_ref().ok_or_else(|| {
            syn::Error::new_spanned(
                &self.ident,
                "a node or edge needs its record id: `id: RecordId<Self>`",
            )
        })?;
        let patch_doc = format!(
            "A partial update of [`{}`]: each field left as `Patch::Keep` is unchanged.",
            self.ident
        );
        // A view's records are never written, so it has no patch.
        let patch = (!self.view).then(|| {
            quote!(
                #[doc = #patch_doc]
                #[allow(non_snake_case)]
                #vis struct #patch_ident #impl_generics #where_clause {
                    #( #patch_fields, )*
                    #[doc(hidden)]
                    #vis #_____struct_marker_ident: #struct_marker,
                }

                impl #impl_generics ::std::default::Default for #patch_ident #ty_generics #where_clause {
                    fn default() -> Self {
                        Self {
                            #( #patch_defaults, )*
                            #_____struct_marker_ident: ::std::marker::PhantomData,
                        }
                    }
                }

                impl #impl_generics #crate_name::ModelPatch for #patch_ident #ty_generics #where_clause {
                    type Model = #struct_name_ident #ty_generics;

                    fn into_setters(self) -> ::std::vec::Vec<#crate_name::Setter> {
                        let mut setters = ::std::vec::Vec::new();
                        #( #patch_setters )*
                        setters
                    }
                }
            )
        });

        Ok(quote!(
            impl #impl_generics #struct_name_ident #ty_generics #where_clause {
                /// The keys `object!` requires: the stored fields other than computed ones, which
                /// are never written, and each flattened field, which it then rejects since a
                /// flattened object is not one assignable field.
                #[doc(hidden)]
                pub const fn __get_serializable_field_names() -> [&'static str; #object_keys_count] {
                    [#( #object_field_names, )* #( #flattened_field_keys, )*]
                }
            }

            #[doc(hidden)]
            #[allow(non_snake_case)]
            pub struct #struct_with_renamed_serialized_fields {
               #(#renamed_serialized_fields_kv), *
            }

            impl #impl_generics #crate_name::Model for #struct_name_ident #ty_generics #where_clause {
                type StructRenamedCreator = #struct_with_renamed_serialized_fields;

                const TABLE: &'static str = #table;

                const TABLE_PREFIX: ::std::option::Option<&'static str> = #table_prefix;

                fn record_id(&self) -> &#crate_name::RecordId<Self> {
                    &self.#record_id_field
                }

                fn get_serializable_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    let mut fields = ::std::vec::Vec::new();
                    #stored_fields.for_each(&mut |name| fields.push(#crate_name::Field::new(name)));
                    fields
                }

                fn get_linked_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    ::std::vec![#( #linked_fields ), *]
                }

                fn get_link_one_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    ::std::vec![#( #link_one_fields ), *]
                }

                fn get_link_self_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    ::std::vec![#( #link_self_fields ), *]
                }

                fn get_link_one_and_self_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    ::std::vec![#( #link_one_and_self_fields ), *]
                }

                fn get_link_many_fields() -> ::std::vec::Vec<#crate_name::Field> {
                    ::std::vec![#( #link_many_fields ), *]
                }

                fn define_table() -> #crate_name::Raw {
                    #table_definitions
                }

                fn define_fields() -> ::std::vec::Vec<#crate_name::Raw> {
                    #define_fields
                }

                // Flattened objects' fields are defined as this table's own.
                fn get_field_meta() -> ::std::vec::Vec<#crate_name::FieldMetadata> {
                    let #_____placement = &#crate_name::FieldPlacement::root(
                        <Self as #crate_name::Model>::table(),
                        #defines_nested,
                    );
                    let #_____table = #_____placement.table.clone();
                    ::std::iter::IntoIterator::into_iter([#( #field_metadata ),*])
                        #( .chain(<#flattened_objects as #crate_name::Object>::field_meta_on(#_____placement)) )*
                        #( .chain(#nested_field_metadata) )*
                        .collect()
                }
            }

            #[doc = #links_doc]
            // The paths take the model's own field names, which `#[allow]`s on the model don't
            // cover here.
            #[allow(non_snake_case)]
            #vis struct #links_ident #impl_generics #where_clause {
                #( #link_path_fields, )*
                #[doc(hidden)]
                #vis #_____struct_marker_ident: #struct_marker,
            }

            impl #impl_generics #crate_name::Links for #struct_name_ident #ty_generics #where_clause {
                type Paths = #links_ident #ty_generics;

                fn links() -> Self::Paths {
                    #links_ident {
                        #( #link_path_inits, )*
                        #_____struct_marker_ident: ::std::marker::PhantomData,
                    }
                }
            }

            #patch
        ))
    }

    /// `<Model>Merge`: one `Merge` per stored field, for every kind of model. An object's merge is
    /// nested in the merge of a model that embeds it; a node's or edge's also implements
    /// `ModelMerge`.
    fn merge_struct_tokens(&self, code_gen: &Codegen) -> ExtractorResult<TokenStream> {
        let crate_name = get_crate_name();
        let struct_name_ident = &self.ident();
        let (impl_generics, ty_generics, where_clause) = self.generics().split_for_impl();
        let struct_marker = self.generics().phantom_marker_type();
        let vis = &self.vis;
        let merge_ident = struct_name_ident.merge_ident();
        let VariablesModelMacro {
            _____struct_marker_ident,
            ..
        } = VariablesModelMacro::new();
        let Codegen {
            merge_fields,
            merge_defaults,
            merge_entries,
            ..
        } = code_gen;
        let merge_doc = format!(
            "A merge into [`{}`] (`MERGE`): each field left as `Merge::Keep` is unchanged, and \
             nested objects combine with the stored ones.",
            self.ident
        );
        // A view's records are never written, so its merge type does not merge into it.
        let model_merge = (matches!(self.data_type()?, DataType::Node | DataType::Edge)
            && !self.view)
            .then(|| {
            quote!(
                impl #impl_generics #crate_name::ModelMerge for #merge_ident #ty_generics #where_clause {
                    type Model = #struct_name_ident #ty_generics;
                }
            )
        });

        Ok(quote!(
            #[doc = #merge_doc]
            #[allow(non_snake_case)]
            #vis struct #merge_ident #impl_generics #where_clause {
                #( #merge_fields, )*
                #[doc(hidden)]
                #vis #_____struct_marker_ident: #struct_marker,
            }

            impl #impl_generics ::std::default::Default for #merge_ident #ty_generics #where_clause {
                fn default() -> Self {
                    Self {
                        #( #merge_defaults, )*
                        #_____struct_marker_ident: ::std::marker::PhantomData,
                    }
                }
            }

            impl #impl_generics #crate_name::MergeFields for #merge_ident #ty_generics #where_clause {
                fn push_entries(self, object: &mut #crate_name::MergeObject) {
                    #( #merge_entries )*
                }
            }

            #model_merge
        ))
    }

    fn node_tokens(&self, code_gen: &Codegen) -> ExtractorResult<TokenStream> {
        let crate_name = get_crate_name();
        let struct_name_ident = &self.ident();
        let (impl_generics, ty_generics, where_clause) = self.generics().split_for_impl();
        let table = self.record_table()?.as_string();
        let explicit_generics =
            ModelAttributes::new(self)?.explicit_fully_qualified_generics_path();
        let VariablesModelMacro {
            __________connect, ..
        } = VariablesModelMacro::new();
        let CommonIdents {
            schema,
            table_name_checker,
            aliases_struct_name,
            ..
        } = code_gen.common_idents();
        let fields_relations_aliased = &code_gen.fields_relations_aliased;

        Ok(quote!(
            impl #impl_generics #crate_name::Node for #struct_name_ident #ty_generics #where_clause {
                type TableNameChecker = #table_name_checker;
                type Aliases = #aliases_struct_name;

                fn with(clause: impl #crate_name::IntoNodeClause<Self>) -> <Self as #crate_name::SchemaGetter>::Schema {
                    let clause: #crate_name::NodeClause = #crate_name::IntoNodeClause::<Self>::into_node_clause(clause);
                    #schema #explicit_generics ::#__________connect(
                        #crate_name::Field::default(),
                        clause.with_family(#crate_name::TableSpec::of::<Self>()).into_inner(),
                    )
                }

                fn aliases() -> Self::Aliases {
                    #aliases_struct_name::new()
                }

                fn get_table() -> #crate_name::Table {
                    #crate_name::Table::new(#table)
                }

                fn get_fields_relations_aliased() -> ::std::vec::Vec<#crate_name::Alias> {
                    ::std::vec![#( #fields_relations_aliased ), *]
                }
            }
        ))
    }

    /// A `LIGHTWEIGHT` edge stores only the connection between its endpoints: it has no stored
    /// field but `id`, `in` and `out`, and none of them has a definition.
    fn check_lightweight(&self, code_gen: &Codegen) -> ExtractorResult<()> {
        if !self.is_lightweight() {
            return Ok(());
        }
        if let Some(name) = code_gen
            .serialized_field_names_normalised
            .iter()
            .find(|name| !name.is_id() && !name.is_in_or_out_edge_node(DataType::Edge))
        {
            return Err(syn::Error::new_spanned(
                &self.ident,
                format!(
                    "a `lightweight` edge stores only `id`, `in` and `out`; `{name}` would need an \
                     edge record"
                ),
            )
            .into());
        }
        let fields = self.data.as_ref().take_struct().map(|fields| fields.fields);
        if let Some(field) = fields
            .into_iter()
            .flatten()
            .find(|field| field.defines_field())
        {
            let message = "a `lightweight` edge has no field definitions, so its fields take no \
                           `ty`, `assert`, `value`, `define` or other definition attribute";
            let error = match &field.ident {
                Some(ident) => syn::Error::new_spanned(ident, message),
                None => syn::Error::new_spanned(&self.ident, message),
            };
            return Err(error.into());
        }
        Ok(())
    }

    fn edge_tokens(&self, code_gen: &Codegen) -> ExtractorResult<TokenStream> {
        let crate_name = get_crate_name();
        let struct_name_ident = &self.ident();
        let (impl_generics, ty_generics, where_clause) = self.generics().split_for_impl();
        let table = self.record_table()?.as_string();
        let CommonIdents {
            table_name_checker, ..
        } = code_gen.common_idents();

        // `Edge::In` and `Edge::Out` are the endpoints' type parameters, so an edge names them
        // `In` and `Out` (UMB-030): any other name would leave them unresolved.
        let type_parameter = |name: &str| {
            self.generics().params().iter().any(|param| {
                matches!(param, syn::GenericParam::Type(type_param) if type_param.ident == name)
            })
        };
        if !type_parameter("In") || !type_parameter("Out") {
            return Err(syn::Error::new_spanned(
                &self.ident,
                "an edge model is generic over its endpoints, as type parameters named `In` and \
                 `Out`: `struct Likes<In: Node, Out: Node>`",
            )
            .into());
        }

        let has_in_and_out_fields = code_gen
            .serialized_field_names_normalised
            .iter()
            .filter(|name| name.is_in_or_out_edge_node(DataType::Edge))
            .count()
            == 2;
        if !has_in_and_out_fields {
            return Err(syn::Error::new_spanned(
                &self.ident,
                "an edge model needs `in` and `out` fields",
            )
            .into());
        }

        Ok(quote!(
            impl #impl_generics #crate_name::Edge for #struct_name_ident #ty_generics #where_clause {
                type In = In;
                type Out = Out;
                type TableNameChecker = #table_name_checker;

                fn get_table() -> #crate_name::Table {
                    #crate_name::Table::new(#table)
                }
            }
        ))
    }
}
