use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use super::directory_lock::{FailedMove, move_all, sibling};
use crate::migrations::*;
use chrono::Utc;

/// A two-way migration's up and down files, which name the same migration.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct MigrationFileTwoWayPair {
    up: FileMetadata,
    down: FileMetadata,
}

impl MigrationFileTwoWayPair {
    /// Pairs an up file with its down file.
    ///
    /// # Errors
    ///
    /// [`MigrationError::InvalidMigrationName`] unless `up` is an up file and `down` the down
    /// file of the same timestamp and name.
    pub fn new(up: FileMetadata, down: FileMetadata) -> MigrationResult<Self> {
        if !up.name.is_up() || down.name != up.name.to_down() {
            return Err(MigrationError::InvalidMigrationName(format!(
                "`{}` and `{}` are not the up and down files of one migration",
                up.name, down.name
            )));
        }
        Ok(Self { up, down })
    }

    /// The up file.
    pub fn up(&self) -> &FileMetadata {
        &self.up
    }

    /// The down file.
    pub fn down(&self) -> &FileMetadata {
        &self.down
    }
}

/// A one-way migration's file. A type of its own, so a one-way file and either half of a
/// two-way pair aren't mixed up.
#[derive(Clone, Debug)]
pub struct MigrationFileOneWay(FileMetadata);

impl MigrationFileOneWay {
    /// Wraps a one-way file.
    ///
    /// # Errors
    ///
    /// [`MigrationError::InvalidMigrationName`] when the file is the up or down half of a two-way
    /// migration.
    pub fn new(file: FileMetadata) -> MigrationResult<Self> {
        if !file.name.is_unidirectional() {
            return Err(MigrationError::InvalidMigrationName(format!(
                "`{}` is half of a two-way migration, not a one-way one",
                file.name
            )));
        }
        Ok(Self(file))
    }

    /// The file's name.
    pub fn name(&self) -> &MigrationFilename {
        &self.0.name
    }

    /// The file's content.
    pub fn content(&self) -> &FileContent {
        &self.0.content
    }
}

/// A migration file's name and content.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileMetadata {
    /// The file's name.
    pub name: MigrationFilename,
    /// The file's content.
    pub content: FileContent,
}

impl FileMetadata {
    /// A file with this name and content.
    pub fn new(name: MigrationFilename, content: FileContent) -> Self {
        Self { name, content }
    }
}

/// A migration of either kind.
#[derive(Debug, Clone)]
pub enum MigrationFile {
    /// A one-way migration.
    OneWay(MigrationFileOneWay),
    /// A two-way migration.
    TwoWay(MigrationFileTwoWayPair),
}

impl MigrationFile {
    /// A new migration timestamped now; `down_queries` is used only for two-way migrations.
    pub fn new(
        migration_basename: &Basename,
        flag: &MigrationFlag,
        up_queries: &FileContent,
        down_queries: &FileContent,
    ) -> MigrationResult<Self> {
        let timestamp = Utc::now();
        let migration_file = match flag {
            MigrationFlag::TwoWay => {
                let file = MigrationFileTwoWayPair {
                    up: FileMetadata {
                        name: MigrationFilename::create_up(timestamp, migration_basename)?,
                        content: up_queries.clone(),
                    },
                    down: FileMetadata {
                        name: MigrationFilename::create_down(timestamp, migration_basename)?,
                        content: down_queries.clone(),
                    },
                };
                MigrationFile::TwoWay(file)
            }
            MigrationFlag::OneWay => {
                let file = MigrationFileOneWay::new(FileMetadata {
                    name: MigrationFilename::create_oneway(timestamp, migration_basename)?,
                    content: up_queries.clone(),
                })?;
                MigrationFile::OneWay(file)
            }
        };

        Ok(migration_file)
    }

    /// Writes the migration's files to the migration directory, creating it if needed: both of
    /// a two-way migration or neither. Each file is written in full into `<dir>.writing` beside
    /// the directory, then moved in, so the directory never holds a partly written file or one
    /// half of a pair. No existing file is overwritten.
    ///
    /// # Errors
    ///
    /// [`MigrationError::Io`] when a file of the same name exists, or a file cannot be written
    /// or moved. A failed move puts the file moved before it back; only when that fails too is
    /// one half left in the directory, which the error then says.
    pub fn create_file(&self, file_manager: &MigrationConfig) -> MigrationResult<()> {
        self.create_file_with(file_manager, |from, to| fs::rename(from, to))
    }

    /// [`create_file`](Self::create_file), moving the written files with `rename`. A test seam,
    /// so a test can fail a move.
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn create_file_moving(
        &self,
        file_manager: &MigrationConfig,
        rename: impl FnMut(&Path, &Path) -> io::Result<()>,
    ) -> MigrationResult<()> {
        self.create_file_with(file_manager, rename)
    }

    fn create_file_with(
        &self,
        file_manager: &MigrationConfig,
        rename: impl FnMut(&Path, &Path) -> io::Result<()>,
    ) -> MigrationResult<()> {
        let dir = file_manager.resolve_migration_directory(true)?;
        let staging = sibling(&dir, "writing");
        fs::create_dir_all(&staging).map_err(|source| MigrationError::Io {
            action: "creating the directory new migration files are written in",
            path: staging.clone(),
            source,
        })?;
        let files = match self {
            Self::OneWay(m) => vec![(m.name(), m.content())],
            Self::TwoWay(m) => vec![(&m.down.name, &m.down.content), (&m.up.name, &m.up.content)],
        };
        let staged = files
            .iter()
            .map(|(name, _)| staging.join(name.to_string()))
            .collect::<Vec<_>>();
        let written = files
            .iter()
            .zip(&staged)
            .map(|((name, content), staged)| {
                let target = dir.join(name.to_string());
                if fs::exists(&target).map_err(|source| MigrationError::Io {
                    action: "checking the migration file",
                    path: target.clone(),
                    source,
                })? {
                    return Err(MigrationError::Io {
                        action: "creating the migration file",
                        path: target,
                        source: io::Error::from(io::ErrorKind::AlreadyExists),
                    });
                }
                write_new(staged, content)?;
                Ok((staged.clone(), target))
            })
            .collect::<MigrationResult<Vec<_>>>();
        let moved =
            written.and_then(|moves| move_all(&moves, rename).map_err(FailedMove::into_error));
        // What is left in the staging is this write's own and never reached the directory.
        let cleaned = staged
            .iter()
            .try_for_each(|path| match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(MigrationError::Io {
                    action: "removing the written migration file",
                    path: path.clone(),
                    source: error,
                }),
                _ => Ok(()),
            });
        // Another write's leftovers keep the directory; they are not this write's to remove.
        let removed = match fs::remove_dir(&staging) {
            Err(error)
                if !matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                ) =>
            {
                Err(MigrationError::Io {
                    action: "removing the directory new migration files are written in",
                    path: staging,
                    source: error,
                })
            }
            _ => Ok(()),
        };
        // Every clean-up runs before any failure is returned, the write's own first.
        moved?;
        cleaned?;
        removed
    }
}

/// Creates `path` with `content`, refusing an existing file.
fn write_new(path: &Path, content: &FileContent) -> MigrationResult<()> {
    let io_error = |action, source| MigrationError::Io {
        action,
        path: path.to_owned(),
        source,
    };
    let mut file = fs::File::create_new(path)
        .map_err(|source| io_error("writing the migration file", source))?;
    file.write_all(content.as_bytes())
        .map_err(|source| io_error("writing the migration file", source))
}

impl MigrationFile {
    /// The name of the file applied going forward: the up or only file.
    pub fn name_forward(&self) -> &MigrationFilename {
        match self {
            Self::OneWay(m) => m.name(),
            Self::TwoWay(m) => &m.up.name,
        }
    }

    /// The up or only file's content.
    pub fn up_content(&self) -> &FileContent {
        match self {
            Self::OneWay(m) => m.content(),
            Self::TwoWay(m) => &m.up.content,
        }
    }

    /// The down file's content; `None` for one-way migrations.
    pub fn down_content(&self) -> Option<&FileContent> {
        match self {
            Self::OneWay(_) => None,
            Self::TwoWay(m) => Some(&m.down.content),
        }
    }
}

impl From<MigrationFileOneWay> for MigrationFile {
    fn from(m: MigrationFileOneWay) -> Self {
        Self::OneWay(m)
    }
}

impl From<MigrationFileTwoWayPair> for MigrationFile {
    fn from(m: MigrationFileTwoWayPair) -> Self {
        Self::TwoWay(m)
    }
}
