use std::fmt::{Display, Formatter};

use crate::{BuildError, Fragment, Queryable, Render, Renderer, render::render_inline};

/// SurrealQL written by the caller, rendered verbatim.
///
/// Raw text may name any parameter, including the `$_p…` names generated for bound values, so a
/// query that contains it may bind no values: rendering such a query fails. Raw text runs as a
/// query of its own or inside definitions, which write their values inline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    text: String,
    /// Errors of the node a definition was rendered from; they surface when the text is run.
    errors: Vec<BuildError>,
    /// Whether the text holds caller-written SurrealQL. Only such text may name the generated
    /// parameters of bound values; a definition Umbriel rendered inline names none.
    caller_written: bool,
}

impl Raw {
    /// Creates a new `Raw` query.
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            text: query.into(),
            errors: vec![],
            caller_written: true,
        }
    }

    /// A definition rendered with its values inline, keeping any errors found while building it so
    /// they fail the query the text later runs in. It counts as raw text only when the definition
    /// itself contains some, so it can share a query with bound values otherwise.
    #[doc(hidden)]
    pub fn inline(definition: &(impl Render + ?Sized)) -> Self {
        let (text, errors, caller_written) = render_inline(definition);
        Self {
            text,
            errors,
            caller_written,
        }
    }

    /// Returns true if the query is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The query text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl Render for Raw {
    fn render(&self, out: &mut Renderer) {
        for error in &self.errors {
            out.push_build_error(error.clone());
        }
        if self.caller_written {
            out.push_raw(&self.text);
        } else {
            out.push_str(&self.text);
        }
    }
}

impl Queryable for Raw {
    fn into_fragment(self) -> Fragment {
        Fragment::new(self)
    }
}

impl Display for Raw {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}
