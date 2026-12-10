use super::up::Up;
use crate::DbResources;
use crate::migrations::*;
use clap::Args;

/// Init migrations
#[derive(Args, Debug, Clone)]
pub struct Init {
    /// Name of the first migration file(s)
    #[arg(long)]
    pub(crate) name: Basename,

    /// Whether to run the migrations after initialization
    #[arg(long)]
    pub(crate) run: bool,

    /// Write two-way migrations (an up and a down file each) instead of one-way ones
    #[arg(short, long)]
    pub(crate) reversible: bool,
}

impl Init {
    /// Initializes migrations with a first migration named `name`, two-way when `reversible`,
    /// applying it afterwards when `run`.
    #[must_use]
    pub fn new(name: Basename, reversible: bool, run: bool) -> Self {
        Self {
            name,
            run,
            reversible,
        }
    }

    /// Whether the migrations are two-way.
    #[must_use]
    pub fn reversible(&self) -> bool {
        self.reversible
    }

    /// Generates the first migration from the codebase's resources, and applies it if asked.
    /// The migration directory's lock is held from checking that it is empty until the
    /// migration is written and, with `run`, applied, so no other command writes or deletes a
    /// file in between.
    ///
    /// # Errors
    ///
    /// [`MigrationError::DirectoryLocked`] while another command holds the directory,
    /// [`MigrationError::AlreadyInitialized`] when it holds migrations, or the failure of
    /// reading the directory, generating or applying.
    pub async fn run(
        &self,
        cli: &mut Migrator,
        codebase_resources: impl DbResources,
        prompter: impl Prompter,
    ) -> MigrationResult<()> {
        let flag = if self.reversible {
            MigrationFlag::TwoWay
        } else {
            MigrationFlag::OneWay
        };
        let file_manager = cli.file_manager().set_flag(flag);
        file_manager.get_migration_dir_create_if_none()?;
        let directory = file_manager.lock_directory()?;
        if !file_manager.get_migrations_filenames(false)?.is_empty() {
            return Err(MigrationError::AlreadyInitialized);
        }

        let comparison = cli.comparison().await?;
        cli.setup_db().await?;
        let history = cli.db()?;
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
            log::info!("Running initial migrations");
            self.up().run_locked(cli, &directory).await?;
        }

        log::info!("Successfully initialized and generated first migration(s)");
        Ok(())
    }

    /// The `up` that applies every pending migration.
    pub fn up(&self) -> Up {
        Up::new(UpdateStrategy::Latest)
    }
}
