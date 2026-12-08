//! Running statements (`orm/src/traits/statements.rs`): decoding a chosen statement's result.

use umbriel::StatementIndex;
use umbriel_tests::{support::query::*, *};

/// UMB-019: a chain decodes the statement it is asked for, not only the first.
#[tokio::test]
async fn get_data_of_decodes_the_chosen_statement() {
    let (db, _guard) = db().await;
    let query = chain(let_("x").equal_to(41))
        .chain(return_(Param::new("x").add(1)))
        .chain(return_("last"));

    let first: Option<i64> = query.get_data(&db).await.expect("ran");
    assert_eq!(first, None, "a LET returns NONE");
    let second: Option<i64> = query
        .get_data_of(&db, StatementIndex::At(1))
        .await
        .expect("ran");
    assert_eq!(second, Some(42));
    let last: Option<String> = query
        .get_data_of(&db, StatementIndex::Last)
        .await
        .expect("ran");
    assert_eq!(last.as_deref(), Some("last"));
    let past = query
        .get_data_of::<i64>(&db, StatementIndex::At(3))
        .await;
    assert!(matches!(past, Err(umbriel::Error::Conversion(_))), "{past:?}");
}
