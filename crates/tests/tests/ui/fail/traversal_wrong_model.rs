use umbriel::{E, LinkOne, Model, Node, RecordId, Relate, model, traverse};

#[model(node, table = "person")]
pub struct Person {
    pub id: RecordId<Self>,
    #[orm(relate(model = "PersonKnowsPerson", connection = "->knows->person"))]
    pub friends: Relate<Person>,
}

#[model(node, table = "robot")]
pub struct Robot {
    pub id: RecordId<Self>,
}

#[model(edge, table = "knows")]
pub struct Knows<In: Node, Out: Node> {
    pub id: RecordId<Self>,
    #[orm(link_one = "In")]
    pub r#in: LinkOne<In>,
    #[orm(link_one = "Out")]
    pub out: LinkOne<Out>,
}

pub type PersonKnowsPerson = Knows<Person, Person>;

// Q25a: a traversal is typed by the model it ends at.
fn main() {
    let _: umbriel::Result<umbriel::Traversal<Robot>> =
        traverse(Person::with(Person::id("alice")).knows__(E).person(E));
}
