use surrealdb::types::Kind;

use crate::{Block, Param, Renderer, render::push_function_path};

use super::{
    DefineOptions, Statement,
    for_permission::{PermissionValue, impl_permissions},
    impl_define_options, impl_definition,
};

/// Represents a surrealdb define function statement argument
#[derive(Debug, Clone)]
pub struct FunctionArgument {
    /// The name of the argument
    pub name: Param,
    /// The type of the argument
    pub type_: Kind,
}

/// A function definition statement
#[derive(Debug, Clone)]
pub struct DefineFunctionStatement {
    name: String,
    args: Vec<FunctionArgument>,
    returns: Option<Kind>,
    body: Option<Block>,
    options: DefineOptions,
    permissions: Option<PermissionValue>,
}

impl DefineFunctionStatement {
    /// Create a new function definition statement
    ///
    /// # Arguments
    /// * `name` - The name of the function, without the `fn::` prefix
    pub fn new(name: String) -> Self {
        define_function(name)
    }

    /// Sets the arguments for the function
    pub fn arguments(mut self, args: Vec<FunctionArgument>) -> Self {
        self.args = args;
        self
    }

    /// `-> kind`: the kind the function returns. SurrealDB checks the returned value against it
    /// and fails the call when it does not match.
    pub fn returns(mut self, kind: Kind) -> Self {
        self.returns = Some(kind);
        self
    }

    /// Sets the body of the function. A definition without one fails when the query is rendered.
    ///
    /// The body runs inside the calling statement's transaction. `BEGIN`, `COMMIT` and `CANCEL`
    /// are transaction statements only at the top level of a query: SurrealDB 3.3.4 accepts them
    /// in a body but reads them as plain values, so they neither start nor end a transaction.
    pub fn body(mut self, body: impl Into<Block>) -> Self {
        self.body = Some(body.into());
        self
    }
}

/// Creates a `DEFINE FUNCTION fn::name` statement. The name is the path after `fn::`; each
/// `::`-separated part must be an identifier (`[A-Za-z_][A-Za-z0-9_]*`), and a name still
/// starting with `fn::` fails, when the query is rendered.
///
/// ```rust
/// use umbriel::{*, statements::define_function};
///
/// assert!(
///     define_function("math::add_one")
///         .to_debug_sql()
///         .starts_with("DEFINE FUNCTION fn::math::add_one(")
/// );
/// assert!(define_function("fn::math::add_one").to_query().is_err());
/// ```
pub fn define_function(name: impl Into<String>) -> DefineFunctionStatement {
    DefineFunctionStatement {
        name: name.into(),
        args: vec![],
        returns: None,
        body: None,
        options: DefineOptions::default(),
        permissions: None,
    }
}

/// Writes a function's arguments, `($name: type, …)`, as `DEFINE` and `ALTER FUNCTION` take them.
pub(crate) fn push_arguments(out: &mut Renderer, args: &[FunctionArgument]) {
    out.push_str("(")
        .push_joined_with(args, ", ", |out, FunctionArgument { name, type_ }| {
            out.push(name).push_str(": ").push(type_);
        })
        .push_str(")");
}

impl Statement for DefineFunctionStatement {
    fn render_body(&self, out: &mut Renderer) {
        out.push_str("DEFINE FUNCTION");
        self.options.render_kind(out);
        out.push_str(" ");
        if !push_function_path(out, &self.name) {
            return;
        }
        push_arguments(out, &self.args);
        if let Some(kind) = &self.returns {
            out.push_str(" -> ").push(kind);
        }
        out.push_str(" ");
        let Some(body) = &self.body else {
            out.push_error("DEFINE FUNCTION needs a body: call `body`");
            return;
        };
        out.push(body);
        self.options.render_comment(out);
        if let Some(permissions) = &self.permissions {
            out.push(permissions);
        }
    }
}

impl_permissions!(single: DefineFunctionStatement);
impl_define_options!(DefineFunctionStatement);
impl_definition!(DefineFunctionStatement);
