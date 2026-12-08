//! Calls (`orm/src/query/function.rs`): `Function::run` decodes typed results, custom functions
//! run, and method forms render and dispatch as SurrealDB 3.3.4 does.

use std::{collections::BTreeSet, time::Duration};

use umbriel::{
    ArrayLike, BytesLike, DatetimeLike, DurationLike, Field, GeometryLike, Model, NumberLike,
    ObjectLike, Operatable, Param, RecordIdLike, Render, Runnable, SetLike, StrandLike, ValueLike,
    closure, define_function,
    functions::{array, function, rand, string, type_},
    kinds,
};
use umbriel_tests::*;

#[tokio::test]
async fn a_skipped_optional_argument_is_a_render_error() {
    let name = StrandLike::from(Field::new("name"));
    let skipped = "the optional argument `end` is given without `start` before it";
    assert_render_error(&string::slice_fn("Alice", None::<i64>, Some(3)), skipped);
    assert_render_error(&name.slice(None::<i64>, Some(3)), skipped);
    assert_render_error(
        &array::fill_fn(vec![1, 2], 0, None::<i64>, Some(1)),
        skipped,
    );
    assert_render_error(
        &rand::id_fn(None::<i64>, Some(10)),
        "the optional argument `max` is given without `length` before it",
    );
    calls!(
        (
            string::slice_fn("Alice", Some(1), None::<i64>),
            "string::slice('Alice', 1)"
        ),
        (
            string::slice_fn("Alice", Some(1), Some(3)),
            "string::slice('Alice', 1, 3)"
        ),
        (
            string::slice_fn("Alice", None::<i64>, None::<i64>),
            "string::slice('Alice')"
        ),
        (name.slice(Some(1), None::<i64>), "name.slice(1)"),
        (rand::float_fn(Some((1, 2))), "rand::float(1, 2)"),
        (rand::float_fn(None::<(i64, i64)>), "rand::float()"),
    );
    let (db, _guard) = db().await;
    holds(&db, &string::slice_fn("Alice", Some(1), Some(3)), "'li'").await;
}

#[tokio::test]
async fn repeat_dispatches_by_the_receivers_type() {
    let (db, _guard) = db().await;
    let text = ValueLike::from("ab").repeat(2);
    let array = ValueLike::from(1).repeat(2);
    holds_all!(&db, [(text.clone(), "'abab'"), (array.clone(), "[1, 1]")]);
    assert_eq!(StrandLike::from(text).to_debug_sql(), "('ab').repeat(2)");
    assert_eq!(ArrayLike::from(array).to_debug_sql(), "(1).repeat(2)");
}

define_function!(greet(name: string) {
    return name;
});

#[tokio::test]
async fn run_returns_typed_results() {
    let (db, _guard) = db().await;
    let length: Option<i64> = string::len("Alice").run(&db).await.expect("ran");
    assert_eq!(length, Some(5));
    let distinct: Option<Vec<i64>> = array::distinct(vec![1, 1, 2]).run(&db).await.expect("ran");
    assert_eq!(distinct, Some(vec![1, 2]));
    let owner: Option<umbriel::RecordId<User>> =
        type_::record!("user", "alice").run(&db).await.expect("ran");
    assert_eq!(owner, Some(User::id("alice")));
    let nothing: Option<i64> = array::first(Vec::<i64>::new()).run(&db).await.expect("ran");
    assert_eq!(nothing, None, "`NONE` decodes as `None`");
}

#[tokio::test]
async fn custom_function_runs() {
    let (db, _guard) = db().await;
    greet_statement().run(&db).await.expect("defined");
    let greeting: Option<String> = greet!("Alice")
        .typed::<kinds::String>()
        .run(&db)
        .await
        .expect("ran");
    assert_eq!(greeting.as_deref(), Some("Alice"));
}

#[tokio::test]
async fn method_calls_render_and_run() {
    let (db, _guard) = db().await;
    let name = Field::new("name");
    calls!(
        (StrandLike::from(name.clone()).len(), "name.len()"),
        (
            StrandLike::from(name.clone()).slice(Some(1), None::<i64>),
            "name.slice(1)"
        ),
        (
            StrandLike::from(name).concat(["b", "c"]),
            "name.concat('b', 'c')"
        ),
        (NumberLike::from(Field::new("score")).abs(), "score.abs()"),
        (ArrayLike::from(Field::new("tags")).len(), "tags.len()"),
        (ArrayLike::from(Field::new("tags")).add(1), "tags.add(1)"),
        (SetLike::from(Field::new("tags")).len(), "tags.len()"),
        (
            BytesLike::from(Field::new("payload")).len(),
            "payload.len()"
        ),
        (
            ObjectLike::from(Field::new("settings")).keys(),
            "settings.keys()"
        ),
        (GeometryLike::from(Field::new("area")).area(), "area.area()"),
        (
            DatetimeLike::from(Field::new("created")).year(),
            "created.year()"
        ),
        (
            DurationLike::from(Field::new("elapsed")).days(),
            "elapsed.days()"
        ),
        (RecordIdLike::from(Field::new("owner")).tb(), "owner.tb()"),
        (
            ValueLike::from(Field::new("input")).type_of(),
            "input.type_of()"
        ),
        (
            ValueLike::from(Field::new("input")).to_string_value(),
            "input.to_string()"
        ),
        (
            ValueLike::from(Field::new("input")).chain(closure(["v"], |[v]| v.add(1))),
            "input.chain(|$v| $v + 1)",
        ),
        (StrandLike::from("a").len(), "('a').len()"),
        (NumberLike::from(-5).abs(), "(-5).abs()"),
    );
    holds_all!(
        &db,
        [
            (StrandLike::from("Alice").len(), "5"),
            (StrandLike::from("Alice").uppercase(), "'ALICE'"),
            (StrandLike::from(", ").join(["a", "b"]), "'a, b'"),
            (NumberLike::from(-5).abs(), "5"),
            (ArrayLike::from(vec![1, 1, 2]).distinct(), "[1, 2]"),
            (SetLike::from(BTreeSet::from([1, 2])).len(), "2"),
            (BytesLike::from(vec![1u8, 2]).len(), "2"),
            (DatetimeLike::from(datetime()).year(), "2021"),
            (
                DurationLike::from(Duration::from_secs(2 * 86_400)).days(),
                "2"
            ),
            (RecordIdLike::from(User::id("alice")).tb(), "'user'"),
            (ValueLike::from(1).type_of(), "'int'"),
            (
                ValueLike::from(2).chain(closure(["v"], |[v]| v.multiply(3))),
                "6"
            ),
        ]
    );
}

#[tokio::test]
async fn method_eligibility_follows_dispatch() {
    let (db, _guard) = db().await;
    holds_all!(
        &db,
        [
            (NumberLike::from(-2.5).abs(), "2.5"),
            (
                ValueLike::from("user").to_record(Some("alice")),
                "user:alice"
            ),
            (ValueLike::from(1.5).type_of(), "'float'"),
            (
                StrandLike::from("alice").similarity_smithwaterman("alicia"),
                "string::similarity::smithwaterman('alice', 'alicia')"
            ),
        ]
    );
}

#[tokio::test]
async fn an_unmapped_method_is_refused_by_surrealdb() {
    let (db, _guard) = db().await;
    let error = failure(&db, "RETURN 1.fixed(2);").await;
    assert!(
        error.contains("no such method found for the int type"),
        "{error}"
    );
}

#[tokio::test]
async fn a_method_on_the_wrong_runtime_type_errors() {
    let (db, _guard) = db().await;
    let call = StrandLike::from(Param::new("x")).uppercase();
    assert_eq!(call.to_debug_sql(), "$x.uppercase()");
    let error = failure(&db, &format!("LET $x = 5; RETURN {};", call.to_debug_sql())).await;
    assert!(
        error.contains("no such method found for the int type"),
        "{error}"
    );
}

#[test]
fn script_typed_result() {
    let script =
        function!((Field::new("score")), "{ return arguments[0] * 2; }").typed::<kinds::Int>();
    let doubled = NumberLike::from(script.clone()).to_debug_sql();
    assert_eq!(doubled, "function(score) { return arguments[0] * 2; }");
    assert_parses(&format!("RETURN {doubled};"));
    let script = function!((Param::new("value")), "{ return arguments[0] * 2; }");
    assert!(script.to_debug_sql().starts_with("function($value) "));
    assert_parses(&format!("RETURN {};", script.to_debug_sql()));
    assert_eq!(
        string::len(StrandLike::from(Field::new("name"))).to_debug_sql(),
        "string::len(name)"
    );
}

/// UMB-006: a body that closes the function early, or leaves a brace open, fails to render, so it
/// cannot continue as SurrealQL.
#[test]
fn a_script_body_must_be_one_block() {
    for body in ACCEPTED_BODIES {
        let rendered = script(body).to_query();
        assert!(rendered.is_ok(), "{body}: {rendered:?}");
    }
    for body in REFUSED_BODIES {
        assert_render_error(&script(body), "one `{ … }` block");
    }
}

/// Script bodies the check accepts.
const ACCEPTED_BODIES: [&str; 9] = [
    "{ return 1; }",
    "{ if (arguments[0]) { return '}'; } return \"{\"; }",
    "{ return `}`; // }\n }",
    "{ /* } */ return 1; }",
    "{ return 'it\\'s }'; }",
    "  { return 1; }  ",
    // A line comment ends at any JavaScript line terminator.
    "{ return 1; // }\r}",
    "{ return 1; // }\u{2028}}",
    "{ return '\u{e9}}'; /** } **/ }",
];

/// Script bodies the check refuses.
const REFUSED_BODIES: [&str; 10] = [
    // The comment ends at the carriage return, so the brace after it closes the function.
    "{ // x\r } ; DELETE user; function() { //\n }",
    "{ // x\u{2029} } ; DELETE user; function() { //\n }",
    "return 1;",
    "{ return 1; }; DELETE user; function() { return 2; }",
    "{ return 1; } }",
    "{ return 1;",
    "{ return '}; }",
    "{ return 1; /* }",
    "{ return 1; // }",
    "",
];

fn script(body: &str) -> umbriel::Function {
    umbriel::functions::function_fn(vec![Field::new("score")], body)
}

/// Whether SurrealDB's own script lexer, the one its parser runs after `function(args)`, reads
/// `body` as one block that ends at the body's last character. SurrealDB's parser 3.3.4.
fn lexer_reads_one_block(body: &str) -> bool {
    use surrealdb_syn::{
        lexer::{Lexer, compound::javascript},
        token::{Delim, TokenKind},
    };
    let body = body.trim();
    let mut lexer = Lexer::new(body.as_bytes());
    let start = lexer.next_token();
    start.kind == TokenKind::OpenDelim(Delim::Brace)
        && lexer.lex_compound(start, javascript).is_ok()
        && lexer.assert_finished().is_ok()
}

/// The check agrees with SurrealDB's script lexer on where the body ends: a body is accepted
/// exactly when the lexer's block ends at its last character, so nothing after it is read as
/// SurrealQL. An accepted body also parses as one call expression.
#[test]
fn the_script_body_check_agrees_with_the_lexer() {
    for (bodies, accepted) in [
        (ACCEPTED_BODIES.as_slice(), true),
        (REFUSED_BODIES.as_slice(), false),
    ] {
        for body in bodies {
            assert_eq!(
                lexer_reads_one_block(body),
                accepted,
                "the lexer and the check disagree on {body:?}"
            );
            if accepted {
                let call = format!("function() {body}");
                assert!(surrealdb_syn::expr(&call).is_ok(), "{call:?}");
            }
        }
    }
}

/// A checked body is not raw text, so literal arguments stay bound.
#[test]
fn a_script_call_binds_its_arguments() {
    let query = function!((21), "{ return arguments[0] * 2; }")
        .to_query()
        .expect("renders");
    assert_eq!(query.sql(), "function($_p0) { return arguments[0] * 2; }");
}

fn doubled() -> umbriel::Function<kinds::Int> {
    function!((21), "{ return arguments[0] * 2; }").typed::<kinds::Int>()
}

/// The embedded JavaScript runs with its arguments on a server that allows scripting.
#[tokio::test]
async fn script_runs() {
    let (db, _guard) = db().await;
    holds(&db, &doubled(), "42").await;
    // Through `Function::run`, with the argument bound.
    assert_eq!(bound::<i64, _>(&db, &doubled()).await, Some(42));
    holds(
        &db,
        &function!(
            ("Alice", "Bob"),
            "{ return arguments[0] + ' and ' + arguments[1]; }"
        ),
        "'Alice and Bob'",
    )
    .await;
}

/// A server refuses scripting unless the capability is on (it is off by default).
#[tokio::test]
async fn script_is_refused_without_the_scripting_capability() {
    let (db, _guard) = restricted_db().await;
    let error = call_failure(&db, &doubled()).await;
    assert!(
        error.contains("Scripting functions are not allowed"),
        "{error}"
    );
}
