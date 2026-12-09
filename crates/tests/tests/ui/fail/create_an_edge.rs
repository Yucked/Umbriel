use umbriel::{LinkOne, Node, RecordId, Surreal, SurrealCrud, engine::any::Any, model};

#[model(node, table = "user")]
pub struct User {
    pub id: RecordId<Self>,
}

#[model(edge, table = "follows")]
pub struct Follows<In: Node, Out: Node> {
    pub id: RecordId<Self>,
    #[orm(link_one = "In")]
    pub r#in: LinkOne<In>,
    #[orm(link_one = "Out")]
    pub out: LinkOne<Out>,
}

// An edge is created by relating its endpoints, so `create` needs a node.
async fn create(db: &Surreal<Any>, edge: Follows<User, User>) {
    let _ = edge.create(db).await;
}

fn main() {}
