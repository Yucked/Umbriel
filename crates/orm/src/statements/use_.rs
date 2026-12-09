use surrealdb::types::SurrealValue;

use crate::{BuildErrorKind, Database, Namespace, Renderer};

use super::{Statement, impl_statement};

/// The selection a `USE` statement ends with, taken from the statement's result in a chain or
/// transaction: SurrealDB returns the namespace and database after the statement, whether it
/// changed one or both.
///
/// The selection lasts for the rest of that request only. SurrealDB keeps it in the request's
/// options (`dbs/executor.rs`) and never writes it back to the session, on any engine; switching
/// a handle's namespace or database is the SDK's `use_ns`/`use_db`.
#[derive(SurrealValue, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UseResult {
    /// The namespace in use, or `None` when none is selected.
    pub namespace: Option<String>,
    /// The database in use, or `None` when none is selected.
    pub database: Option<String>,
}

/// Creates a USE statement.
/// The USE statement specifies a namespace and / or a database to use for the subsequent SurrealQL
/// statements of the same request; it does not switch the handle (see [`UseResult`]).
///
/// Examples
///
/// ```rust
/// use umbriel::{*, statements::use_};
///
/// // Switch to the test Namespace
/// use_().database(Database::from("test"));
///
/// // Switch to the test Namespace
/// use_().namespace(Namespace::from("test"));
///
/// // Switch to the test Namespace and test database
/// let statement = use_()
///     .database(Database::from("test"))
///     .namespace(Namespace::from("test"));
/// assert_eq!(statement.to_debug_sql(), "USE NS test DB test;");
/// ```
#[must_use]
pub fn use_() -> UseStatement {
    UseStatement::default()
}

/// `USE DEFAULT`: selects the namespace and database that `DEFINE CONFIG DEFAULT` names, for the
/// rest of the request, and returns the selection like any `USE` (see [`UseResult`]). SurrealDB
/// 3.3.4 parses it although its documentation does not list it.
///
/// ```rust
/// use umbriel::{*, statements::use_default};
///
/// assert_eq!(use_default().to_debug_sql(), "USE DEFAULT;");
/// // A namespace or database beside it fails to render.
/// assert!(use_default().database("test").to_query().is_err());
/// ```
#[must_use]
pub fn use_default() -> UseStatement {
    UseStatement {
        default: true,
        ..UseStatement::default()
    }
}

/// Use statement builder
#[derive(Debug, Default, Clone)]
pub struct UseStatement {
    namespace: Option<Namespace>,
    database: Option<Database>,
    /// `USE DEFAULT`, which takes neither.
    default: bool,
}

impl UseStatement {
    /// Switch to the Namespace
    pub fn namespace(mut self, namespace: impl Into<Namespace>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// Switch to the Database
    pub fn database(mut self, database: impl Into<Database>) -> Self {
        self.database = Some(database.into());
        self
    }
}

impl Statement for UseStatement {
    fn render_body(&self, out: &mut Renderer) {
        if self.default {
            out.push_str("USE DEFAULT");
            if self.namespace.is_some() || self.database.is_some() {
                out.push_error(
                    BuildErrorKind::ConflictingClauses,
                    "USE DEFAULT takes no namespace or database",
                );
            }
            return;
        }
        // SurrealQL takes the namespace first: `USE NS … DB …`.
        out.push_str("USE");
        if let Some(namespace) = &self.namespace {
            out.push_str(" NS ").push(namespace);
        }
        if let Some(database) = &self.database {
            out.push_str(" DB ").push(database);
        }
        if self.namespace.is_none() && self.database.is_none() {
            out.push_error(
                BuildErrorKind::MissingClause,
                "USE needs a namespace, a database or both",
            );
        }
    }
}

impl_statement!(UseStatement);
