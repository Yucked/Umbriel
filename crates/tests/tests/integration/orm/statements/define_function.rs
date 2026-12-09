//! `DEFINE FUNCTION` (`orm/src/statements/define_function.rs`) and the function name check it
//! shares with `REMOVE FUNCTION`: a name is the path after `fn::`, made of identifiers.

use surrealdb::types::Kind;
use umbriel::{
    Field, Operatable, Param, Render, Runnable, chain,
    statements::{
        DefineFunctionInit, DefineFunctionStatement, FunctionArgument, define_function,
        remove_function, return_,
    },
};
use umbriel_tests::*;

/// Names that would carry SurrealQL of their own, or are not paths of identifiers.
const HOSTILE: [&str; 10] = [
    "add_one; REMOVE TABLE user",
    "add_one() {}; DEFINE USER x",
    "add_one -- comment",
    "math::",
    "::add_one",
    "math::::add_one",
    "1st",
    "add-one",
    "`add_one`",
    "",
];

fn add_one(name: &str) -> DefineFunctionStatement {
    let x = Param::new("x");
    signature(name).body(chain(return_(Field::from(&x).add(1))))
}

/// `add_one`, declared to return `kind`.
fn add_one_returning(name: &str, kind: Kind) -> DefineFunctionStatement {
    let x = Param::new("x");
    signature(name)
        .returns(kind)
        .body(chain(return_(Field::from(&x).add(1))))
}

fn signature(name: &str) -> DefineFunctionInit {
    define_function(name).arguments(vec![FunctionArgument {
        name: Param::new("x"),
        type_: Kind::Int,
    }])
}

#[test]
fn a_path_of_identifiers_renders_on_both_builders() {
    assert_sql(
        &add_one("math::add_one"),
        "DEFINE FUNCTION fn::math::add_one($x: int) {\nRETURN $x + 1;\n};",
    );
    assert_sql(
        &remove_function("math::add_one"),
        "REMOVE FUNCTION fn::math::add_one;",
    );
}

#[test]
fn a_return_kind_and_permissions_render_in_the_parsed_order() {
    let sql = add_one_returning("add_one", Kind::Int)
        .comment("adds one")
        .permissions_where(Param::new("auth").is_not(umbriel::NONE))
        .to_debug_sql();
    assert_eq!(
        sql,
        "DEFINE FUNCTION fn::add_one($x: int) -> int {\nRETURN $x + 1;\n} COMMENT 'adds one' \
         PERMISSIONS WHERE $auth IS NOT NONE;"
    );
    assert_parses(&sql);
    assert_sql(
        &add_one("add_one").permissions_none(),
        "DEFINE FUNCTION fn::add_one($x: int) {\nRETURN $x + 1;\n} PERMISSIONS NONE;",
    );
    assert_sql(
        &add_one("add_one").permissions_full(),
        "DEFINE FUNCTION fn::add_one($x: int) {\nRETURN $x + 1;\n} PERMISSIONS FULL;",
    );
}

/// A record user may call a `PERMISSIONS FULL` function, and calling a `PERMISSIONS NONE` one is
/// refused.
#[tokio::test]
async fn permissions_decide_what_a_record_user_calls() {
    let (db, guard) = db().await;
    for definition in [
        add_one("open").permissions_full(),
        add_one("closed").permissions_none(),
    ] {
        definition.run(&db).await.expect("defined");
    }
    let user = umbriel_tests::support::statements::record_user(&db, &guard, "Alice").await;
    let result: i64 = read(&user, "RETURN fn::open(41);").await;
    assert_eq!(result, 42);
    assert!(
        !succeeds(&user, "RETURN fn::closed(41);").await,
        "PERMISSIONS NONE refuses the call"
    );
}

/// SurrealDB checks the returned value against the declared kind.
#[tokio::test]
async fn a_return_kind_is_enforced() {
    let (db, _guard) = db().await;
    add_one_returning("add_one", Kind::String)
        .run(&db)
        .await
        .expect("the function is defined");
    assert!(!succeeds(&db, "RETURN fn::add_one(41);").await);
    add_one_returning("add_one", Kind::Int)
        .overwrite()
        .run(&db)
        .await
        .expect("the function is redefined");
    let result: i64 = read(&db, "RETURN fn::add_one(41);").await;
    assert_eq!(result, 42);
}

#[test]
fn hostile_names_fail_without_being_written() {
    for hostile in HOSTILE {
        let define = add_one(hostile);
        assert_render_error(&define, "invalid function name");
        let remove = remove_function(hostile);
        assert_render_error(&remove, "invalid function name");
        if !hostile.is_empty() {
            assert!(!define.to_debug_sql().contains(hostile), "{hostile}");
            assert!(!remove.to_debug_sql().contains(hostile), "{hostile}");
        }
    }
}

#[test]
fn a_name_given_with_fn_fails_with_a_hint() {
    for name in ["fn::greet", "fn::math::add_one", "fn"] {
        assert_render_error(&add_one(name), "pass the name without `fn::`");
        assert_render_error(&remove_function(name), "pass the name without `fn::`");
    }
}

#[tokio::test]
async fn a_defined_function_runs_and_is_removed() {
    let (db, _guard) = db().await;
    add_one("math::add_one")
        .run(&db)
        .await
        .expect("the function is defined");
    let result: i64 = read(&db, "RETURN fn::math::add_one(41);").await;
    assert_eq!(result, 42);

    remove_function("math::add_one")
        .run(&db)
        .await
        .expect("the function is removed");
    assert!(!succeeds(&db, "RETURN fn::math::add_one(1);").await);
}

/// A defined function and param are usable, and the function is gone once removed.
mod definitions {
    use umbriel_tests::{support::statements::*, *};

    #[tokio::test]
    async fn params_and_functions_are_usable_after_definition() {
        let (db, _guard) = db().await;
        umbriel::create_param_name_fn!(greeting);
        run(&db, define_param(greeting()).value("Hello")).await;
        let value: String = read(&db, "RETURN $greeting;").await;
        assert_eq!(value, "Hello");

        let total = Param::new("total");
        run(
            &db,
            define_function("add_one")
                .arguments(vec![umbriel::statements::FunctionArgument {
                    name: total.clone(),
                    type_: Kind::Int,
                }])
                .body(chain(return_(Field::from(&total).add(1)))),
        )
        .await;
        let result: i64 = read(&db, "RETURN fn::add_one(41);").await;
        assert_eq!(result, 42);

        run(&db, remove_function("add_one")).await;
        assert!(Raw::new("RETURN fn::add_one(1);").run(&db).await.is_err());
        run(&db, remove_param("greeting")).await;
    }
}
