//! Embedded JavaScript functions, `function(args) { … }`. SurrealDB runs them only when built with
//! its `scripting` feature (Umbriel's `scripting` feature).

use crate::{Function, ValueLike};

/// `function(args) body`: embedded JavaScript, called with `args`, which the body reads as
/// `arguments`. The result is untyped; [`Function::typed`] gives it the kind the script returns.
///
/// The body is written verbatim. It must be one `{ … }` block, whose braces balance outside
/// strings and comments as SurrealDB reads them; otherwise rendering fails, so the body cannot
/// close the function and continue as SurrealQL. Inside the block it is JavaScript, so it is not
/// raw SurrealQL, and the arguments are bound like any other values.
pub fn function_fn<T: Into<ValueLike>>(args: Vec<T>, body: impl Into<String>) -> Function {
    Function::script(body.into()).args(args)
}

/// Whether `body` is one `{ … }` block, read as SurrealDB's lexer reads a script body: braces
/// count outside `'`, `"` and `` ` `` strings (with `\` escapes) and `//` and `/* */` comments, and
/// the brace that closes the first one must be the body's last character.
pub(crate) fn is_one_block(body: &str) -> bool {
    let body = body.trim();
    let mut bytes = body.bytes().enumerate();
    if bytes.next().map(|(_, byte)| byte) != Some(b'{') {
        return false;
    }
    let mut depth = 1usize;
    while let Some((index, byte)) = bytes.next() {
        match byte {
            b'\'' | b'"' | b'`' => {
                if !skip_string(&mut bytes, byte) {
                    return false;
                }
            }
            b'/' if body.as_bytes().get(index + 1) == Some(&b'/') => {
                if !bytes.any(|(_, byte)| byte == b'\n') {
                    return false;
                }
            }
            b'/' if body.as_bytes().get(index + 1) == Some(&b'*') => {
                bytes.next();
                if !skip_block_comment(&mut bytes) {
                    return false;
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1 == body.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// Skips a string up to its closing `quote`; false when it never closes.
fn skip_string(bytes: &mut impl Iterator<Item = (usize, u8)>, quote: u8) -> bool {
    while let Some((_, byte)) = bytes.next() {
        if byte == quote {
            return true;
        }
        if byte == b'\\' {
            bytes.next();
        }
    }
    false
}

/// Skips a `/* … */` comment after its opening; false when it never closes.
fn skip_block_comment(bytes: &mut impl Iterator<Item = (usize, u8)>) -> bool {
    let mut star = false;
    for (_, byte) in bytes {
        if star && byte == b'/' {
            return true;
        }
        star = byte == b'*';
    }
    false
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
