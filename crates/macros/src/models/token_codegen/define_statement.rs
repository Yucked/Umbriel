use crate::helpers::get_crate_name;
use quote::{ToTokens, quote};

use super::Codegen;
use crate::models::*;

impl Codegen<'_> {
    /// Checks a field's definition settings. The definitions themselves are part of the field's
    /// metadata, which `define_fields` reads.
    pub(crate) fn create_field_definition_checks(&mut self) -> ExtractorResult<()> {
        self.validate_field_attributes()?;

        self.static_assertions
            .push(self.static_assertion_field_value(self.table_derive_attributes())?);
        Ok(())
    }

    /// Relations are read through graph traversals and never stored, so they have no definition.
    pub(crate) fn skip_field(&self) -> bool {
        self.field_receiver()
            .to_relation_type(self.table_derive_attributes())
            .is_relate_graph()
    }

    /// The record id without `ty = "…"`: its key may have any type, so it has no stored type.
    fn is_untyped_id(&self) -> ExtractorResult<bool> {
        let field_receiver = self.field_receiver();
        let casing = self.table_derive_attributes().casing()?;
        Ok(
            field_receiver.db_field_name(casing)?.is_id()
                && field_receiver.field_type_db.is_none(),
        )
    }

    pub(crate) fn field_defintion_db(&self) -> ExtractorResult<Vec<TokenStream>> {
        let field_receiver = self.field_receiver();
        let model_attributes = self.table_derive_attributes();
        // A view's records are computed by its `AS SELECT` query, so it defines no fields.
        if self.skip_field() || model_attributes.receiver().view {
            return Ok(vec![]);
        }
        // A `TYPE RELATION` table defines its `in` and `out` itself, from its endpoints, and
        // refuses a definition of either.
        if model_attributes.receiver().relation.is_some()
            && field_receiver.is_in_or_out_edge_node_field(model_attributes)
        {
            return Ok(vec![]);
        }

        let crate_name = get_crate_name();
        let VariablesModelMacro {
            _____table,
            _____placement,
            ..
        } = VariablesModelMacro::new();
        let casing = model_attributes.casing()?;
        let db_field_name = field_receiver.db_field_name(casing)?;
        // Definitions write their values inline; `inline` keeps the builder's errors.
        let raw = |definition: TokenStream| quote!(#crate_name::Raw::inline(&#definition));

        // `define = …` is the field's whole definition: it replaces the generated statement and
        // its array-item statement rather than joining them (UMB-013).
        if let Some(define) = field_receiver.define.as_ref() {
            return Ok(vec![raw(quote!(#define))]);
        }

        // `DEFINE FIELD id … TYPE` constrains the record key, which `RecordId<T>` leaves open, so
        // `id` has a type only when given a key type (`ty = "int"`). Every other stored field has
        // one: inference fails rather than leave it out.
        let untyped_id = self.is_untyped_id()?;
        let type_clause = if untyped_id {
            None
        } else {
            let field_type_in_db_token = field_receiver
                .field_type_db_token(model_attributes)?
                .ok_or_else(|| {
                    syn::Error::new_spanned(
                        &field_receiver.ty,
                        "the field's database type is unknown; specify `#[orm(ty = \"…\")]`",
                    )
                })?;
            // Under an embedding field that may be `NONE`, the placement makes the type optional.
            Some(quote!(.type_(#_____placement.kind(#field_type_in_db_token))))
        };

        let mut define_field_methods = vec![];
        let mut define_array_field_item_methods = vec![];
        let mut all_field_defintions = vec![];

        if let Some(assert) = field_receiver.assert.as_ref() {
            define_field_methods.push(quote!(.assert(#assert)));
        }

        if let Some(item_assert) = field_receiver.item_assert.as_ref() {
            define_array_field_item_methods.push(quote!(.assert(#item_assert)));
        }

        // `#[orm(value = …)]` is documented as the field's default, so it emits `DEFAULT`;
        // SurrealQL's `VALUE` is `value_expr`.
        if let Some(value) = field_receiver.value.as_ref() {
            define_field_methods.push(quote!(.default(#value)));
        }

        if let Some(default_always) = field_receiver.default_always.as_ref() {
            define_field_methods.push(quote!(.default_always(#default_always)));
        }

        if let Some(value_expr) = field_receiver.value_expr.as_ref() {
            define_field_methods.push(quote!(.value(#value_expr)));
        }

        if let Some(computed) = field_receiver.computed.as_ref() {
            define_field_methods.push(quote!(.computed(#computed)));
        }

        if field_receiver.readonly {
            define_field_methods.push(quote!(.readonly()));
        }

        if field_receiver.flexible {
            define_field_methods.push(quote!(.flexible()));
        }

        if let Some(comment) = field_receiver.comment.as_ref() {
            define_field_methods.push(quote!(.comment(#comment)));
        }

        if let Some(permissions) = field_receiver.permissions.as_ref() {
            define_field_methods.push(permissions.into_token_stream());
        }

        // An untyped `id` with no clauses needs no definition; its `ASSERT` and `DEFAULT` are
        // kept, as SurrealDB applies both to the record key.
        if !untyped_id || !define_field_methods.is_empty() {
            all_field_defintions.push(raw(quote!(
                #crate_name::statements::define_field(#_____placement.field(#db_field_name))
                .on_table(#_____table.clone())
                #type_clause
                #( # define_field_methods) *
            )));
        }

        if !define_array_field_item_methods.is_empty() {
            // `field.*` defines every element of an array field.
            all_field_defintions.push(raw(quote!(
                #crate_name::statements::define_field(#_____placement.field(#db_field_name).all())
                    .on_table(#_____table.clone())
                    #( # define_array_field_item_methods) *
            )));
        }

        Ok(all_field_defintions)
    }

    /// Checks that `value` and `default_always`, the field's defaults, can hold a value of its
    /// database type.
    fn static_assertion_field_value(
        &self,
        model_attrs: &ModelAttributes,
    ) -> ExtractorResult<TokenStream> {
        let field_receiver = self.field_receiver();
        // An untyped `id`'s default is a key of any type, not the record id it is inferred as.
        if self.is_untyped_id()? {
            return Ok(TokenStream::new());
        }
        let Some(field_type) = field_receiver.field_type_db_original(model_attrs)? else {
            return Ok(TokenStream::new());
        };

        let assertions = [&field_receiver.value, &field_receiver.default_always]
            .into_iter()
            .flatten()
            .map(|default| default.get_default_value_static_assertion(field_type.inner()));
        Ok(quote!(#( #assertions )*))
    }

    fn validate_field_attributes(&self) -> ExtractorResult<()> {
        let field_receiver = self.field_receiver();
        let MyFieldReceiver {
            define,
            assert: assert_,
            value,
            default_always,
            value_expr,
            computed,
            readonly,
            flexible,
            comment,
            permissions,
            item_assert,
            relate,
            ..
        } = field_receiver;
        let ident = field_receiver.ident()?;

        let clauses = assert_.is_some()
            || value.is_some()
            || default_always.is_some()
            || value_expr.is_some()
            || computed.is_some()
            || *readonly
            || *flexible
            || comment.is_some()
            || permissions.is_some()
            || item_assert.is_some();

        if define.is_some() && clauses {
            return Err(syn::Error::new_spanned(
                &ident,
                "`define` gives the whole definition, so it cannot be combined with `assert`, \
                 `value`, `default_always`, `value_expr`, `computed`, `readonly`, `flexible`, \
                 `comment`, `permissions` or `item_assert`",
            )
            .into());
        }

        // An object's fields are defined where the object is placed, under the path of the field
        // embedding it or on the table flattening it, which a hand-written statement can't follow.
        if define.is_some() && matches!(self.data_type(), DataType::Object) {
            return Err(syn::Error::new_spanned(
                &ident,
                "`define` names its own field and table, so it cannot be used on a field of an \
                 `object` model, which is defined where the object is embedded or flattened",
            )
            .into());
        }

        if value.is_some() && default_always.is_some() {
            return Err(syn::Error::new_spanned(
                &ident,
                "a field has one default: `value` or `default_always`, not both",
            )
            .into());
        }

        // As SurrealDB 3.3.4 validates `COMPUTED`: no default, value, assertion or `READONLY`,
        // and no nested definitions (`item_assert` defines `field.*`). `FLEXIBLE` is allowed.
        if computed.is_some()
            && (assert_.is_some()
                || value.is_some()
                || default_always.is_some()
                || value_expr.is_some()
                || *readonly
                || item_assert.is_some())
        {
            return Err(syn::Error::new_spanned(
                &ident,
                "a `computed` field is evaluated on read, so it cannot also have `assert`, \
                 `value`, `default_always`, `value_expr`, `readonly` or `item_assert`",
            )
            .into());
        }

        if relate.is_some() && (define.is_some() || clauses) {
            return Err(syn::Error::new_spanned(
                ident,
                r"This is a read-only relation field and does not allow the following attributes:
    define,
    assert,
    value,
    default_always,
    value_expr,
    computed,
    readonly,
    flexible,
    comment,
    permissions,
    item_assert",
            )
            .into());
        }

        Ok(())
    }
}
