//! Transactions (`orm/src/statements/transaction.rs`): what a transaction may hold.

use umbriel_tests::{support::statements::*, *};

/// UMB-019: SurrealDB refuses a `BEGIN` inside a transaction, so a transaction nested directly,
/// through a chain or through a block fails to render.
#[test]
fn a_transaction_cannot_hold_another() {
    let inner = || {
        begin_transaction()
            .query(select(All).from(SpaceShip::table()))
            .commit_transaction()
    };
    let nested = "a transaction cannot contain another transaction";
    assert_render_error(
        &begin_transaction().query(inner()).commit_transaction(),
        nested,
    );
    assert_render_error(
        &begin_transaction()
            .query(chain(select(All).from(SpaceShip::table())).chain(inner()))
            .cancel_transaction(),
        nested,
    );
    // Transactions one after another are fine.
    let sequential = chain(inner()).chain(inner());
    assert!(sequential.to_query().is_ok());
    assert_parses(&sequential.to_debug_sql());
}

/// `USE` runs inside a transaction like any other statement (3.3.4 `dbs/executor.rs`).
#[tokio::test]
async fn use_runs_inside_a_transaction() {
    let (db, guard) = db().await;
    let transaction = begin_transaction()
        .query(use_().database(guard.database()))
        .query(create::<SpaceShip>(SpaceShip::table()).content(space_ship("apollo", "Apollo")))
        .commit_transaction();
    run(&db, transaction).await;
    assert_eq!(ships(&db).await, ["Apollo"]);
}
