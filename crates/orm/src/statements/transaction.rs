use crate::{Fragment, Queryable, Render, Renderer};

/// Creates a Transaction statement starting with BEGIN TRANSACTION and ends with COMMIT
/// TRANSACTION or CANCEL TRANSACTION.
///
/// Each statement within SurrealDB is run within its own transaction. If a set of changes need to
/// be made together, then groups of statements can be run together as a single transaction,
/// either succeeding as a whole, or failing without leaving any residual data modifications.
///
/// Example
///
/// ```rust
/// use umbriel::{*, statements::{begin_transaction, order, select}, types::RecordId};
/// # let name = Field::new("name");
/// # let age = Field::new("age");
/// # let country = Field::new("country");
/// # let city = Field::new("city");
/// # let fake_id = RecordId::new("user", "alice");
/// # let fake_id2 = RecordId::new("user", "bob");
///
/// let statement1 = select(All)
///     .from(fake_id)
///     .where_(cond(city.is("Prince Edward Island"))
///             .and(city.is("NewFoundland"))
///             .or(city.is("Toronto")),
///     )
///     .order_by(order(&age).numeric())
///     .limit(153)
///     .start(10);
///
/// let statement2 = select(All)
///     .from(fake_id2)
///     .where_(country.is("INDONESIA"))
///     .order_by(order(&age).numeric())
///     .limit(20)
///     .start(5);
///
/// let transaction = begin_transaction()
///     .query(statement1)
///     .query(statement2)
///     .commit_transaction();
/// ```
#[must_use]
pub fn begin_transaction() -> QueryTransaction {
    QueryTransaction { queries: vec![] }
}

/// A transaction collecting its statements.
#[derive(Debug, Clone)]
pub struct QueryTransaction {
    queries: Vec<Fragment>,
}

impl QueryTransaction {
    /// Adds a statement to the transaction. A transaction inside it, directly or through a chain
    /// or block, fails when the query is rendered, since SurrealDB refuses a nested `BEGIN`.
    /// `USE`, `LIVE SELECT` and `KILL` run inside a transaction like any other statement.
    pub fn query(mut self, query: impl Queryable) -> Self {
        self.queries.push(query.into_fragment());
        self
    }

    /// Ends the transaction with `COMMIT TRANSACTION`.
    #[must_use]
    pub fn commit_transaction(self) -> TransactionCompletion {
        TransactionCompletion {
            queries: self.queries,
            completion: Completion::Commit,
        }
    }

    /// Ends the transaction with `CANCEL TRANSACTION`.
    #[must_use]
    pub fn cancel_transaction(self) -> TransactionCompletion {
        TransactionCompletion {
            queries: self.queries,
            completion: Completion::Cancel,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Completion {
    Commit,
    Cancel,
}

/// Completed Transaction statements. Either COMMIT or CANCEL Transaction.
#[derive(Debug, Clone)]
pub struct TransactionCompletion {
    queries: Vec<Fragment>,
    completion: Completion,
}

impl Render for TransactionCompletion {
    fn render(&self, out: &mut Renderer) {
        out.push_transaction(|out| {
            out.push_str("BEGIN TRANSACTION;\n");
            for query in &self.queries {
                out.push_str("\n").push(query).push_str("\n");
            }
            out.push_str(match self.completion {
                Completion::Commit => "\nCOMMIT TRANSACTION;\n\t",
                Completion::Cancel => "\nCANCEL TRANSACTION;\n\t",
            });
        });
    }
}

impl Queryable for TransactionCompletion {
    fn into_fragment(self) -> Fragment {
        Fragment::new(self)
    }
}
