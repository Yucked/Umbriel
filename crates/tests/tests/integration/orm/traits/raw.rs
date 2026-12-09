//! Raw text (`orm/src/traits/raw.rs`): caller-written SurrealQL is kept apart from bound values;
//! definitions the derive renders inline are not.

use umbriel_tests::{support::query::*, *};

/// UMB-028: a generated definition names no generated parameter, so it can run in the same query
/// as bound values.
#[tokio::test]
async fn a_generated_definition_shares_a_query_with_bound_values() {
    let (db, _guard) = db().await;
    let query = chain(User::define_table()).chain(
        select(All)
            .from(Table::from("user"))
            .where_(Field::new("name").equal("Alice")),
    );
    let rendered = query.to_query().expect("a definition is not raw text");
    assert!(rendered.sql().contains("$_p0"), "{}", rendered.sql());
    query.run(&db).await.expect("ran");
}

#[test]
fn a_definition_holding_raw_text_is_still_raw() {
    let inlined = Raw::inline(&Raw::new("RETURN $_p0;"));
    let mixed = chain(inlined).chain(select(All).from(Table::from("user")).limit(1));
    let error = mixed.to_query().expect_err("rejected");
    assert!(
        error
            .to_string()
            .contains("raw SurrealQL cannot share a query"),
        "{error}"
    );
}
