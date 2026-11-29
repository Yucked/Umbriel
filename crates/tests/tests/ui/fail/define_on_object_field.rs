use umbriel::{model, statements::DefineFieldStatement};

fn define_label() -> DefineFieldStatement {
    unimplemented!()
}

// An object's fields are defined where it is embedded or flattened, which a hand-written
// `define` cannot follow.
#[model(object)]
pub struct Badge {
    #[orm(ty = "string", define = define_label())]
    pub label: String,
}

fn main() {}
