//! Filters (`orm/src/query/filter.rs`): conditions grouped in the order they are chained, and
//! `cond!`.

use umbriel_tests::support::query::*;

#[test]
fn conditions_group_in_the_order_they_are_chained() {
    let age = Field::new("age");
    let name = Field::new("name");
    let title = Field::new("title");
    assert_eq!(cond(age.greater_than(18)).to_debug_sql(), "age > 18");
    assert_eq!(
        cond(age.greater_than(18))
            .and(name.contains("Alice"))
            .or(title.equal("Professor"))
            .to_debug_sql(),
        "((age > 18) AND (name CONTAINS 'Alice')) OR (title = 'Professor')"
    );
    let either = cond(age.greater_than(18))
        .or(title.equal("Professor"))
        .parenthesized();
    assert_eq!(
        either.to_debug_sql(),
        "((age > 18) OR (title = 'Professor'))"
    );
    assert_eq!(
        cond(either.clone()).and(name.is("Alice")).to_debug_sql(),
        "((age > 18) OR (title = 'Professor')) AND (name IS 'Alice')"
    );
    assert_eq!(umbriel::Filter::default().to_debug_sql(), "");
}

#[test]
fn an_empty_filter_adds_nothing_when_combined() {
    let age = Field::new("age");
    let empty = umbriel::Filter::default();
    assert!(empty.is_empty());
    assert_eq!(
        empty.clone().and(age.greater_than(18)).to_debug_sql(),
        "age > 18"
    );
    assert_eq!(
        empty.clone().or(age.greater_than(18)).to_debug_sql(),
        "age > 18"
    );
    assert_eq!(
        cond(age.greater_than(18)).and(empty.clone()).to_debug_sql(),
        "age > 18"
    );
    assert_eq!(cond(age.greater_than(18)).and(E).to_debug_sql(), "age > 18");
    assert!(empty.clone().and(empty).is_empty());
    // A group keeps its parentheses when it becomes the whole filter.
    let either = cond(age.less_than(5))
        .or(age.greater_than(90))
        .parenthesized();
    assert_eq!(
        umbriel::Filter::default()
            .and(either)
            .and(age.not_equal(50))
            .to_debug_sql(),
        "((age < 5) OR (age > 90)) AND (age != 50)"
    );
    // An empty filter stays empty when grouped, so it still adds nothing.
    let grouped = umbriel::Filter::default().parenthesized();
    assert!(grouped.is_empty());
    assert_eq!(grouped.to_debug_sql(), "");
    assert_eq!(grouped.and(age.equal(50)).to_debug_sql(), "age = 50");
}

#[test]
fn an_empty_condition_writes_no_where_clause() {
    let table = Table::new("person");
    assert_eq!(
        select(All)
            .from(table.clone())
            .where_(umbriel::Filter::default())
            .to_debug_sql(),
        "SELECT * FROM person;"
    );
    assert_eq!(
        select(All).from(table).where_(E).to_debug_sql(),
        "SELECT * FROM person;"
    );
}

#[test]
fn the_cond_macro_builds_the_same_filters() {
    let age = Field::new("age");
    let name = Field::new("name");
    let title = Field::new("title");
    assert_eq!(umbriel::cond!(age > 18).to_debug_sql(), "age > 18");
    assert_eq!(
        umbriel::cond!((age > 18) AND (name = "Alice") OR (title == "Professor")).to_debug_sql(),
        cond(age.greater_than(18))
            .and(name.equal("Alice"))
            .or(title.exactly_equal("Professor"))
            .to_debug_sql()
    );
    assert_eq!(
        umbriel::cond!((age >= 18) AND (age <= 120)).to_debug_sql(),
        "(age >= 18) AND (age <= 120)"
    );
    assert_eq!(
        umbriel::cond!((name CONTAINS "Al") OR (age < 5)).to_debug_sql(),
        "(name CONTAINS 'Al') OR (age < 5)"
    );
}
