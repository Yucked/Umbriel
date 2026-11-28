Declares a model: a struct stored in SurrealDB, with a typed schema for building queries.

```text
#[umbriel::model(node, table = "user")]     a record in its own table
#[umbriel::model(edge, table = "follows")]  a record relating two nodes
#[umbriel::model(view, table = "top_user")] a read-only table computed by its `as_` query
#[umbriel::model(object)]                   a value embedded in another model
```

The attribute derives the SDK's `SurrealValue` for the struct, so values convert to and from the
database without Serde, and generates:

- for every model, its schema type `<Model>Schema`, returned by
  `<Model as SchemaGetter>::schema()`, whose fields are paths for queries
  (`User::schema().name`) and whose link methods traverse records and graph edges;
- for nodes and edges, the [`Model`] implementation (table, record id, field definitions for
  migrations) and `<Model>Patch`, a partial update with one [`Patch`] per stored field;
- for every model, `<Model>Merge`, a recursive `MERGE` with one [`Merge`] per stored field: an
  embedded object's field takes `Merge::Fields(<Object>Merge)` to merge only some of its fields,
  and a flattened object's field is a [`FlatMerge`];
- for objects, the [`Object`] implementation a model needs to flatten them.

# Record ids

Nodes and edges carry their id as `id: RecordId<Self>`. The key is always chosen by the caller:
`RecordId::rand()`, `RecordId::ulid()`, `RecordId::uuid()` or `User::id(key)`. Decoding checks the
table, so a `RecordId<User>` never holds a `post:…` id. Embedded objects have no id.

# Table families

`table_prefix = "log_"` stores a node or edge in tables chosen at run time as well as its default
table: `Log::table_of("log_2026_10")?` checks the name once and returns a [`TableOf`]. A member is
the default table, or a longer name starting with the prefix; table names are escaped when
rendered, so a member may hold any characters.

- [`TableOf::id`] builds an id in the member, and a `RecordId<Log>` keeps its table through
  decoding, links and graph paths. For an edge model, a member id given as the edge step, as in
  `App::with(…).wrote__(member.id(1)).log(…)`, relates into that member table.
- A `RELATE … CONTENT` must agree with the ids its path was built from: the edge record, or a
  record of the step's edge table, and the `in` and `out` endpoints. A contradiction fails before
  the statement runs. Without the check, a table step would let SurrealDB silently move a record
  of another table into the edge table and replace `in` and `out` with the path's endpoints, and
  an edge record step would fail at run time.
- Statements accept a `TableOf` as their target, and `insert(…).into_table(…)` inserts into it; a
  record whose id names another member fails before the statement runs.
- Table-based helpers (`select`, `select_value`, `find_where`, `count_where`, `count_all`,
  `delete_where`, `insert_many`)
  are on `TableOf`; the `SurrealRead` and `SurrealCrud` versions use the default table. Id-based helpers use the id's
  table.
- Membership is a typing contract, not an authorization boundary. The generated schema defines
  only the default table, and a family's link fields are typed `record`, since a prefix cannot be
  written as a SurrealQL kind.

# Field names

Stored names come from the same attributes the `SurrealValue` derive reads:
`#[surreal(rename_all = "camelCase")]` on the struct and `#[surreal(rename = "…")]` on a field.
Schema fields are named after the stored name when it is a Rust identifier, and after the Rust
field otherwise. Two fields stored under one name fail to compile.

`#[surreal(skip)]` is refused: the `SurrealValue` derive documents it but ignores it (3.3.4), so
the field would still be stored.

# Stored types

A field without `ty = "…"` is stored as the type inferred from its Rust type:

| Rust type | Stored type |
| --- | --- |
| `bool` | `bool` |
| integers | `int` |
| `f32`, `f64` | `float` |
| `types::Decimal` | `decimal` |
| `types::Number` | `number` |
| `String` | `string` |
| `chrono::DateTime<Utc>`, `types::Datetime` | `datetime` |
| `std::time::Duration`, `types::Duration` | `duration` |
| `uuid::Uuid`, `types::Uuid` | `uuid` |
| `types::Bytes` | `bytes` |
| `Vec<T>`, `[T; N]` | `array<T>`, `array<T, N>` (exactly `N` items) |
| `HashSet<T>`, `BTreeSet<T>` | `array<T>`: the SDK writes and reads them as arrays |
| `types::Set` | `set<any>` |
| `HashMap<String, V>`, `BTreeMap<String, V>`, a `#[model(object)]` | `object` |
| `types::Range` | `range` |
| `geo::Point`, `LineString`, `Polygon`, `MultiPoint`, `MultiLineString`, `MultiPolygon` | `geometry<point>`, `<line>`, `<polygon>`, `<multipoint>`, `<multiline>`, `<multipolygon>` |
| `types::Geometry` | `geometry` |
| `RecordId<T>` | `record<t>` (the model's table) |
| `Option<T>` | `none \| T` |
| `Nullable<T>` | `null \| T` |

Give `ty` explicitly for the rest:
- unions and literals: `ty = "int | string"`, `ty = "'draft' | 'sent'"`, `ty = "{ kind: 'a', n: int }"`. A unit enum deriving `SurrealValue` holds a literal union of its names;
- a table: `ty = "table<user>"` on a `types::Table`, naming the tables it may hold. A field without `ty` fails to compile, since SurrealDB 3.3.4 refuses table values in a plain `table` field;
- a regex: `ty = "regex"` on a `types::Value`, since `types::Regex` does not implement `SurrealValue`;
- a geometry collection: `ty = "geometry<collection>"` on a `types::Geometry`, since `geo::GeometryCollection` does not implement `SurrealValue`;
- `Vec<u8>`, which is `array<int>`; bytes are `types::Bytes`.

`NONE` and `NULL` are different values: `None` in an `Option` is written as `NONE`, which removes
the field, and `Nullable::Null` as `NULL`, which is stored. A decimal literal needs the `dec`
suffix in SurrealQL (`1.25dec`); 3.3.4 fixed fractional decimals losing their fraction through
`option<decimal>` and union types. SurrealDB 3.3.4 limits geometry nesting to 256 levels, and
counts a collection's own nesting towards it.

JSON documents can be stored as `serde_json::Value`, which implements `SurrealValue`
(`ty = "object"` or `ty = "any"`). JSON has no set, decimal, datetime, duration, table, record
id, range, regex or `NONE`: converting such a value to JSON gives the nearest JSON value (an
array, a string, `null`), and converting back does not restore its kind.

# Flattened objects

`#[surreal(flatten)]` on a field whose type is a `#[model(object)]` stores the object's fields as
the model's own:

- the field's schema is the object's schema at the model's path (`user.street`, not
  `user.address.street`);
- the object's field definitions are the model's;
- in `<Model>Patch` the field is a [`FlatPatch`]: `Keep` leaves every field of the object
  unchanged, and `Set(object)` assigns each of them, removing (`NONE`) any the value omits. There
  is no `None` or `Null`, since the object has no field of its own to remove or set to `NULL`.

Only objects can be flattened, since their stored names are known when compiling: maps and other
values are rejected, as are objects that store no field and object types that depend on the
model's generic parameters. A flattened field takes no `#[orm(…)]` settings, and `object!` does not
accept a model with one; use `content`, a patch or individual setters instead.

# Record operations

Bring [`SurrealRead`] (reads), [`SurrealCrud`] (writes) and, to create nodes, [`SurrealCrudNode`]
into scope. Each operation borrows an [`Executor`] and returns [`Result`].

| Operation | Call | Runs | Result |
| --- | --- | --- | --- |
| Build a typed id | `User::id(key)` | — | `RecordId<User>` |
| Create a node | `user.create(&db)` | `CREATE … CONTENT` | `User` |
| Read | `User::get(&db, &id)` | `SELECT` the id | `Option<User>` |
| Read a range | `User::get_range(&db, a..b)` | `SELECT` the range | `Vec<User>` |
| Read several ids | `User::get_many(&db, &ids)` | `SELECT` the ids | `Vec<User>`, missing ids left out |
| Insert several | `User::insert_many(&db, users)` | `INSERT` | `Vec<User>` |
| Create or replace | `user.save(&db)` | `UPSERT … CONTENT` | `User` |
| Partial update | `User::patch(&db, &id, patch)` | `UPDATE … SET`, or `SELECT` when every field is `Keep` | `Option<User>` |
| Merge | `User::merge(&db, &id, merge)` | `UPDATE … MERGE`, or `SELECT` when every field is `Keep` | `Option<User>` |
| Delete a record | `user.delete(&db)` | `DELETE` the id | `Option<User>` |
| Delete by id | `User::delete_by_id(&db, &id)` | `DELETE` the id | `Option<User>` |

`create` and `save` consume the model. Both require a record back, and return
[`Error::RecordNotFound`] otherwise. `create` and `insert_many` fail with
[`Error::RecordExists`] when an id already exists.

`select`, `select_value`, `select_fields`, `find_where`, `count_where`, `count_all` and
`delete_where` return statement builders (see [`statements`](crate::statements)). Graphs are
written with the [`relate`](crate::statements::relate) statement.

# Partial updates: NONE and NULL

`<Model>Patch` holds one [`Patch`] per stored field, each as visible as the field it updates, so
a private field's patch is private too:

| Value | Update |
| --- | --- |
| `Patch::Keep` (the default) | Leave the field unchanged |
| `Patch::None` | Set it to `NONE`, removing it |
| `Patch::Null` | Set it to `NULL` |
| `Patch::Set(value)` | Bind and replace the value. A nested object is replaced, not merged |

`<Model>Merge` holds one [`Merge`] per stored field, for a recursive `MERGE`:

| Value | Merged |
| --- | --- |
| `Merge::Keep` (the default) | Left out |
| `Merge::None` | `NONE`, removing the field |
| `Merge::Null` | `NULL` |
| `Merge::Set(value)` | A scalar or array replaces the field; an object combines with the stored one |
| `Merge::Fields(…)` | Only the nested object's non-`Keep` fields (embedded objects only) |

A flattened object's field is a [`FlatMerge`] (`Keep`, `Set` or `Fields`) in `<Model>Merge`, and
a [`FlatPatch`] in `<Model>Patch`. `User::merge` reads with `SELECT` when every field is `Keep`.
`update(…).merge(…)` always writes `MERGE {}` as built, so the table's events fire.

A field typed `Option<Nullable<T>>` stores all three states:

| Rust value | Stored |
| --- | --- |
| `None` | `NONE` |
| `Some(Nullable::Null)` | `NULL` |
| `Some(Nullable::Value(value))` | The value |

None of these bypasses the database's field types, defaults, assertions or permissions.

# Generated items

Everything is generated next to the model, outside any module, so a model can be declared in a
module or inside a function (as in the example below). Besides `<Model>Patch` and `<Model>Schema`,
nodes get `<Model>Aliases`, and hidden items named `__<Model>…` hold the schema's field and edge
types. Those names are taken: a type of your own named `UserSchema` or `UserPatch` next to `User`
does not compile.

# Example

```rust
use umbriel::{LinkOne, Model, Patch, RecordId, Render, SchemaGetter, model};

#[model(node, table = "user")]
#[surreal(rename_all = "camelCase")]
pub struct User {
    pub id: RecordId<Self>,
    pub display_name: String,
    pub age: u8,
    pub nickname: Option<String>,

    #[orm(link_one = "Team")]
    pub team: LinkOne<Team>,
}

#[model(node, table = "team")]
pub struct Team {
    pub id: RecordId<Self>,
    pub name: String,
}

let alice = User {
    id: User::id("alice"),
    display_name: "Alice".to_owned(),
    age: 30,
    nickname: None,
    team: LinkOne::from(Team::id("acme")),
};

// Schema fields are paths named after the stored fields.
assert_eq!(User::schema().displayName.to_debug_sql(), "displayName");

// Only `age` changes; `nickname` is removed (`NONE`); every other field is kept.
let patch = UserPatch {
    age: Patch::Set(31),
    nickname: Patch::None,
    ..Default::default()
};
```

# Settings

The attribute itself takes the model kind, `table = "…"` for nodes and edges, `table_prefix =
"…"` for a table family, and `value = manual` to keep a hand-written `SurrealValue`
implementation instead of deriving one.

Database-only settings stay in `#[orm(…)]`:

| On the struct | Meaning |
| --- | --- |
| `relax_table` | Allows a table name other than the struct name in snake case. |
| `schemafull`, `drop` | Flags of the generated `DEFINE TABLE`; `= false` leaves the flag out. |
| `kind = "any"`, `kind = "normal"` | The table's `TYPE`. An edge's `TYPE RELATION` is `relation`. |
| `relation`, `relation(from = "user", to = "book \| post")` | On an edge: `TYPE RELATION`, so the table holds only relations, from and to these tables when given (`IN user OUT book \| post`). SurrealDB defines `in` and `out` from them, so they get no `DEFINE FIELD`. The endpoints are explicit: an edge is generic over them. Excludes `kind` and `define`. An edge without it is defined as any other table. Adding it to an edge table that already holds records generates a migration that redefines the table. |
| `enforced` | `ENFORCED`: relating fails when an endpoint record does not exist. Needs `relation`. |
| `lightweight` | `LIGHTWEIGHT`: relations are stored only as the connection between their endpoints, with no edge records, and imply `ENFORCED`. Needs `relation(from = …, to = …)`; excludes `enforced`, `schemafull`, `drop` and `as_`. The edge stores only `id`, `in` and `out`, without field definitions, and no `DEFINE FIELD` is generated. It implements [`Deletable`] but not [`Writable`] or [`StoredEdge`], so `create`, `save`, `patch`, `merge`, `update`, `upsert`, `insert_relation` and `RELATE`'s data clauses and `OR UPDATE` do not compile; a `RELATE` without data and `delete` do. SurrealDB also refuses live queries on such a table, which the types do not prevent, and refuses `LIGHTWEIGHT` on a table that already holds edges. |
| `comment = "…"` | The table's `COMMENT`. |
| `as_ = …` | The select statement of a `view`, which requires it; other models refuse it. A view implements `SurrealRead` but not `SurrealCrud`, `Node` or `Writable`, and has no patch, merge or setters, so every typed write to it fails to compile. A `Models` union holding a view is marked `#[models(read_only)]`. |
| `permissions = …` | `full`, `none`, or an expression giving the permissions. |
| `define = …` | An expression giving the whole `DEFINE TABLE`; excludes the settings above. |

| On a field | Meaning |
| --- | --- |
| `ty = "…"` | The stored type, written as in SurrealQL (`option<array<record<user>>>`); inferred from the Rust type when omitted. On `id` it is the record key's type (`int`, `string`, `uuid`, …); without it, `id` is not defined and takes any key. |
| `link_one`, `link_self`, `link_many` | The node a record link points to. |
| `nest_object`, `nest_array` | The embedded object type of the field or of its elements. `nest_object` also applies to an `Option<Object>` field. On a `schemafull` table, which refuses fields without definitions, the object's own fields are defined under the field's path (`DEFINE FIELD rocket.strength …`), with their types, assertions and defaults, recursively; under an `Option<Object>` field each is optional. Elements of a `nest_array` get no such definitions. |
| `merge = "…"` | A hand-written [`MergeFields`] type, so a field whose value is not a `#[model(object)]` merges field by field in `<Model>Merge`. |
| `relate(model = …, connection = "->edge->node")` | A read-only relation reached through an edge; never stored. |
| `value = …` | The field's default: `DEFAULT …` in the generated `DEFINE FIELD`, applied when a record is created without the field. Values written explicitly, falsy ones (`0`, `false`, `''`) included, are kept, and updates never re-apply it. |
| `default_always = …` | `DEFAULT ALWAYS …`: also applied when an update leaves the field `NONE`. Excludes `value`. |
| `value_expr = …` | SurrealQL's `VALUE …`, evaluated and stored on every write. |
| `computed = …` | `COMPUTED …`: evaluated on every read and never stored; SurrealDB discards a written value. The field has no patch, merge or setter, and `object!` does not take it. Excludes `value`, `default_always`, `value_expr`, `assert`, `item_assert` and `readonly`; `flexible` is allowed with an object type. |
| `readonly`, `flexible`, `comment = "…"` | `READONLY`, `FLEXIBLE` (the type must admit an object) and `COMMENT`. |
| `assert`, `permissions`, `item_assert` | Clauses of the generated `DEFINE FIELD`. |
| `define = …` | An expression giving the whole `DEFINE FIELD`, in place of the generated one and of `item_assert`'s; excludes the clauses above. |
| `old_name = "…"` | The field's previous name, for migrations that rename it. |
