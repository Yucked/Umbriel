use surrealdb::types::Kind;

use crate::{Block, FunctionPath, Param, Renderer};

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

/// A function definition statement, from [`DefineFunctionInit::body`].
#[derive(Debug, Clone)]
#[must_use]
pub struct DefineFunctionStatement {
    signature: DefineFunctionInit,
    body: Block,
    options: DefineOptions,
    permissions: Option<PermissionValue>,
}

/// A function definition awaiting its body, from [`define_function`]: its name, arguments and
/// return kind. [`body`](Self::body) makes it a statement, so a definition without a body does
/// not compile.
#[derive(Debug, Clone)]
#[must_use = "a function definition needs its body: call `body`"]
pub struct DefineFunctionInit {
    name: FunctionPath,
    args: Vec<FunctionArgument>,
    returns: Option<Kind>,
}

impl DefineFunctionInit {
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

    /// The body of the function, which completes the definition.
    ///
    /// The body runs inside the calling statement's transaction. `BEGIN`, `COMMIT` and `CANCEL`
    /// are transaction statements only at the top level of a query: SurrealDB 3.3.4 accepts them
    /// in a body but reads them as plain values, so they neither start nor end a transaction.
    pub fn body(self, body: impl Into<Block>) -> DefineFunctionStatement {
        DefineFunctionStatement {
            signature: self,
            body: body.into(),
            options: DefineOptions::default(),
            permissions: None,
        }
    }
}

/// Creates a `DEFINE FUNCTION fn::name` definition, named by a [`FunctionPath`].
///
/// ```rust
/// use umbriel::{*, statements::{define_function, return_}};
///
/// let definition = define_function("math::one").body(chain(return_(1)));
/// assert_eq!(definition.to_debug_sql(), "DEFINE FUNCTION fn::math::one() {\nRETURN 1;\n};");
/// assert!(define_function("fn::math::one").body(chain(return_(1))).to_query().is_err());
/// ```
pub fn define_function(name: impl Into<FunctionPath>) -> DefineFunctionInit {
    DefineFunctionInit {
        name: name.into(),
        args: vec![],
        returns: None,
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
        let DefineFunctionInit {
            name,
            args,
            returns,
        } = &self.signature;
        out.push_str(" ").push(name);
        push_arguments(out, args);
        if let Some(kind) = returns {
            out.push_str(" -> ").push(kind);
        }
        out.push_str(" ").push(&self.body);
        self.options.render_comment(out);
        if let Some(permissions) = &self.permissions {
            out.push(permissions);
        }
    }
}

impl_permissions!(single: DefineFunctionStatement);
impl_define_options!(DefineFunctionStatement);
impl_definition!(DefineFunctionStatement);
