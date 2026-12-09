//! Embedded JavaScript functions, `function(args) { … }`, behind Umbriel's `script-calls` feature.
//! A server runs them only when it allows scripting; an embedded engine needs Umbriel's `scripting`
//! feature.

use crate::{Function, ValueLike};

/// `function(args) body`: embedded JavaScript, called with `args`, which the body reads as
/// `arguments`. The result is untyped; [`Function::typed`] gives it the kind the script returns.
///
/// The body is written verbatim, without surrounding whitespace. It must be one `{ … }` block as
/// SurrealDB's own script lexer reads it; otherwise rendering fails, so the body cannot close the
/// function and continue as SurrealQL. Inside the block it is JavaScript, so it is not raw
/// SurrealQL, and the arguments are bound like any other values.
pub fn function_fn<T: Into<ValueLike>>(args: Vec<T>, body: impl Into<String>) -> Function {
    Function::script(body.into()).args(args)
}

/// Whether `body` is one `{ … }` block as SurrealDB reads a script body: its own script lexer, the
/// one its parser runs after `function(args)`, reads the block from the opening brace, and the block
/// must end at the body's last character. The caller trims the body first.
pub(crate) fn is_one_block(body: &str) -> bool {
    use surrealdb_syn::{
        lexer::{Lexer, compound::javascript},
        token::{Delim, TokenKind},
    };

    let mut lexer = Lexer::new(body.as_bytes());
    let start = lexer.next_token();
    if start.kind != TokenKind::OpenDelim(Delim::Brace) {
        return false;
    }
    // invariant: `lex_compound` and `javascript` assert that `start` is an opening brace and the
    // last token lexed, which it is: it was just lexed and checked above.
    lexer.lex_compound(start, javascript).is_ok() && lexer.assert_finished().is_ok()
}

/// `function(args) { … }`: embedded JavaScript. The arguments are any values or expressions; the
/// body is written verbatim, either as Rust tokens in braces or as string literals.
///
/// ```rust
/// use umbriel::{*, functions::function};
/// let doubled = function!((Field::new("score")), "{ return arguments[0] * 2; }");
/// assert_eq!(doubled.to_debug_sql(), "function(score) { return arguments[0] * 2; }");
/// ```
#[macro_export]
macro_rules! function {
    (($($arg:expr),*), {$($code:tt)*}) => {
        $crate::functions::function_fn(
            ::std::vec![$($crate::ValueLike::from($arg)),*],
            ::core::stringify!({$($code)*}),
        )
    };
    (($($arg:expr),*), $($code:tt)*) => {
        $crate::functions::function_fn(
            ::std::vec![$($crate::ValueLike::from($arg)),*],
            ::core::concat!($($code)*),
        )
    };
}
pub use function;
