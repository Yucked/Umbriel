//! Replacing the migration history with a reset's first migration, and keeping the replaced
//! files recoverable until that is confirmed.
//!
//! A reset writes its migration into a staging directory beside the migration directory, records
//! the history it read and its migration in a backup directory beside it, and swaps the
//! migration files: the old ones into the backup, the new one in. The backup is removed only
//! once the history holds the reset's migration alone, applied by `reset --run` or
//! `up --replace-history`.
//!
//! Staging runs under the history's lock, which marks the database with the lock holder's
//! unique name. The record keeps that name as its token, so the reset applies to that database
//! only, and a prune that read the history before the staging cannot take the lock after it.

use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

use surrealdb::{Connection, Surreal};

use super::{db_runner::run_transaction, migration_model::HistoryReading};
use crate::migrations::{
    files::directory_lock::{move_all, sibling},
    *,
};

/// The file in the backup directory recording the reset.
const RECORD_FILE: &str = "reset.record";

/// The directory a reset keeps the replaced migration files of `dir` in, beside it.
pub(crate) fn reset_backup_dir(dir: &Path) -> PathBuf {
    sibling(dir, "reset-backup")
}

/// The directory a reset writes its new migration files of `dir` into, beside it.
pub(crate) fn reset_staging_dir(dir: &Path) -> PathBuf {
    sibling(dir, "reset-staging")
}

fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> MigrationError {
    let path = path.to_owned();
    move |source| MigrationError::Io {
        action,
        path,
        source,
    }
}

/// The applied migrations of `reading` as (recorded name, up checksum), in file order.
fn applied_with_checksums(reading: &HistoryReading) -> Vec<(String, String)> {
    reading
        .applied
        .values()
        .map(|migration| (migration.name.clone(), migration.checksum_up.to_string()))
        .collect()
}

/// What a reset read and wrote: the token marking the database it is for, the history it
/// replaces at its revision with each migration's checksum, and its migration, by name and
/// checksums. Two databases with the same names and history are told apart by the token. Kept
/// in the backup directory as `key value` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResetRecord {
    /// The lock holder that staged the reset, whose name the database records.
    token: String,
    /// The revision after staging: the one taking the lock wrote.
    revision: i64,
    /// The replaced history's recorded names and up checksums, in file order.
    old: Vec<(String, String)>,
    /// The reset migration's up (or only) file name.
    replacement: MigrationFilename,
    checksum_up: String,
    checksum_down: Option<String>,
}

impl ResetRecord {
    /// The record of a reset staged by the lock holder `token`, taken on `reading`, that
    /// replaces `reading` with `migration`.
    fn new(token: String, reading: &HistoryReading, migration: &MigrationFile) -> Self {
        Self {
            token,
            revision: reading.revision + 1,
            old: applied_with_checksums(reading),
            replacement: migration.name_forward().clone(),
            checksum_up: Checksum::generate_from_content(migration.up_content()).to_string(),
            checksum_down: migration
                .down_content()
                .map(|down| Checksum::generate_from_content(down).to_string()),
        }
    }

    /// Writes the record into `backup`.
    pub(crate) fn write(&self, backup: &Path) -> MigrationResult<()> {
        let mut text = format!(
            "token {}\nrevision {}\nreplacement {}\nchecksum_up {}\n",
            self.token, self.revision, self.replacement, self.checksum_up
        );
        // invariant: writing to a `String` cannot fail.
        if let Some(checksum_down) = &self.checksum_down {
            let _ = writeln!(text, "checksum_down {checksum_down}");
        }
        for (name, checksum) in &self.old {
            let _ = writeln!(text, "old {checksum} {name}");
        }
        let path = backup.join(RECORD_FILE);
        fs::write(&path, text).map_err(io_error("writing the reset record", &path))
    }

    /// The record in `backup`, or `None` when there is none.
    fn read(backup: &Path) -> MigrationResult<Option<Self>> {
        let path = backup.join(RECORD_FILE);
        let text = match fs::read_to_string(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result.map_err(io_error("reading the reset record", &path))?,
        };
        let invalid = || MigrationError::ResetIncomplete {
            backup: backup.to_owned(),
            staging: None,
            source: Some(Box::new(MigrationError::Io {
                action: "parsing the reset record",
                path: path.clone(),
                source: io::Error::from(io::ErrorKind::InvalidData),
            })),
        };
        let (mut token, mut revision, mut replacement) = (None, None, None);
        let (mut checksum_up, mut checksum_down, mut old) = (None, None, Vec::new());
        for line in text.lines() {
            let (key, value) = line.split_once(' ').ok_or_else(invalid)?;
            match key {
                "token" => token = Some(value.to_owned()),
                "revision" => revision = Some(value.parse().map_err(|_| invalid())?),
                "replacement" => replacement = Some(MigrationFilename::try_from(value.to_owned())?),
                "checksum_up" => checksum_up = Some(value.to_owned()),
                "checksum_down" => checksum_down = Some(value.to_owned()),
                // The checksum first: a checksum holds no space, a name may.
                "old" => {
                    let (checksum, name) = value.split_once(' ').ok_or_else(invalid)?;
                    old.push((name.to_owned(), checksum.to_owned()));
                }
                _ => return Err(invalid()),
            }
        }
        let (Some(token), Some(revision), Some(replacement), Some(checksum_up)) =
            (token, revision, replacement, checksum_up)
        else {
            return Err(invalid());
        };
        Ok(Some(Self {
            token,
            revision,
            old,
            replacement,
            checksum_up,
            checksum_down,
        }))
    }

    /// Whether `reading` is the history the reset staged against: the database marked with its
    /// token, at the revision staging left, with the same migrations and checksums.
    fn matches_old(&self, reading: &HistoryReading) -> bool {
        self.is_marked_in(reading)
            && reading.revision == self.revision
            && applied_with_checksums(reading) == self.old
    }

    /// Whether `reading` holds the reset's migration alone, committed by the one transaction
    /// after staging, in the database marked with its token and with both its checksums.
    fn matches_replacement(&self, reading: &HistoryReading) -> bool {
        self.is_marked_in(reading)
            && reading.revision == self.revision + 1
            && reading.applied.len() == 1
            && reading
                .applied
                .get(&self.replacement.to_up())
                .is_some_and(|applied| {
                    applied.checksum_up.to_string() == self.checksum_up
                        && applied.checksum_down.as_ref().map(ToString::to_string)
                            == self.checksum_down
                })
    }

    /// Whether `reading`'s database is marked with this reset's token.
    fn is_marked_in(&self, reading: &HistoryReading) -> bool {
        reading.reset.as_deref() == Some(self.token.as_str())
    }

    /// Whether `migration` is the reset's migration, unchanged.
    fn matches_file(&self, migration: &MigrationFile) -> bool {
        *migration.name_forward() == self.replacement
            && Checksum::generate_from_content(migration.up_content()).to_string()
                == self.checksum_up
            && migration
                .down_content()
                .map(|down| Checksum::generate_from_content(down).to_string())
                == self.checksum_down
    }

    /// The reset migration's file names.
    fn files(&self) -> Vec<MigrationFilename> {
        let mut files = vec![self.replacement.clone()];
        if self.checksum_down.is_some() {
            files.push(self.replacement.to_down());
        }
        files
    }
}

/// Moves the migration files of `dir` into `backup` and those of `staging` into `dir`, with
/// `rename`. Other files stay where they are. A failed move undoes the moves before it, in
/// reverse. A test seam, re-exported from `test_support`.
///
/// # Errors
///
/// [`MigrationError::Io`] for the failed move once it is undone, or
/// [`MigrationError::ResetIncomplete`] when the undo failed too: every file is then in `dir`,
/// `staging` or `backup`, and nothing is deleted.
#[doc(hidden)]
pub fn swap_migration_files(
    dir: &Path,
    staging: &Path,
    backup: &Path,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> MigrationResult<()> {
    fs::create_dir_all(backup).map_err(io_error("creating the reset backup", backup))?;
    let old = migration_filenames_in(dir)?;
    let new = migration_filenames_in(staging)?;
    let moves = old
        .iter()
        .map(|name| (dir.join(name.to_string()), backup.join(name.to_string())))
        .chain(
            new.iter()
                .map(|name| (staging.join(name.to_string()), dir.join(name.to_string()))),
        )
        .collect::<Vec<_>>();
    match move_all(&moves, &mut rename) {
        Ok(()) => Ok(()),
        Err(failed) if failed.undone => Err(failed.into_error()),
        Err(failed) => Err(MigrationError::ResetIncomplete {
            backup: backup.to_owned(),
            staging: Some(staging.to_owned()),
            source: Some(Box::new(failed.into_error())),
        }),
    }
}

/// Fails while a reset of `dir` waits for its migration to be applied: that migration is not in
/// the history yet, so a prune would delete it, and with it the way to finish the reset.
///
/// # Errors
///
/// [`MigrationError::ResetIncomplete`] naming the reset's backup.
pub(crate) fn check_no_pending_reset(dir: &Path) -> MigrationResult<()> {
    let backup = reset_backup_dir(dir);
    if fs::exists(&backup).map_err(io_error("checking the reset backup", &backup))? {
        return Err(MigrationError::ResetIncomplete {
            backup,
            staging: None,
            source: None,
        });
    }
    Ok(())
}

/// Removes the reset's backup: its record and the replaced files it kept.
fn remove_backup(backup: &Path) -> MigrationResult<()> {
    fs::remove_dir_all(backup).map_err(io_error("removing the reset backup", backup))
}

/// Puts the replaced files back: deletes the reset's migration files from `dir`, moves the
/// backup's files back into it, and removes the backup.
fn restore(dir: &Path, backup: &Path, record: &ResetRecord) -> MigrationResult<()> {
    for name in record.files() {
        let path = dir.join(name.to_string());
        fs::remove_file(&path).map_err(io_error("deleting the reset's migration file", &path))?;
    }
    for name in migration_filenames_in(backup)? {
        let from = backup.join(name.to_string());
        fs::rename(&from, dir.join(name.to_string()))
            .map_err(io_error("restoring the migration file", &from))?;
    }
    remove_backup(backup)
}

/// Applies the reset's migration in `mig_config`'s directory to `db`, replacing the history the
/// reset read, and removes the backup. Applying it is idempotent: a history that already holds
/// it alone only removes the backup.
///
/// # Errors
///
/// [`MigrationError::NoPendingReset`] without a reset's backup;
/// [`MigrationError::ResetIncomplete`] when the history is neither the one the reset read nor
/// its replacement, or the reset's migration is not in the directory unchanged; and the
/// migration's failure.
pub(crate) async fn replace_history(
    db: &Surreal<impl Connection>,
    mig_config: &MigrationConfig,
) -> MigrationResult<()> {
    let dir = mig_config.get_migration_dir()?;
    let backup = reset_backup_dir(&dir);
    let Some(record) = ResetRecord::read(&backup)? else {
        return Err(MigrationError::NoPendingReset);
    };
    let incomplete = || MigrationError::ResetIncomplete {
        backup: backup.clone(),
        staging: None,
        source: None,
    };
    let reading = HistoryReading::read(db).await?;
    reading.check_unlocked()?;
    if record.matches_replacement(&reading) {
        return remove_backup(&backup);
    }
    if !record.matches_old(&reading) {
        return Err(incomplete());
    }
    let Some(replacement) = mig_config
        .migration_files(false)?
        .into_iter()
        .find(|migration| record.matches_file(migration))
    else {
        return Err(incomplete());
    };
    MigrationRunner::run_up_pending_migrations(db, vec![replacement], &reading, true).await?;
    remove_backup(&backup)
}

/// Replaces `dir`'s migration files with `migration`, recording that it replaces `reading` of
/// `db`: under the history's lock, taken only if `reading` is still current, the database is
/// marked with the lock holder's name, then the files are staged, recorded in the backup with
/// that name as the token, and swapped in. A failure before the swap completes leaves the
/// original files in place, removes the directories this reset created, and only those, and
/// clears the database's pending mark, so a retry can stage; unless the clean-up or the swap's
/// undo failed, which keeps both.
///
/// Holding the lock keeps a prune out: one that read the history before the staging finds the
/// revision moved and cannot take the lock, and one that reads it after finds the backup.
///
/// # Errors
///
/// [`MigrationError::ResetIncomplete`] when an earlier reset's backup is still there, or when
/// the swap could not be undone; [`MigrationError::ResetPending`] while a reset staged from
/// another directory waits, before anything changes; [`MigrationError::HistoryLocked`] or
/// [`MigrationError::HistoryChanged`] when the lock cannot be taken; otherwise the failure of
/// marking the database, of creating a directory (a staging directory another reset holds,
/// say), or of writing or moving a file.
pub(crate) async fn stage_reset(
    db: &Surreal<impl Connection>,
    dir: &Path,
    mig_config: &MigrationConfig,
    reading: &HistoryReading,
    migration: &MigrationFile,
) -> MigrationResult<()> {
    let backup = reset_backup_dir(dir);
    let staging = reset_staging_dir(dir);
    let exists = |path: &Path| fs::exists(path).map_err(io_error("checking the directory", path));
    if exists(&backup)? {
        return Err(MigrationError::ResetIncomplete {
            backup,
            staging: exists(&staging)?.then_some(staging),
            source: None,
        });
    }
    MigrationRunner::with_lock(db, reading, "reset", |holder| async move {
        // The mark comes first: a record whose token the database lacks could never finish.
        run_transaction(db, Migration::mark_reset_raw(&holder).to_string()).await?;
        let record = ResetRecord::new(holder, reading, migration);
        match stage_files(dir, mig_config, &record, migration) {
            // Staging failed and removed what it made, so no reset waits: the mark goes, still
            // under the lock, and a retry can stage. `ResetIncomplete` keeps its backup, and so
            // the mark.
            Err(error) if !matches!(error, MigrationError::ResetIncomplete { .. }) => {
                let cleared = run_transaction(
                    db,
                    Migration::clear_pending_reset_raw(&record.token).to_string(),
                )
                .await;
                if let Err(clear_error) = cleared {
                    log::error!("{error}");
                    return Err(clear_error);
                }
                Err(error)
            }
            staged => staged,
        }
    })
    .await
}

/// Stages `migration` beside `dir`, writes `record` into the backup and swaps the files, for
/// [`stage_reset`].
fn stage_files(
    dir: &Path,
    mig_config: &MigrationConfig,
    record: &ResetRecord,
    migration: &MigrationFile,
) -> MigrationResult<()> {
    let backup = reset_backup_dir(dir);
    let staging = reset_staging_dir(dir);
    // `create_dir` fails when the directory exists, so a directory is this reset's only once it
    // created it; one an interrupted or concurrent reset left is never removed.
    let mut created = Vec::new();
    let staged = (|| -> MigrationResult<()> {
        fs::create_dir(&staging).map_err(io_error("creating the reset staging", &staging))?;
        created.push(staging.clone());
        migration.create_file(&mig_config.clone().set_custom_path(&staging))?;
        fs::create_dir(&backup).map_err(io_error("creating the reset backup", &backup))?;
        created.push(backup.clone());
        record.write(&backup)?;
        swap_migration_files(dir, &staging, &backup, |from, to| fs::rename(from, to))
    })();
    match staged {
        Err(error @ MigrationError::ResetIncomplete { .. }) => Err(error),
        Err(error) => {
            // The original files are in place. Only the directories this reset created go,
            // with the staged files and the record in them: left behind, they would block the
            // next reset.
            let removed = created.iter().try_for_each(fs::remove_dir_all);
            match removed {
                Ok(()) => Err(error),
                Err(_) => Err(MigrationError::ResetIncomplete {
                    backup,
                    staging: Some(staging),
                    source: Some(Box::new(error)),
                }),
            }
        }
        Ok(()) => {
            fs::remove_dir(&staging).map_err(io_error("removing the reset staging", &staging))
        }
    }
}

/// Settles a `reset --run` whose replacement failed with `error`, by reading the history again:
/// unchanged, the reset stops waiting, the replaced files are restored and `error` returned;
/// holding the reset's
/// migration alone, it committed after all, so the backup goes; anything else keeps the backup.
///
/// # Errors
///
/// `error` after a restore, or [`MigrationError::ResetIncomplete`] with it as the cause.
pub(crate) async fn settle_failed_reset(
    db: &Surreal<impl Connection>,
    dir: &Path,
    error: MigrationError,
) -> MigrationResult<()> {
    let backup = reset_backup_dir(dir);
    let incomplete = |source: MigrationError| MigrationError::ResetIncomplete {
        backup: backup.clone(),
        staging: None,
        source: Some(Box::new(source)),
    };
    let record = match ResetRecord::read(&backup) {
        Ok(Some(record)) => record,
        Ok(None) => return Err(error),
        Err(_) => return Err(incomplete(error)),
    };
    match HistoryReading::read(db).await {
        Ok(reading) if record.matches_old(&reading) => {
            // The reset stops waiting before its files go back, so a failure here keeps the
            // backup and the reset can still be finished.
            let cleared = run_transaction(
                db,
                Migration::clear_pending_reset_raw(&record.token).to_string(),
            )
            .await;
            if let Err(clear_error) = cleared {
                log::error!("{error}");
                return Err(incomplete(clear_error));
            }
            match restore(dir, &backup, &record) {
                Ok(()) => Err(error),
                // What is left to do is recover the files, so the restore's failure is the cause;
                // the migration's own failure is reported alongside it.
                Err(restore_error) => {
                    log::error!("{error}");
                    Err(incomplete(restore_error))
                }
            }
        }
        Ok(reading) if record.matches_replacement(&reading) => {
            log::warn!("{error}; the reset's migration committed nonetheless");
            remove_backup(&backup)
        }
        _ => Err(incomplete(error)),
    }
}
