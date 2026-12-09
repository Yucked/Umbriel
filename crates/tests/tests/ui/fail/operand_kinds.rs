use umbriel::{Field, Operatable};

// Each operator takes only the right operands SurrealDB accepts for it.
fn main() {
    let age = Field::new("age");
    // `*`, `/` and `%` take a number.
    let _ = age.multiply("two");
    let _ = age.divide(true);
    let _ = age.modulo("three");
    // `-` takes no string, and `+` no boolean.
    let _ = age.subtract("one");
    let _ = age.add(true);
    let _ = age.clone() - "one";
    // `IN` looks inside a collection, not a number.
    let _ = age.inside(18);
}
