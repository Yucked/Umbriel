use std::{borrow::Cow, fmt};

use crate::{
    BuildErrorKind, Clause, Field, Function, GENERATED_PARAM_PREFIX, Index, Operatable, Render, Renderer,
    SchemaGetter, ValueLike,
};

/// Why a caller-supplied parameter name was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamNameError {
    /// The name is empty.
    Empty,
    /// The name is not `[A-Za-z_][A-Za-z0-9_]*`.
    InvalidCharacter,
    /// The name starts with the prefix reserved for generated parameters.
    Reserved,
}

impl ParamNameError {
    const fn message(self) -> &'static str {
        match self {
            Self::Empty => "parameter names cannot be empty",
            Self::InvalidCharacter => {
                "parameter names must start with a letter or `_` and contain only ASCII letters, digits and `_`"
            }
            Self::Reserved => "parameter names starting with `_p` are reserved for bound values",
        }
    }
}

impl fmt::Display for ParamNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ParamNameError {}

/// A SurrealQL parameter, `$name`, named by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Param(Cow<'static, str>);

impl Param {
    /// Creates a parameter reference. A name rejected by [`Param::check`] fails when the query is
    /// rendered; parse it (`"name".parse::<Param>()`) to reject it immediately.
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self(name.into())
    }

    /// Validates a caller-supplied parameter name. This is the single rule for every
    /// caller-named parameter, at runtime and in macro-generated constants.
    ///
    /// # Errors
    ///
    /// [`ParamNameError::Empty`] for an empty name, [`ParamNameError::InvalidCharacter`] for one
    /// that is not `[A-Za-z_][A-Za-z0-9_]*`, and [`ParamNameError::Reserved`] for one starting
    /// with the prefix reserved for generated parameters.
    pub const fn check(name: &str) -> Result<(), ParamNameError> {
        let [first, rest @ ..] = name.as_bytes() else {
            return Err(ParamNameError::Empty);
        };
        if !(first.is_ascii_alphabetic() || *first == b'_') {
            return Err(ParamNameError::InvalidCharacter);
        }
        let mut remaining = rest;
        while let [byte, tail @ ..] = remaining {
            if !(byte.is_ascii_alphanumeric() || *byte == b'_') {
                return Err(ParamNameError::InvalidCharacter);
            }
            remaining = tail;
        }
        let mut name = name.as_bytes();
        let mut prefix = GENERATED_PARAM_PREFIX.as_bytes();
        while let [expected, prefix_tail @ ..] = prefix {
            let [byte, name_tail @ ..] = name else {
                return Ok(());
            };
            if *byte != *expected {
                return Ok(());
            }
            prefix = prefix_tail;
            name = name_tail;
        }
        Err(ParamNameError::Reserved)
    }

    /// Fails compilation when evaluated in a constant with an invalid name. Emitted by macros.
    ///
    /// # Panics
    ///
    /// When `name` is invalid, at compile time where a macro evaluates it in a constant.
    #[doc(hidden)]
    #[expect(clippy::panic, reason = "a const assertion")]
    pub const fn assert_valid(name: &str) {
        if let Err(error) = Self::check(name) {
            panic!("{}", error.message());
        }
    }

    /// The name without `$`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0
    }

    /// Traverses from the parameter into a model's schema.
    pub fn with_path<T: SchemaGetter>(&self, clause: impl Into<Clause>) -> T::Schema {
        let mut path = Field::from(self);
        path.push_clause(clause.into());
        T::schema_prefixed(path)
    }

    /// `$param(args)`: calls the closure the parameter holds, e.g. `$double(3)` after
    /// `LET $double = |$n| $n * 2`. The result is untyped; [`Function::typed`] gives it the
    /// closure's result kind.
    pub fn call<A: Into<ValueLike>>(&self, args: impl IntoIterator<Item = A>) -> Function {
        Function::param(self.clone()).args(args)
    }

    /// Accesses an element of the list the parameter holds.
    pub fn index(&self, index: impl Into<Index>) -> Field {
        let mut path = Field::from(self);
        path.push_clause(index.into().into());
        path
    }
}

impl std::str::FromStr for Param {
    type Err = ParamNameError;

    /// Parses a caller-supplied name, rejecting it at once with [`Param::check`]'s rule.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::check(name)?;
        Ok(Self(Cow::Owned(name.to_owned())))
    }
}

impl From<&Param> for Param {
    fn from(param: &Param) -> Self {
        param.clone()
    }
}

/// A parameter named by the caller; an invalid name fails when the query is rendered, as with
/// [`Param::new`].
impl From<&str> for Param {
    fn from(name: &str) -> Self {
        Self::new(name.to_owned())
    }
}

/// A parameter named by the caller; an invalid name fails when the query is rendered, as with
/// [`Param::new`].
impl From<String> for Param {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

impl Render for Param {
    fn render(&self, out: &mut Renderer) {
        if let Err(error) = Self::check(&self.0) {
            out.push_error(
                BuildErrorKind::InvalidName,
                format!("invalid parameter `${}`: {error}", self.0),
            );
        }
        out.push_str("$").push_str(&self.0);
    }
}

impl Operatable for Param {}
