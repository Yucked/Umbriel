use crate::{Render, Renderer};

/// A SurrealQL statement. Its body renders without the trailing `;`, so the same rendering
/// serves top-level statements and subqueries.
pub(crate) trait Statement {
    /// Writes the statement without its trailing `;`.
    fn render_body(&self, out: &mut Renderer);
}

pub(crate) mod access;
pub(crate) mod alter;
pub(crate) mod any;
pub(crate) mod break_;
pub(crate) mod continue_;
pub(crate) mod create;
pub(crate) mod data;
pub(crate) mod define_access;
pub(crate) mod define_analyzer;
pub(crate) mod define_api;
pub(crate) mod define_bucket;
pub(crate) mod define_config;
pub(crate) mod define_database;
pub(crate) mod define_event;
pub(crate) mod define_field;
pub(crate) mod define_function;
pub(crate) mod define_index;
pub(crate) mod define_module;
pub(crate) mod define_namespace;
pub(crate) mod define_param;
pub(crate) mod define_sequence;
pub(crate) mod define_table;
pub(crate) mod define_user;
pub(crate) mod delete;
pub(crate) mod for_loop;
pub(crate) mod for_permission;
pub(crate) mod ifelse;
pub(crate) mod index_hint;
pub(crate) mod info;
pub(crate) mod info_result;
pub(crate) mod insert;
pub(crate) mod kill;
pub(crate) mod let_;
pub(crate) mod live_select;
pub(crate) mod rebuild;
pub(crate) mod relate;
pub(crate) mod remove;
pub(crate) mod return_;
pub(crate) mod returning;
pub(crate) mod select;
pub(crate) mod show;
pub(crate) mod sleep;
pub(crate) mod subquery;
pub(crate) mod throw;
pub(crate) mod transaction;
pub(crate) mod update;
pub(crate) mod upsert;
pub(crate) mod use_;
pub(crate) mod utils_block;
pub(crate) mod utils_chain;

// Defined after the modules so they import these macros by path rather than inheriting them
// through textual scope.

/// Implements `Render` (the body followed by `;`) and `Queryable` for a [`Statement`].
// Separate arms: an optional `[..]` before a `ty` is ambiguous, since a type can start with `[`.
macro_rules! impl_statement {
    ([$($generics:tt)*] $statement:ty) => {
        impl<$($generics)*> $crate::Render for $statement {
            fn render(&self, out: &mut $crate::Renderer) {
                $crate::statements::Statement::render_body(self, out);
                out.push_str(";");
            }
        }

        impl<$($generics)*> $crate::Queryable for $statement {
            fn into_fragment(self) -> $crate::Fragment {
                $crate::Fragment::new(self)
            }
        }
    };
    ($statement:ty) => {
        impl $crate::Render for $statement {
            fn render(&self, out: &mut $crate::Renderer) {
                $crate::statements::Statement::render_body(self, out);
                out.push_str(";");
            }
        }

        impl $crate::Queryable for $statement {
            fn into_fragment(self) -> $crate::Fragment {
                $crate::Fragment::new(self)
            }
        }
    };
}
pub(crate) use impl_statement;

/// Implements `Render` and `Queryable` for a definition. SurrealDB stores a definition's
/// expressions verbatim and evaluates them later without the defining query's parameters, so
/// every value is written inline.
macro_rules! impl_definition {
    ([$($generics:tt)*] $statement:ty) => {
        impl<$($generics)*> $crate::Render for $statement {
            fn render(&self, out: &mut $crate::Renderer) {
                out.push_inlined(&$crate::statements::StatementBody(self));
                out.push_str(";");
            }
        }

        impl<$($generics)*> $crate::Queryable for $statement {
            fn into_fragment(self) -> $crate::Fragment {
                $crate::Fragment::new(self)
            }
        }
    };
    ($statement:ty) => {
        impl $crate::Render for $statement {
            fn render(&self, out: &mut $crate::Renderer) {
                out.push_inlined(&$crate::statements::StatementBody(self));
                out.push_str(";");
            }
        }

        impl $crate::Queryable for $statement {
            fn into_fragment(self) -> $crate::Fragment {
                $crate::Fragment::new(self)
            }
        }
    };
}
pub(crate) use impl_definition;

/// What a `DEFINE` does when the resource already exists.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum DefineKind {
    /// Fails.
    #[default]
    Default,
    /// `OVERWRITE`: replaces the definition.
    Overwrite,
    /// `IF NOT EXISTS`: keeps the existing definition.
    IfNotExists,
}

/// The options every `DEFINE` statement takes: what happens when the resource exists, and its
/// comment.
#[derive(Debug, Clone, Default)]
pub(crate) struct DefineOptions {
    pub(crate) kind: DefineKind,
    pub(crate) comment: Option<String>,
}

impl DefineOptions {
    /// Writes ` OVERWRITE` or ` IF NOT EXISTS`, which follow `DEFINE <KIND>`.
    pub(crate) fn render_kind(&self, out: &mut Renderer) {
        match self.kind {
            DefineKind::Default => {}
            DefineKind::Overwrite => {
                out.push_str(" OVERWRITE");
            }
            DefineKind::IfNotExists => {
                out.push_str(" IF NOT EXISTS");
            }
        }
    }

    /// Writes ` COMMENT '…'`. Definitions render inline, so the comment is a string literal.
    pub(crate) fn render_comment(&self, out: &mut Renderer) {
        if let Some(comment) = &self.comment {
            out.push_str(" COMMENT ")
                .push_value(&surrealdb::types::Value::String(comment.clone()));
        }
    }
}

/// Adds `overwrite` and `if_not_exists` to a `DEFINE` statement holding a `DefineOptions` in its
/// `options` field. Used alone for the kinds SurrealDB stores no comment for.
macro_rules! impl_define_kind {
    ([$($generics:tt)*] $statement:ty) => {
        impl<$($generics)*> $statement {
            /// `OVERWRITE`: replaces the definition if the resource already exists. Replaces an
            /// earlier [`if_not_exists`](Self::if_not_exists).
            pub fn overwrite(mut self) -> Self {
                self.options.kind = $crate::statements::DefineKind::Overwrite;
                self
            }

            /// `IF NOT EXISTS`: keeps the existing definition if the resource already exists.
            /// Replaces an earlier [`overwrite`](Self::overwrite).
            pub fn if_not_exists(mut self) -> Self {
                self.options.kind = $crate::statements::DefineKind::IfNotExists;
                self
            }
        }
    };
    ($statement:ty) => {
        $crate::statements::impl_define_kind!([] $statement);
    };
}
pub(crate) use impl_define_kind;

/// Adds `overwrite`, `if_not_exists` and `comment` to a `DEFINE` statement holding a
/// `DefineOptions` in its `options` field.
macro_rules! impl_define_options {
    ([$($generics:tt)*] $statement:ty) => {
        $crate::statements::impl_define_kind!([$($generics)*] $statement);

        impl<$($generics)*> $statement {
            /// `COMMENT`: a description stored with the definition and shown by `INFO`.
            pub fn comment(mut self, comment: impl Into<String>) -> Self {
                self.options.comment = Some(comment.into());
                self
            }
        }
    };
    ($statement:ty) => {
        $crate::statements::impl_define_options!([] $statement);
    };
}
pub(crate) use impl_define_options;

/// A statement's body as a node of its own.
pub(crate) struct StatementBody<'a, S: ?Sized>(pub(crate) &'a S);

impl<S: Statement + ?Sized> Render for StatementBody<'_, S> {
    fn render(&self, out: &mut Renderer) {
        self.0.render_body(out);
    }
}

pub use access::{AccessGrant, AccessInit, AccessStatement, BearerKey, GrantSubject, access};
pub use alter::{
    AlterAnalyzerStatement, AlterApiStatement, AlterBucketStatement, AlterEventStatement,
    AlterFieldStatement, AlterFunctionStatement, AlterIndexInit, AlterIndexStatement,
    AlterModuleStatement,
    AlterParamStatement, AlterSequenceStatement, AlterTableStatement, AlterUserInit,
    AlterUserStatement, alter_analyzer, alter_api, alter_bucket, alter_event, alter_field,
    alter_function, alter_index, alter_module, alter_param, alter_sequence, alter_table,
    alter_user,
};
pub use any::{
    AnyTarget, CreateAnyStatement, InsertAnyStatement, Models, WritableModels, create_any,
    create_any_only, insert_any,
};
pub use break_::{BreakStatement, break_};
pub use continue_::{ContinueStatement, continue_};
pub use create::{CreateStatement, CreateTarget, CreateTargets, create, create_only};
pub use data::Unsettables;
pub use define_access::{
    AccessExpression, BearerAccess, DefineAccessInit, DefineAccessStatement, Expiry, JwtAccess,
    RecordAccess, bearer_access, define_access, jwt_access, record_access,
};
pub use define_analyzer::{
    AnalyzerFilter, DefineAnalyzerStatement, SegmentLanguage, SnowballLanguage, Tokenizer,
    define_analyzer,
};
pub use define_api::{
    ApiAction, ApiConfig, ApiMethod, BodyStrategy, DefineApiStatement, api_action, api_config,
    define_api,
};
pub use define_bucket::{DefineBucketStatement, define_bucket};
pub use define_config::{
    DefineConfigApiStatement, DefineConfigDefaultStatement, DefineConfigGraphqlStatement,
    define_config_api, define_config_default, define_config_graphql,
};
pub use define_database::{DefineDatabaseStatement, define_database};
pub use define_event::{DefineEventStatement, define_event};
pub use define_field::{DefineFieldStatement, OnDelete, define_field};
pub use define_function::{
    DefineFunctionInit, DefineFunctionStatement, FunctionArgument, define_function,
};
pub use define_index::{
    DefineIndexInit, DefineIndexStatement, DiskAnnOptions, Distance, FullTextAnalyzer, HnswOptions, VectorType,
    define_index, diskann, fulltext_analyzer, hnsw,
};
pub use define_module::{
    DefineModuleStatement, ModuleName, define_module_file, define_module_silo,
};
pub use define_namespace::{DefineNamespaceStatement, define_namespace};
pub use define_param::{DefineParamStatement, define_param};
pub use define_sequence::{DefineSequenceStatement, define_sequence};
pub use define_table::{DefineTableStatement, TableRelation, define_table, table_relation};
pub use define_user::{
    DefineUserInit, DefineUserStatement, Passhash, Password, UserCredential, UserRole, define_user,
};
pub use delete::{DeleteStatement, delete, delete_edges, delete_only};
pub use for_loop::{ForLoopStatement, for_};
pub use for_permission::{ForPermission, Permissions, for_permission};
pub use ifelse::{IfElseStatement, if_};
pub use info::{InfoStatement, InfoStatementInit, info_for};
pub use info_result::{
    DatabaseInfo, IndexBuildStatus, IndexStatus, InfoForm, InfoOutput, NamespaceInfo, RootInfo,
    Statements, Structures, TableInfo,
};
pub use insert::{InsertStatement, Insertables, input_of, insert, insert_relation};
pub use kill::{KillId, KillStatement, kill};
pub use let_::{LetInit, LetStatement, let_};
pub use live_select::{LiveEvent, LiveSelectStatement, LiveStream, live};
pub use rebuild::{RebuildIndexInit, RebuildIndexStatement, rebuild_index};
pub use relate::{RelateOrUpdateStatement, RelateStatement, relate, relate_only};
pub use remove::{
    RemoveAccessInit, RemoveAccessStatement, RemoveAnalyzerStatement, RemoveApiStatement,
    RemoveBucketStatement, RemoveConfigStatement, RemoveDatabaseStatement, RemoveEventStatement,
    RemoveFieldStatement, RemoveFunctionStatement, RemoveIndexStatement, RemoveModuleStatement,
    RemoveNamespaceStatement, RemoveParamStatement, RemoveSequenceStatement, RemoveTableStatement,
    RemoveUserStatement, RemoveUserStatementInit, remove_access, remove_analyzer, remove_api,
    remove_bucket, remove_config_api, remove_config_default, remove_config_graphql,
    remove_database, remove_event, remove_field, remove_function, remove_index, remove_module,
    remove_namespace, remove_param, remove_sequence, remove_table, remove_user,
};
pub use return_::{ReturnStatement, return_};
pub use returning::{
    Cardinality, DiffOp, ExplainStatement, Explained, Many, One, PlanFormat, PlanJson, PlanText,
    ReturnAfter, ReturnBefore, ReturnDefaultNone, ReturnDiff, ReturnFields, ReturnMode, ReturnNone,
    ReturnNull, ReturnValue, Returning, Rows, explain,
};
pub use select::{
    Order, Orderables, SelectCount, SelectStatement, Selectables, Splittables, order, select,
    select_value,
};
pub use show::{
    ChangeSet, ChangesSince, ShowChangesStatement, TableChange, show_changes_for_database,
    show_changes_for_table,
};
pub use sleep::{SleepStatement, sleep};
pub use subquery::Subquery;
pub use throw::{ThrowStatement, throw};
pub use transaction::{QueryTransaction, TransactionCompletion, begin_transaction};
pub use update::{TargettablesForUpdate, UpdateStatement, update, update_only};
pub use upsert::{UpsertStatement, upsert, upsert_only};
pub use use_::{UseResult, UseStatement, use_, use_default};

/// helpers for statements
pub mod utils {
    pub use super::utils_block::{Block, block};
    pub use super::utils_chain::{Chainable, QueryChain, chain};
}

/// Where a definition applies.
pub enum NamespaceOrDatabase {
    /// `NAMESPACE`
    Namespace,
    /// `DATABASE`
    Database,
}

impl Render for NamespaceOrDatabase {
    fn render(&self, out: &mut Renderer) {
        out.push_str(match self {
            NamespaceOrDatabase::Namespace => "NAMESPACE",
            NamespaceOrDatabase::Database => "DATABASE",
        });
    }
}
