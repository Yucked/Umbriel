use quote::format_ident;

/// Names of private items in generated schema code, chosen not to collide with model fields.
pub(crate) struct VariablesModelMacro {
    /// The schema's path from the query root, e.g. `->writes->book`; every field extends it.
    pub ___________path: syn::Ident,
    /// Builds a schema at the end of a path extended by a clause, joining one model's schema to
    /// another's in a graph traversal.
    pub __________connect: syn::Ident,
    pub _____struct_marker_ident: syn::Ident,
    /// The table field definitions are written for: the model's own, or the table of a model
    /// that flattens this object.
    pub _____table: syn::Ident,
    /// Where field definitions go (`FieldPlacement`): the table, and the path of an embedding
    /// field when they define an embedded object's fields.
    pub _____placement: syn::Ident,
}

impl Default for VariablesModelMacro {
    fn default() -> Self {
        Self::new()
    }
}

impl VariablesModelMacro {
    pub(crate) fn new() -> Self {
        Self {
            ___________path: format_ident!("___________path"),
            __________connect: format_ident!("__________connect"),
            _____struct_marker_ident: format_ident!("_____struct_marker_ident"),
            _____table: format_ident!("_____table"),
            _____placement: format_ident!("_____placement"),
        }
    }
}
