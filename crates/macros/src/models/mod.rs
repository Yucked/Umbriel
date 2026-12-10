pub(crate) mod casing;
pub(crate) mod field_meta;
pub(crate) mod keywords;
pub(crate) mod model;
pub(crate) mod table_meta;
pub(crate) mod token_codegen;
pub(crate) mod utils;
pub(crate) mod variables;

pub(crate) use casing::*;
pub(crate) use field_meta::*;
pub(crate) use keywords::*;
pub(crate) use model::*;
pub(crate) use table_meta::*;
pub(crate) use token_codegen::*;
pub(crate) use utils::*;
pub(crate) use variables::*;

/// Parsing errors of the model derives. `darling::Error` converts from `syn::Error` with its span,
/// accumulates several errors and writes them as compile errors.
pub(crate) type ExtractorResult<T> = darling::Result<T>;

#[derive(Debug, Copy, Clone)]
pub(crate) enum DataType {
    Node,
    Edge,
    Object,
}

impl DataType {
    pub(crate) fn is_node_or_edge(self) -> bool {
        matches!(self, Self::Node | Self::Edge)
    }

    pub(crate) fn is_edge(self) -> bool {
        matches!(self, Self::Edge)
    }
}
