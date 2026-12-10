//! The remaining exported macros (`umbriel-macros` `lib.rs`): `define_function!`,
//! `object!`/`object_partial!`, `let_!` and `pick!`.

mod models;
mod query;

use umbriel_tests::{support::macros::*, *};

mod definitions {
    use super::*;

    define_function!(double(amount: int) {
        return amount.multiply(2);
    });

    define_function!(ship_named(key: string, fallback: option<string>) {
        let ships = select(All).from(SpaceShip::table()).where_(SpaceShip::schema().name.equal(key));
        if ships.with_path::<SpaceShip>([0usize]).id.is_not(NONE) {
            return ships.with_path::<SpaceShip>([0usize]).name;
        } else {
            return fallback;
        };
    });

    define_function!(tripled(amount: int) -> int {
        return amount.multiply(3);
    });

    define_function!(labels(names: array<string>) -> option<array<string>> {
        return names;
    });

    define_function!(profile(age: int) -> { age: int } | string {
        return age;
    });

    /// S22: a declared return kind is written on the definition and types the call's result.
    #[test]
    fn a_return_kind_types_the_call() {
        let definition = tripled_statement().to_debug_sql();
        assert_eq!(
            definition,
            "DEFINE FUNCTION fn::tripled($amount: int) -> int {\nRETURN $amount * 3;\n};"
        );
        assert_parses(&definition);
        let call: umbriel::Function<umbriel::kinds::Int> = tripled!(7);
        assert_eq!(
            umbriel::NumberLike::from(call).to_debug_sql(),
            "fn::tripled(7)"
        );
        let definition = labels_statement().to_debug_sql();
        assert!(
            definition.contains(") -> none | array<string> {"),
            "{definition}"
        );
        assert_parses(&definition);
        let _: umbriel::Function<
            umbriel::kinds::Optional<umbriel::kinds::Array<umbriel::kinds::String>>,
        > = labels!(Param::new("names"));
    }

    /// A return kind may hold braces of its own: an object literal in a union.
    #[test]
    fn a_return_kind_may_be_an_object_literal() {
        let definition = profile_statement().to_debug_sql();
        assert!(
            definition.starts_with("DEFINE FUNCTION fn::profile($age: int) -> {"),
            "{definition}"
        );
        assert!(definition.contains("| string {"), "{definition}");
        assert_parses(&definition);
        assert_eq!(profile!(30).to_debug_sql(), "fn::profile(30)");
    }

    /// Trailing optional arguments can be left out of a call; one given as `None` before a given
    /// argument keeps its position as `NONE`.
    #[tokio::test]
    async fn trailing_optional_arguments_can_be_left_out() {
        assert_eq!(
            ship_named!("Apollo").to_debug_sql(),
            "fn::ship_named('Apollo')"
        );
        let (db, _guard) = db().await;
        // The body reads `space_ship`, and SurrealDB 3 refuses a read from an undefined table.
        SpaceShip::define_table()
            .run(&db)
            .await
            .expect("table defined");
        ship_named_statement().run(&db).await.expect("defined");
        let omitted: Option<String> = ship_named!("Apollo").run(&db).await.expect("ran");
        assert_eq!(omitted, None);
        let given: Option<String> = ship_named!("Apollo", Some(umbriel::ValueLike::from("Gemini")))
            .run(&db)
            .await
            .expect("ran");
        assert_eq!(given.as_deref(), Some("Gemini"));
    }

    #[tokio::test]
    async fn a_declared_return_kind_runs() {
        let (db, _guard) = db().await;
        tripled_statement().run(&db).await.expect("defined");
        let tripled: Option<i64> = tripled!(7).run(&db).await.expect("ran");
        assert_eq!(tripled, Some(21));
    }

    #[test]
    fn functions_render_their_definition_and_calls() {
        assert_eq!(
            double_statement().to_debug_sql(),
            "DEFINE FUNCTION fn::double($amount: int) {\nRETURN $amount * 2;\n};"
        );
        assert_parses(&double_statement().to_debug_sql());
        assert_eq!(double!(21).to_debug_sql(), "fn::double(21)");
        assert_eq!(
            double!(21).to_query().expect("valid").sql(),
            "fn::double($_p0)"
        );
        assert_eq!(double!(Field::new("age")).to_debug_sql(), "fn::double(age)");
        assert_eq!(
            double_fn(Param::new("age")).to_debug_sql(),
            "fn::double($age)"
        );

        let definition = ship_named_statement().to_debug_sql();
        assert!(
            definition.starts_with(
                "DEFINE FUNCTION fn::ship_named($key: string, $fallback: none | string) {"
            ),
            "{definition}"
        );
        assert_parses(&definition);
        assert_eq!(
            ship_named!("Apollo", None::<umbriel::ValueLike>).to_debug_sql(),
            "fn::ship_named('Apollo')"
        );
    }

    #[tokio::test]
    async fn defined_functions_run() {
        let (db, _guard) = db().await;
        double_statement().run(&db).await.expect("defined");
        let doubled: Option<i64> = return_(double!(21))
            .run(&db)
            .await
            .expect("ran")
            .take(0)
            .expect("int");
        assert_eq!(doubled, Some(42));
    }

    #[test]
    fn object_macros_assign_model_fields() {
        let all = object!(SpaceShip {
            id: SpaceShip::id("apollo"),
            name: "Apollo",
            created: Param::new("now"),
        });
        assert_sql(
            &create::<SpaceShip>(SpaceShip::table()).set(all),
            "CREATE space_ship SET id = space_ship:apollo, name = 'Apollo', created = $now;",
        );
        let some = object_partial!(SpaceShip { name: "Gemini" });
        assert_sql(
            &update::<SpaceShip>(SpaceShip::id("apollo")).set(some),
            "UPDATE space_ship:apollo SET name = 'Gemini';",
        );
    }

    #[test]
    fn let_macro_declares_a_parameter() {
        umbriel::statements::let_!(total = 5);
        assert_eq!(total.to_debug_sql(), "LET $total = 5;");
        assert_eq!(total.get_param().to_debug_sql(), "$total");
    }

    #[expect(dead_code, reason = "the fields exist to be picked, not read")]
    #[derive(Pickable, Debug)]
    struct Person<'a, T: 'a, U: 'a> {
        name: String,
        age: u8,
        favourite: &'a T,
        other: &'a U,
    }

    pick!(PersonSummary, Person<'a,_,_> as PersonPickable, [name, age]);
    pick!(PersonWithGenerics, Person<'a,T,U> as PersonPickable, [name, age]);
    pick! {
        #[derive(Debug, PartialEq)]
        PersonName, Person<'a,_,_> as PersonPickable,
        [
            #[expect(dead_code, reason = "the picked field is only compared, never read")]
            name,
        ]
    }

    #[test]
    fn pick_copies_fields_with_their_types() {
        let summary = PersonSummary {
            name: "Alice".to_owned(),
            age: 30,
        };
        assert_eq!((summary.name.as_str(), summary.age), ("Alice", 30));
        let generic = PersonWithGenerics::<'_, u32, &str> {
            name: "Bob".to_owned(),
            age: 25,
        };
        assert_eq!((generic.name.as_str(), generic.age), ("Bob", 25));
        assert_eq!(
            PersonName {
                name: "Alice".to_owned()
            },
            PersonName {
                name: "Alice".to_owned()
            }
        );
    }
}
