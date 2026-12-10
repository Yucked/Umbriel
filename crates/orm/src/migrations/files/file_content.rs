use std::{fmt::Display, fs, path::PathBuf};

use crate::migrations::{MigrationError, MigrationResult};

/// A migration file's SurrealQL. The default is no content.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileContent(String);

impl Display for FileContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl FileContent {
    /// Reads the file at `file_path`.
    ///
    /// # Errors
    ///
    /// [`MigrationError::Io`] with the path and the cause when it can't be read.
    pub fn from_file(file_path: impl Into<PathBuf>) -> MigrationResult<Self> {
        let file_path = file_path.into();
        let content = fs::read_to_string(&file_path).map_err(|source| MigrationError::Io {
            action: "reading the migration file",
            path: file_path,
            source,
        })?;
        Ok(Self(content))
    }

    /// The content as bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// The content as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether there is no content.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for FileContent {
    fn from(content: String) -> Self {
        Self(content)
    }
}
