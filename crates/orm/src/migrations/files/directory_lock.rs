//! The lock on a migration directory, the paths beside it that commands keep their state in,
//! and moving files so a migration's files arrive or leave together.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::migrations::*;

/// A move that failed, and whether the moves before it were undone.
pub(crate) struct FailedMove {
    /// The file that could not be moved.
    path: PathBuf,
    /// Why.
    source: io::Error,
    /// Whether every earlier move was put back; when not, files are split between both sides.
    pub(crate) undone: bool,
}

impl FailedMove {
    /// The failure as [`MigrationError::Io`], saying whether the files moved before it were put
    /// back.
    pub(crate) fn into_error(self) -> MigrationError {
        let action = if self.undone {
            "moving the migration file"
        } else {
            "moving the migration file, after which the files moved before it could not be put \
             back"
        };
        MigrationError::Io {
            action,
            path: self.path,
            source: self.source,
        }
    }
}

/// Moves each `(from, to)` with `rename`, in order. When one fails, the moves before it are put
/// back in reverse, so either every file moved or, unless the undo failed too, none did.
///
/// # Errors
///
/// The failed move, and whether the undo succeeded.
pub(crate) fn move_all(
    moves: &[(PathBuf, PathBuf)],
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), FailedMove> {
    for (done, (from, to)) in moves.iter().enumerate() {
        let Err(source) = rename(from, to) else {
            continue;
        };
        let undone = moves
            .iter()
            .take(done)
            .rev()
            .all(|(from, to)| rename(to, from).is_ok());
        return Err(FailedMove {
            path: from.clone(),
            source,
            undone,
        });
    }
    Ok(())
}

/// `<dir>.<suffix>` beside `dir`, so moves between them stay on one file system.
pub(crate) fn sibling(dir: &Path, suffix: &str) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    dir.with_file_name(name)
}

/// An exclusive lock on a migration directory, held by every operation that reads its files to
/// act on them, from the read until it is done: applying, rolling back, generating, pruning and
/// resetting, from the library or the command line. Each database has a history lock of its
/// own, so this is the one that keeps apart operations on databases sharing the directory. It
/// is taken on `<dir>.lock` beside the directory and released when dropped, or when its process
/// ends. The file stays: removing it would let a second operation lock a new file while the
/// first still holds the old one. Two locks on one directory conflict within one process too,
/// so an operation made of several steps takes it once and passes it on. Re-exported from
/// `test_support` for the tests.
#[doc(hidden)]
#[derive(Debug)]
pub struct DirectoryLock {
    _file: fs::File,
}

impl DirectoryLock {
    /// Takes the lock on `dir`, without waiting for it.
    ///
    /// # Errors
    ///
    /// [`MigrationError::DirectoryLocked`] while another command holds it, and the failure of
    /// opening or locking the lock file.
    pub fn acquire(dir: &Path) -> MigrationResult<Self> {
        let path = sibling(dir, "lock");
        let file = match fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
        {
            Ok(file) => file,
            Err(source) => {
                return Err(MigrationError::Io {
                    action: "opening the migration directory's lock",
                    path,
                    source,
                });
            }
        };
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(fs::TryLockError::WouldBlock) => Err(MigrationError::DirectoryLocked { path }),
            Err(fs::TryLockError::Error(source)) => Err(MigrationError::Io {
                action: "locking the migration directory",
                path,
                source,
            }),
        }
    }
}
