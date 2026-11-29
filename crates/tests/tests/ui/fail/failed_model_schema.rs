use umbriel::{RecordId, SchemaGetter, model};

// D18: the derive's error is the only one, even where code gets the failed model's schema.
#[model(node, table = "person")]
pub struct User {
    pub id: RecordId<Self>,
}

fn main() {
    let _ = User::schema();
}
