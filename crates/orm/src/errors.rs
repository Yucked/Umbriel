use surrealdb::types::{ConnectionError, QueryError};
use thiserror::Error;

/// Errors returned by Umbriel.
#[doc = include_str!("docs/errors.md")]
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// The query could not be built from its inputs: every problem found while rendering it, in
    /// the order found. Nothing was sent.
    #[error("invalid query: {}", joined(.0))]
    QueryBuilder(Vec<BuildError>),

    /// More records were returned than the operation allows.
    #[error("expected at most {expected} record(s), but more were returned")]
    TooManyItemsReturned {
        /// The maximum number of records the operation accepts.
        expected: usize,
    },

    /// The database rejected or failed to run the query.
    #[error("query failed: {0}")]
    Query(#[source] surrealdb::Error),

    /// A statement of the query failed.
    #[error("statement {index} failed: {source}{}", related_note(.related))]
    Statement {
        /// The position of the statement in the query, from 0.
        index: usize,
        /// The statement's error. Boxed so `Error`, and every `Result` carrying it, stays small.
        #[source]
        source: Box<surrealdb::Error>,
        /// Every other statement error of the response, in statement order. Kept because the
        /// detailed cause can sit on another statement, such as the closing `COMMIT` of a
        /// transaction whose commit failed.
        related: Vec<(usize, surrealdb::Error)>,
    },

    /// A write was refused because a record with the same id already exists, for example a
    /// second `CREATE` of one id.
    #[error("record `{id}` already exists{}", statement_note(.statement.as_ref()))]
    RecordExists {
        /// The existing record's id, in SurrealQL syntax.
        id: String,
        /// The database's error.
        #[source]
        source: Box<surrealdb::Error>,
        /// Where the failure occurred, when it came from a statement of a query rather than an
        /// SDK method.
        statement: Option<StatementContext>,
    },

    /// A statement used a table that is not defined, on a database that does not define tables
    /// implicitly (such as one defined `STRICT`). Since SurrealDB 3.0.0 this is an error rather
    /// than an empty result.
    #[error("table `{table}` does not exist{}", statement_note(.statement.as_ref()))]
    TableNotFound {
        /// The table's name.
        table: String,
        /// The database's error.
        #[source]
        source: Box<surrealdb::Error>,
        /// Where the failure occurred, when it came from a statement of a query rather than an
        /// SDK method.
        statement: Option<StatementContext>,
    },

    /// A transaction conflicted with another and was not committed (SurrealDB's
    /// `TransactionConflict`). [`Error::retry`] is [`Retry::Safe`].
    #[error("transaction conflict{}", statement_note(.statement.as_ref()))]
    Conflict {
        /// The database's error.
        #[source]
        source: Box<surrealdb::Error>,
        /// Where the failure occurred, when it came from a statement of a query rather than an
        /// SDK method.
        statement: Option<StatementContext>,
    },

    /// The database refused the operation for the session: a permission, an authentication
    /// failure, or a capability the server or engine does not grant, such as scripting. The
    /// source's `not_allowed_details()` says which.
    #[error("not allowed{}", statement_note(.statement.as_ref()))]
    NotAllowed {
        /// The database's error.
        #[source]
        source: Box<surrealdb::Error>,
        /// Where the failure occurred, when it came from a statement of a query rather than an
        /// SDK method.
        statement: Option<StatementContext>,
    },

    /// The client's connection was unusable: never connected, already connected, or failed in
    /// transport. The source's `connection_details()` says which; [`Error::retry`] depends on it.
    #[error("connection error{}", statement_note(.statement.as_ref()))]
    Connection {
        /// The database's error.
        #[source]
        source: Box<surrealdb::Error>,
        /// Where the failure occurred, when it came from a statement of a query rather than an
        /// SDK method.
        statement: Option<StatementContext>,
    },

    /// A table name chosen at run time is not one of the model's tables: neither its default
    /// table nor a longer name starting with its `table_prefix`.
    #[error("table `{table}` is not a table of `{model}`")]
    TableNotInFamily {
        /// The rejected name.
        table: String,
        /// The model's default table.
        model: &'static str,
    },

    /// A value returned by the database did not convert into the requested type.
    #[error("unexpected value from the database: {0}")]
    Conversion(#[source] surrealdb::Error),

    /// Fields requested for fetching are not record links.
    #[error(
        "these fields are not record links and cannot be fetched: {0}; only `link_self`, `link_one` and `link_many` fields can be"
    )]
    FieldsUnfetchableNotARecordLink(String),

    /// No record was returned where one was required.
    #[error("no record returned from {0}")]
    RecordNotFound(String),

    /// A statement was asked for by a position the response does not have.
    #[error("statement {index} was asked for, but the response holds {statements}")]
    NoSuchStatement {
        /// The position asked for, from 0.
        index: usize,
        /// The number of statements in the response.
        statements: usize,
    },

    /// [`LiveStream::resubscribe`](crate::statements::LiveStream::resubscribe) switched to a new
    /// subscription, but ending the old one failed: the old live query may still be registered on
    /// the server, with no stream left to deliver to. A best-effort `KILL` of it is sent once
    /// more, unreported, as `resubscribe` returns. The stream already delivers from the new
    /// subscription.
    #[error("the replaced live query `{query_id}` may still be registered: {source}")]
    StaleSubscription {
        /// The old live query's id.
        query_id: surrealdb::types::Uuid,
        /// Why ending it failed.
        #[source]
        source: Box<Error>,
    },

    /// A migration failed.
    #[cfg(feature = "migrations")]
    #[error(transparent)]
    Migration(Box<crate::migrations::MigrationError>),
}

/// One problem that keeps a query from being built: what kind it is, and a message naming the
/// offending part.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
#[error("{message}")]
pub struct BuildError {
    kind: BuildErrorKind,
    message: String,
}

impl BuildError {
    /// A problem of `kind`, described by `message`.
    pub fn new(kind: BuildErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// What kind of problem it is.
    #[must_use]
    pub fn kind(&self) -> BuildErrorKind {
        self.kind
    }

    /// The message, naming the offending part.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// The kinds of [`BuildError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BuildErrorKind {
    /// A name is not one SurrealQL can hold in that place: an empty identifier, a function,
    /// parameter, module or package name that is not a path of identifiers, or a reserved
    /// parameter name.
    InvalidName,
    /// A part the statement needs is missing, such as a `CREATE` without a target or a `USE`
    /// without a namespace or database.
    MissingClause,
    /// Parts that cannot be combined, such as `SPLIT` with `GROUP`, setting and dropping one
    /// clause in an `ALTER`, or a transaction inside another.
    ConflictingClauses,
    /// A value that cannot be written: a float that is not finite, an empty range, an empty
    /// condition on a write, or a value of the wrong shape.
    InvalidValue,
    /// A record or table outside the table, model or family the statement targets.
    TableMismatch,
    /// Caller-written SurrealQL shares a query with bound values, whose generated parameters it
    /// could refer to.
    RawWithBoundValues,
}

/// The messages of `errors`, separated by `; `.
pub(crate) fn joined(errors: &[BuildError]) -> String {
    let mut text = String::new();
    for (index, error) in errors.iter().enumerate() {
        if index > 0 {
            text.push_str("; ");
        }
        text.push_str(&error.message);
    }
    text
}

/// The position of a failed statement within its query, and the other statement errors of the
/// same response.
#[derive(Debug)]
pub struct StatementContext {
    /// The position of the statement in the query, from 0.
    pub index: usize,
    /// Every other statement error of the response, in statement order.
    pub related: Vec<(usize, surrealdb::Error)>,
}

/// What a failure says about running the operation again. Umbriel never retries anything
/// itself; the advice is for the caller's own retry policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Retry {
    /// The failed transaction can be restarted from its beginning: it conflicted with another
    /// and committed nothing. This covers that transaction only: writes that committed before
    /// it, such as earlier statements of the same batch outside it, stay applied, so replaying a
    /// larger batch is not safe.
    Safe,
    /// There isn't enough information to tell whether the write applied: the transport failed,
    /// the server reported a timeout, a commit's outcome is unknown, or the SDK gave the failure
    /// no structured kind at all. Check the database before writing again.
    Uncertain,
    /// No retry is recommended. This is not a guarantee that nothing applied.
    Never,
}

impl Error {
    /// What this failure says about running the operation again; see [`Retry`].
    ///
    /// Read only from the error's variant and the SDK error's structured details, never its
    /// message. A failure is [`Retry::Never`] only when it is known not to depend on an unknown
    /// write; anything the SDK leaves unclassified is [`Retry::Uncertain`]:
    /// - [`Error::Conflict`] is [`Retry::Safe`];
    /// - failures before anything is sent ([`Error::QueryBuilder`], a model's table or field
    ///   checks, a client that was never connected or is already connected) are
    ///   [`Retry::Never`];
    /// - server refusals are [`Retry::Never`]: [`Error::RecordExists`],
    ///   [`Error::TableNotFound`], [`Error::NotAllowed`], and SDK errors whose kind is
    ///   validation, thrown, not-allowed, not-found, already-exists, configuration, or a
    ///   statement that was not executed (`QueryError::NotExecuted`);
    /// - failures after a successful run ([`Error::Conversion`],
    ///   [`Error::TooManyItemsReturned`], [`Error::RecordNotFound`],
    ///   [`Error::StaleSubscription`]) are [`Retry::Never`]: the operation finished, so running
    ///   it again repeats it;
    /// - every other SDK error is [`Retry::Uncertain`]: a failed transport, a timeout, a
    ///   cancellation, an unknown commit outcome (SurrealDB 3.3.4 reports it as a query error
    ///   without a kind), and errors without structured details, such as an embedded
    ///   transaction handle's failed `commit`;
    /// - a migration failure takes the advice of the database error it wraps, and is
    ///   [`Retry::Never`] otherwise (files, names, prompts and checksums).
    #[must_use]
    pub fn retry(&self) -> Retry {
        match self {
            Self::Conflict { .. } => Retry::Safe,
            Self::Connection { source, .. } => sdk_advice(source),
            Self::Query(source) => sdk_advice(source),
            Self::Statement { source, .. } => sdk_advice(source),
            Self::QueryBuilder(_)
            | Self::TooManyItemsReturned { .. }
            | Self::RecordExists { .. }
            | Self::TableNotFound { .. }
            | Self::NotAllowed { .. }
            | Self::TableNotInFamily { .. }
            | Self::Conversion(_)
            | Self::FieldsUnfetchableNotARecordLink(_)
            | Self::RecordNotFound(_)
            | Self::NoSuchStatement { .. }
            | Self::StaleSubscription { .. } => Retry::Never,
            #[cfg(feature = "migrations")]
            Self::Migration(error) => match error.as_ref() {
                crate::migrations::MigrationError::ProblemWithQuery(error) => error.retry(),
                crate::migrations::MigrationError::DbError(source) => sdk_advice(source),
                // Every other migration error is a local failure: files, names, checksums,
                // prompts or the migration state, none of which depends on an unknown write.
                _ => Retry::Never,
            },
        }
    }
}

/// The advice an SDK error's structured kind supports. Only kinds that say the operation was
/// refused, not run, or never sent are `Never`; everything else, a missing kind included, is
/// `Uncertain`.
fn sdk_advice(source: &surrealdb::Error) -> Retry {
    if matches!(
        source.query_details(),
        Some(QueryError::TransactionConflict)
    ) {
        return Retry::Safe;
    }
    if matches!(
        source.connection_details(),
        Some(ConnectionError::Uninitialised | ConnectionError::AlreadyConnected)
    ) || matches!(source.query_details(), Some(QueryError::NotExecuted))
        || source.is_validation()
        || source.is_thrown()
        || source.is_not_allowed()
        || source.is_not_found()
        || source.is_already_exists()
        || source.is_configuration()
    {
        return Retry::Never;
    }
    Retry::Uncertain
}

/// Classifies an SDK error the way Umbriel's own execution does, so the errors of SDK calls such
/// as `begin`, `commit` and `cancel` convert with `?` into the same variants.
impl From<surrealdb::Error> for Error {
    fn from(error: surrealdb::Error) -> Self {
        crate::execution::classify(error, None)
    }
}

#[cfg(feature = "migrations")]
impl From<crate::migrations::MigrationError> for Error {
    fn from(error: crate::migrations::MigrationError) -> Self {
        Self::Migration(Box::new(error))
    }
}

fn related_note(related: &[(usize, surrealdb::Error)]) -> String {
    match related.len() {
        0 => String::new(),
        1 => " (1 related statement error)".to_owned(),
        count => format!(" ({count} related statement errors)"),
    }
}

fn statement_note(statement: Option<&StatementContext>) -> String {
    statement.map_or_else(String::new, |statement| {
        format!(
            " (statement {}{})",
            statement.index,
            related_note(&statement.related)
        )
    })
}

/// The result type returned by Umbriel.
pub type Result<T, E = Error> = std::result::Result<T, E>;
