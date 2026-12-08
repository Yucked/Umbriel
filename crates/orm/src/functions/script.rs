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

/// The characters that end a `//` comment in a script body, as SurrealDB's lexer reads it: line
/// feed, carriage return, and the line and paragraph separators.
const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

/// Whether `body` is one `{ … }` block, read as SurrealDB's lexer reads a script body: braces
/// count outside `'`, `"` and `` ` `` strings (with `\` escapes), `//` comments (up to a line
/// terminator) and `/* */` comments, and the brace that closes the first one must be the body's
/// last character.
pub(crate) fn is_one_block(body: &str) -> bool {
    let body = body.trim();
    let mut chars = body.char_indices().peekable();
    if chars.next().map(|(_, char)| char) != Some('{') {
        return false;
    }
    let mut depth = 1usize;
    while let Some((index, char)) = chars.next() {
        let closed = match char {
            '\'' | '"' | '`' => skip_string(&mut chars, char),
            '/' => match chars.next_if(|&(_, next)| next == '/' || next == '*') {
                Some((_, '/')) => chars.any(|(_, char)| LINE_TERMINATORS.contains(&char)),
                Some(_) => skip_block_comment(&mut chars),
                None => true,
            },
            '{' => {
                depth += 1;
                true
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1 == body.len();
                }
                true
            }
            _ => true,
        };
        // A string or comment the body never closes leaves the block open.
        if !closed {
            return false;
        }
    }
    false
}

/// Skips a string up to its closing `quote`; false when it never closes.
fn skip_string(chars: &mut impl Iterator<Item = (usize, char)>, quote: char) -> bool {
    while let Some((_, char)) = chars.next() {
        if char == quote {
            return true;
        }
        if char == '\\' {
            chars.next();
        }
    }
    false
}

/// Skips a `/* … */` comment after its opening; false when it never closes.
fn skip_block_comment(chars: &mut impl Iterator<Item = (usize, char)>) -> bool {
    let mut star = false;
    for (_, char) in chars {
        if star && char == '/' {
            return true;
        }
        star = char == '*';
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
