use quote::quote;

use crate::models::*;

use super::Codegen;

impl Codegen<'_> {
    pub fn create_field_metadata_token(&mut self) -> ExtractorResult<()> {
        let crate_name = get_crate_name();
        let field_receiver = self.field_receiver();
        let table_derive_attrs = self.table_derive_attributes();
        let field_definition = self.field_defintion_db()?;
        let field_name_serialized = field_receiver.db_field_name(&table_derive_attrs.casing()?)?;

        let VariablesModelMacro { _____placement, .. } = VariablesModelMacro::new();
        // The old name is placed like the new one, so a rename inside an embedded object stays
        // inside it rather than matching a top-level field of that name.
        let old_field_name = match field_receiver.old_name.as_ref() {
            Some(old_name) => {
                let old_name = old_name.to_string();
                quote!(::std::option::Option::Some(#_____placement.field(#old_name)))
            }
            None => quote!(::std::option::Option::None),
        };

        // An embedded object's own fields are defined under this field's path, optional when
        // the field may be `NONE` (UMB-014).
        if let RelationType::NestObject(nest_object) =
            field_receiver.to_relation_type(table_derive_attrs)
        {
            let optional = field_receiver.ty().raw_type_is_optional();
            self.nested_field_metadata.push(quote!(
                <#nest_object as #crate_name::Object>::nested_field_meta(
                    #_____placement,
                    #field_name_serialized,
                    #optional,
                )
            ));
        }

        if !field_definition.is_empty() {
            self.field_metadata.push(quote!(#crate_name::FieldMetadata {
                name: #_____placement.field(#field_name_serialized),
                old_name: #old_field_name,
                definition: ::std::vec![ #( #field_definition ),*]
            }));
        }

        Ok(())
    }
}
