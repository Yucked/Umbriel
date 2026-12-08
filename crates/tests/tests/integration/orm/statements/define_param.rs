//! `DEFINE PARAM` (`orm/src/statements/define_param.rs`): its single-form `PERMISSIONS`, and
//! what they let a record user read.

use umbriel_tests::{support::statements::*, *};

/// A record user may read a `PERMISSIONS FULL` param, and reading a `PERMISSIONS NONE` one is
/// refused (S23, left by #13 for #15's record-access setup). SurrealDB 3.3.4 refuses it as a
/// statement error without the `NotAllowed` kind.
#[tokio::test]
async fn permissions_decide_what_a_record_user_reads() {
    let (db, guard) = db().await;
    for definition in [
        define_param(&Param::new("public"))
            .value("Hello")
            .permissions_full(),
        define_param(&Param::new("secret"))
            .value("Hidden")
            .permissions_none(),
    ] {
        definition.run(&db).await.expect("defined");
    }
    let user = record_user(&db, &guard, "Alice").await;
    let public: String = read(&user, "RETURN $public;").await;
    assert_eq!(public, "Hello");
    assert!(
        Raw::new("RETURN $secret;").run(&user).await.is_err(),
        "PERMISSIONS NONE refuses the param"
    );
}

#[test]
fn permissions_take_none_full_or_a_condition() {
    let greeting = Param::new("greeting");
    assert_sql(
        &define_param(&greeting).value("Hello").permissions_none(),
        "DEFINE PARAM $greeting VALUE 'Hello' PERMISSIONS NONE;",
    );
    assert_sql(
        &define_param(&greeting).value("Hello").permissions_full(),
        "DEFINE PARAM $greeting VALUE 'Hello' PERMISSIONS FULL;",
    );
    assert_sql(
        &define_param(&greeting)
            .value("Hello")
            .permissions_where(Param::new("public").is(true)),
        "DEFINE PARAM $greeting VALUE 'Hello' PERMISSIONS WHERE $public IS true;",
    );
}

#[test]
fn the_last_permission_wins() {
    let statement = define_param(&Param::new("greeting"))
        .value("Hello")
        .permissions_none()
        .permissions_full();
    assert_eq!(
        statement.to_debug_sql(),
        "DEFINE PARAM $greeting VALUE 'Hello' PERMISSIONS FULL;"
    );
}

#[test]
fn permissions_follow_the_comment() {
    assert_sql(
        &define_param(&Param::new("greeting"))
            .value("Hello")
            .comment("shown on sign-in")
            .permissions_none(),
        "DEFINE PARAM $greeting VALUE 'Hello' COMMENT 'shown on sign-in' PERMISSIONS NONE;",
    );
}
