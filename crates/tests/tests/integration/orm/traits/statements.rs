//! Running statements (`orm/src/traits/statements.rs`): decoding a chosen statement's result.

use umbriel::{Error, SetterAssignable, StatementIndex, statements::create};
use umbriel_tests::{support::query::*, *};

/// UMB-019: a chain decodes the statement it is asked for, not only the first. Only the last
/// statement is a `RETURN`, so selection does not depend on whether statements after a top-level
/// `RETURN` run (SurrealDB 4.0 changes that).
#[tokio::test]
async fn get_data_of_decodes_the_chosen_statement() {
    let (db, _guard) = db().await;
    let query = chain(let_("x").equal_to(41))
        .chain(
            create::<SpaceShip>(SpaceShip::table())
                .set(SpaceShip::schema().name.equal_to("Apollo")),
        )
        .chain(return_(Param::new("x").add(1)));

    let first: Option<i64> = query.get_data(&db).await.expect("ran");
    assert_eq!(first, None, "a LET returns NONE");
    let created: Option<Vec<Value>> = query
        .get_data_of(&db, StatementIndex::At(1))
        .await
        .expect("ran");
    assert_eq!(created.map(|rows| rows.len()), Some(1));
    let last: Option<i64> = query
        .get_data_of(&db, StatementIndex::Last)
        .await
        .expect("ran");
    assert_eq!(last, Some(42));
}

/// A position the response does not have is an error, not the `NONE` a statement can return.
#[tokio::test]
async fn a_missing_statement_is_not_none() {
    let (db, _guard) = db().await;
    let query = chain(let_("x").equal_to(41)).chain(return_(Param::new("x")));
    let none: Option<i64> = query
        .get_data_of(&db, StatementIndex::At(0))
        .await
        .expect("a LET is a statement");
    assert_eq!(none, None);
    let past = query.get_data_of::<i64>(&db, StatementIndex::At(2)).await;
    assert!(
        matches!(
            past,
            Err(Error::NoSuchStatement {
                index: 2,
                statements: 2
            })
        ),
        "{past:?}"
    );
}
