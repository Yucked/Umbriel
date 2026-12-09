use umbriel::{
    Render, chain,
    statements::{alter_index, define_function, define_index, let_, rebuild_index, return_},
};

// UMB-066: a builder whose required part is missing is not a statement, so it cannot render.
fn main() {
    // A `LET` needs its value.
    let _ = let_("count").to_debug_sql();
    let _ = let_("count").typed::<i64>().to_debug_sql();
    // A function definition needs its body; options come after it.
    let _ = define_function("one").to_debug_sql();
    let _ = define_function("one").overwrite().body(chain(return_(1)));
    // An index needs its table.
    let _ = define_index("by_name").unique();
    let _ = alter_index("by_name").comment("names");
    let _ = rebuild_index("by_name").to_debug_sql();
}
