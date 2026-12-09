//! Names (`orm/src/query/idiom.rs`): function paths, as the function builders take them.

use umbriel::{
    FunctionPath, Render,
    statements::{alter_function, remove_function},
};
use umbriel_tests::*;

/// #33 3.7: every function builder takes a `FunctionPath`, from a literal, a borrowed `str` or a
/// `String`, and checks it the same way when rendering.
#[test]
fn function_paths_convert_and_are_checked_once() {
    let owned = String::from("math::add_one");
    let borrowed: &str = &owned;
    assert_eq!(FunctionPath::from(borrowed), FunctionPath::from(owned.clone()));
    assert_eq!(
        remove_function(owned.clone()).to_debug_sql(),
        "REMOVE FUNCTION fn::math::add_one;"
    );
    assert_eq!(
        remove_function(borrowed).to_debug_sql(),
        "REMOVE FUNCTION fn::math::add_one;"
    );
    for hostile in ["fn::add_one", "add-one", "a::::b", ""] {
        assert_render_error(&remove_function(hostile), "invalid function name");
        assert_render_error(&alter_function(hostile), "invalid function name");
    }
}
