use crate::migrations::{
    database::{db_runner::prune_confirmed, migration_model::HistoryReading, replacement},
    *,
};
use clap::Args;

/// Delete Unapplied local migration files that have not been applied to the current database instance
/// cargo run -- prune
#[derive(Args, Debug, Clone, Default)]
#[must_use]
pub struct Prune {
    /// Delete without asking for confirmation
    #[arg(long)]
    pub(crate) yes: bool,
}

impl Prune {
    /// Deletes without asking for confirmation.
    pub fn yes(mut self) -> Self {
        self.yes = true;
        self
    }

    /// Deletes the migration files not applied to the database, once `prompter` confirms the
    /// list (unless `--yes`). They are deleted under the history's lock, taken only if the
    /// history is still the one the list was made from. The migration directory's lock is held
    /// from before the list is made until the files are deleted, so no command on another
    /// database sharing the directory changes its files in between.
    ///
    /// # Errors
    ///
    /// [`MigrationError::DirectoryLocked`] while another command holds the directory;
    /// [`MigrationError::ResetIncomplete`] while a reset waits for its migration, which is not
    /// applied yet and must not be pruned; [`MigrationError::NoHistory`] when the database has no
    /// history table; [`MigrationError::NoMigrationsRegisteredYetInDb`] or
    /// [`MigrationError::AppliedFileMissing`] when the history doesn't show it belongs to the
    /// directory (see below); [`MigrationError::Declined`]; [`MigrationError::HistoryChanged`]
    /// when the history changed after the list was made; and the failure of connecting or
    /// deleting a file.
    ///
    /// A history recorded from another directory would make every file look unapplied, so the
    /// history must show it belongs to this one first: at least one migration applied, and its
    /// files in the directory, every applied one in strict mode and at least one in lax mode.
    pub async fn run(&self, cli: &mut Migrator, prompter: impl Prompter) -> MigrationResult<()> {
        cli.setup_db().await?;
        let file_manager = cli.file_manager();
        let dir = file_manager.get_migration_dir()?;
        let _directory = file_manager.lock_directory()?;
        let db = cli.db()?;
        let reading = HistoryReading::read(db).await?;
        reading.check_unlocked()?;
        // After the read: a reset staging later takes the lock and moves the revision, so this
        // reading can no longer take the lock to delete files.
        replacement::check_no_pending_reset(&dir)?;
        let selection = MigrationRunner::pending_filenames(&reading, &file_manager)?.into_vec();
        check_history_of_directory(&reading, &file_manager, file_manager.mode())?;
        if selection.is_empty() {
            log::info!("No unapplied migration files to prune");
            return Ok(());
        }
        let listed = selection
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        confirmed(
            &prompter,
            self.yes,
            "Delete these unapplied migration files",
            &listed,
        )?;
        prune_confirmed(db, &file_manager, &reading, &selection).await?;
        log::info!("Prune successful");
        Ok(())
    }
}

/// Fails unless `reading` shows it is the history of `mig_config`'s directory: at least one
/// applied migration, and the files of every applied migration in strict mode, or of at least
/// one in lax mode, which lets applied files be deleted.
fn check_history_of_directory(
    reading: &HistoryReading,
    mig_config: &MigrationConfig,
    mode: Mode,
) -> MigrationResult<()> {
    let Some(newest) = reading.newest() else {
        return Err(MigrationError::NoMigrationsRegisteredYetInDb);
    };
    let on_disk = mig_config
        .get_migrations_filenames(false)?
        .into_vec()
        .into_iter()
        .map(|name| name.to_up())
        .collect::<std::collections::BTreeSet<_>>();
    let mut missing = reading
        .applied
        .keys()
        .filter(|name| !on_disk.contains(*name));
    match mode {
        Mode::Strict => match missing.next() {
            Some(name) => Err(MigrationError::AppliedFileMissing { name: name.clone() }),
            None => Ok(()),
        },
        Mode::Lax if missing.count() == reading.applied.len() => {
            Err(MigrationError::AppliedFileMissing {
                name: newest.clone(),
            })
        }
        Mode::Lax => Ok(()),
    }
}
