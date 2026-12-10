use super::up::Up;

use crate::DbResources;
use crate::migrations::*;
use clap::Args;

/// Generate migrations
#[derive(Args, Debug, Clone)]
pub struct Generate {
    /// Name of the migration
    #[arg(long)]
    pub(crate) name: Basename,

    /// Whether to run the migrations after generation
    #[arg(long)]
    pub(crate) run: bool,
}

impl Generate {
    /// Generates a migration named `name`, applying it afterwards when `run`.
    #[must_use]
    pub fn new(name: Basename, run: bool) -> Self {
        Self { name, run }
    }

    /// Generates a migration from the difference between the migration directory and the
    /// codebase's resources, after checking the directory against the history of the database
    /// `up` applies to, and applies it if asked.
    ///
    /// The migration directory's lock is held from reading its files until the new migration is
    /// written and, with `run`, applied, so no command, on this database or another sharing the
    /// directory, replaces the files it is generated from or deletes it before it applies.
    ///
    /// # Errors
    ///
    /// The failure of connecting, of finding the directory (such as
    /// [`MigrationError::MigrationDirectoryDoesNotExist`] before `init`),
    /// [`MigrationError::DirectoryLocked`] while another command holds it, detecting the
    /// migration type, checking the history, generating or applying.
    pub async fn run(
        &self,
        cli: &mut Migrator,
        codebase_resources: impl DbResources,
        prompter: impl Prompter,
    ) -> MigrationResult<()> {
        let file_manager = cli.file_manager();
        let comparison = cli.comparison().await?;
        cli.setup_db().await?;
        let history = cli.db()?;
        let directory = file_manager.lock_directory()?;
        let file_manager = file_manager
            .clone()
            .set_flag(file_manager.detect_migration_type()?);
        MigratorDatabase::generate_migrations_locked(
            &directory,
            &comparison,
            history,
            &self.name,
            &file_manager,
            codebase_resources,
            prompter,
        )
        .await?;

        if self.run {
            log::info!("Running generated migrations");
            Up::new(UpdateStrategy::Latest)
                .run_locked(cli, &directory)
                .await?;
        }

        log::info!("Migration generation done.");
        Ok(())
    }
}
