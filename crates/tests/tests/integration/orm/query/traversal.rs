//! Typed traversals (`orm/src/query/traversal.rs`, Q25a): a graph path built from a model's
//! schema decodes to the ids of the model it ends at, over any number of hops.

use pretty_assertions::assert_eq;
use surrealdb::{Surreal, engine::any::Any};
use umbriel::{
    E, LinkOne, Model, Node, RecordId, Relate, Render, SchemaGetter, model, traverse, types::ToSql,
};
use umbriel_tests::*;

#[model(node, table = "person")]
#[derive(Debug, Clone)]
pub struct Person {
    pub id: RecordId<Self>,
    #[orm(relate(model = "PersonKnowsPerson", connection = "->knows->person"))]
    pub friends: Relate<Person>,
}

#[model(edge, table = "knows")]
#[derive(Debug, Clone)]
pub struct Knows<In: Node, Out: Node> {
    pub id: RecordId<Self>,
    #[orm(link_one = "In")]
    pub r#in: LinkOne<In>,
    #[orm(link_one = "Out")]
    pub out: LinkOne<Out>,
}

pub(crate) type PersonKnowsPerson = Knows<Person, Person>;

/// Alice knows Bob, Bob knows Carol and Dan.
async fn acquaintances() -> (Surreal<Any>, TestDb) {
    let (db, guard) = db().await;
    assert!(
        succeeds(
            &db,
            "RELATE person:alice->knows->person:bob; \
             RELATE person:bob->knows->person:carol; \
             RELATE person:bob->knows->person:dan;"
        )
        .await,
        "the relations are created"
    );
    (db, guard)
}

fn keys(ids: &[RecordId<Person>]) -> Vec<String> {
    let mut keys = ids
        .iter()
        .map(|id| umbriel::types::RecordId::from(id).to_sql())
        .collect::<Vec<_>>();
    keys.sort();
    keys
}

#[tokio::test]
async fn a_two_hop_traversal_decodes_to_the_last_models_ids() {
    let (db, _guard) = acquaintances().await;
    let friends_of_friends: Vec<RecordId<Person>> = traverse(
        Person::with(Person::id("alice"))
            .knows__(E)
            .person(E)
            .knows__(E)
            .person(E),
    )
    .expect("a graph path")
    .execute(&db)
    .await
    .expect("traversed");
    assert_eq!(keys(&friends_of_friends), ["person:carol", "person:dan"]);

    let friends = traverse(Person::with(Person::id("alice")).knows__(E).person(E))
        .expect("a graph path")
        .execute(&db)
        .await
        .expect("traversed");
    assert_eq!(keys(&friends), ["person:bob"]);
}

/// A traversal ending at an edge reaches the edge's records.
#[tokio::test]
async fn a_traversal_ending_at_an_edge_decodes_to_its_ids() {
    let (db, _guard) = acquaintances().await;
    let edges: Vec<RecordId<PersonKnowsPerson>> =
        traverse(Person::with(Person::id("bob")).knows__(E))
            .expect("a graph path")
            .execute(&db)
            .await
            .expect("traversed");
    assert_eq!(edges.len(), 2, "{edges:?}");
}

#[test]
fn a_traversal_renders_as_its_return() {
    let path = Person::with(Person::id("alice")).knows__(E).person(E);
    assert_eq!(
        traverse(path).expect("a graph path").to_debug_sql(),
        "RETURN person:alice->knows->person;"
    );
}

/// A bare schema or record takes no graph step, so it names no records to reach.
#[test]
fn a_path_without_a_graph_step_is_refused() {
    for result in [
        traverse(Person::schema()),
        traverse(Person::with(Person::id("alice"))),
    ] {
        assert!(
            matches!(
                &result,
                Err(umbriel::Error::QueryBuilder(errors))
                    if errors[..] == [umbriel::BuildError::new(
                        umbriel::BuildErrorKind::MissingClause,
                        "a traversal needs at least one graph step, such as `.knows__(E)`",
                    )]
            ),
            "{result:?}"
        );
    }
}
