use std::{
    env, fs,
    path::{Path, PathBuf},
};

use crate::DbResources;
use surrealdb::{Connection, Surreal, engine::any::Any};

use super::directory_lock::DirectoryLock;
use crate::migrations::*;

/// Where the migration files are and how they are checked. Built with [`new`](Self::new) and
/// the consuming setters.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct MigrationConfig {
    /// How closely migration files are checked against the history.
    mode: Mode,
    /// The migration directory relative to `CARGO_MANIFEST_DIR`; `migrations` by default.
    custom_path: Option<PathBuf>,
    /// Whether migrations are one-way or two-way. `None` until known: the directory cannot tell
    /// before it is initialized.
    migration_flag: Option<MigrationFlag>,
}

impl MigrationConfig {
    /// Strict mode, the default directory and no migration type.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the migration type.
    pub fn set_flag(mut self, flag: MigrationFlag) -> Self {
        self.migration_flag = Some(flag);
        self
    }

    /// The migration type, or an error when it is not set.
    ///
    /// # Errors
    ///
    /// [`MigrationError::MigrationFlagNotSet`] when no type is set.
    pub fn migration_flag_checked(&self) -> MigrationResult<MigrationFlag> {
        self.migration_flag
            .ok_or(MigrationError::MigrationFlagNotSet)
    }

    /// Sets the mode.
    pub fn set_mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    /// The mode.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Sets the migration directory, relative to `CARGO_MANIFEST_DIR`.
    pub fn set_custom_path(mut self, custom_path: impl Into<PathBuf>) -> Self {
        let custom_path = custom_path.into();
        self.custom_path = Some(custom_path);
        self
    }

    /// Manages one-way migrations with this configuration.
    #[must_use]
    pub fn one_way(&self) -> FileManagerUni {
        let mut config = self.clone();
        config.migration_flag = Some(MigrationFlag::OneWay);

        FileManagerUni::new(config)
    }

    /// Manages two-way migrations with this configuration.
    #[must_use]
    pub fn two_way(&self) -> FileManagerBi {
        let mut config = self.clone();
        config.migration_flag = Some(MigrationFlag::TwoWay);

        FileManagerBi::new(config)
    }

    /// The migration directory, created if missing.
    ///
    /// # Errors
    ///
    /// The failure of creating, checking or resolving the directory.
    pub fn get_migration_dir_create_if_none(&self) -> MigrationResult<PathBuf> {
        self.resolve_migration_directory(true)
    }

    /// The migration type from the directory's files; an error unless all are of one type.
    ///
    /// # Errors
    ///
    /// [`MigrationError::AmbiguousMigrationDirection`] unless the files are all of one type, and
    /// the failure of reading the directory.
    pub fn detect_migration_type(&self) -> MigrationResult<MigrationFlag> {
        let (one_way, two_way) = self.get_migrations_filenames(false)?.count_by_direction();
        match (one_way, two_way) {
            (1.., 0) => Ok(MigrationFlag::OneWay),
            (0, 1..) => Ok(MigrationFlag::TwoWay),
            _ => Err(MigrationError::AmbiguousMigrationDirection {
                one_way_filecount: one_way,
                two_way_filecount: two_way,
            }),
        }
    }

    /// Whether the migration directory has no migrations yet.
    ///
    /// # Errors
    ///
    /// The failure of reading the migration directory.
    pub fn is_first_migration(&self) -> MigrationResult<bool> {
        Ok(self.get_migrations_filenames(false)?.is_empty())
    }

    /// The migration directory, which must exist, as its canonical path.
    ///
    /// # Errors
    ///
    /// [`MigrationError::MigrationDirectoryDoesNotExist`] when it doesn't exist, and the failure
    /// of checking or resolving it.
    pub fn get_migration_dir(&self) -> MigrationResult<PathBuf> {
        self.resolve_migration_directory(false)
    }

    pub(crate) fn resolve_migration_directory(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<PathBuf> {
        let cargo_toml_directory =
            env::var("CARGO_MANIFEST_DIR").map_err(|_| MigrationError::PathDoesNotExist)?;
        let cargo_manifests_dir = Path::new(&cargo_toml_directory);
        let default_path = cargo_manifests_dir.join("migrations");
        let path = self
            .custom_path
            .as_ref()
            .map_or(default_path, |fp| cargo_manifests_dir.join(Path::new(&fp)));

        // Canonical, so every spelling of one directory, through a symbolic link or `..`, reaches
        // the same lock, staging and backup beside it.
        let canonical = |path: PathBuf| {
            fs::canonicalize(&path).map_err(|source| MigrationError::Io {
                action: "resolving the migration directory",
                path,
                source,
            })
        };
        let exists = fs::exists(&path).map_err(|source| MigrationError::Io {
            action: "checking the migration directory",
            path: path.clone(),
            source,
        })?;
        if exists && path.is_dir() {
            return canonical(path);
        }
        if create_dir_if_not_exists {
            fs::create_dir(&path).map_err(|source| MigrationError::Io {
                action: "creating the migration directory",
                path: path.clone(),
                source,
            })?;
            return canonical(path);
        }
        Err(MigrationError::MigrationDirectoryDoesNotExist(
            path.to_string_lossy().to_string(),
        ))
    }

    /// Takes the migration directory's lock, which every operation that reads the files to act
    /// on them holds from reading them until it is done (see [`DirectoryLock`]).
    ///
    /// # Errors
    ///
    /// [`MigrationError::MigrationDirectoryDoesNotExist`] without the directory,
    /// [`MigrationError::DirectoryLocked`] while another operation holds it, and the failure of
    /// resolving or locking it.
    pub(crate) fn lock_directory(&self) -> MigrationResult<DirectoryLock> {
        DirectoryLock::acquire(&self.get_migration_dir()?)
    }

    /// The migration directory's file names, sorted (see [`migration_filenames_in`]).
    ///
    /// # Errors
    ///
    /// The failure of resolving or reading the directory, or of parsing a `.surql` file's name.
    pub fn get_migrations_filenames(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<MigrationFilenames> {
        let migration_dir_path = self.resolve_migration_directory(create_dir_if_not_exists)?;
        log::info!("Migration dir path: {}", migration_dir_path.display());
        Ok(migration_filenames_in(&migration_dir_path)?.into())
    }

    /// The directory's migrations of the configured type, or the type its files have when none
    /// is configured, oldest first.
    pub(crate) fn migration_files(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<Vec<MigrationFile>> {
        let flag = match self.migration_flag {
            Some(flag) => flag,
            None => self.detect_migration_type()?,
        };
        Ok(match flag {
            MigrationFlag::TwoWay => self
                .get_two_way_migrations_sorted_asc(create_dir_if_not_exists)?
                .into_iter()
                .map(MigrationFile::from)
                .collect(),
            MigrationFlag::OneWay => self
                .get_oneway_migrations_sorted_asc(create_dir_if_not_exists)?
                .into_iter()
                .map(MigrationFile::from)
                .collect(),
        })
    }

    /// The two-way migrations, oldest first.
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration, including a missing up or down file.
    pub fn get_two_way_migrations_sorted_asc(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<Vec<MigrationFileTwoWayPair>> {
        Ok(self
            .get_two_way_migrations_sorted_desc(create_dir_if_not_exists)?
            .into_iter()
            .rev()
            .collect::<Vec<_>>())
    }

    /// The two-way migrations, newest first.
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration, including a missing up or down file.
    pub fn get_two_way_migrations_sorted_desc(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<Vec<MigrationFileTwoWayPair>> {
        self.get_migrations_filenames(create_dir_if_not_exists)?
            .bidirectional_pair_meta_sorted_desc_checked(&self.resolve_migration_directory(false)?)
    }

    /// The one-way migrations, oldest first.
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration in it.
    pub fn get_oneway_migrations_sorted_asc(
        &self,
        create_dir_if_not_exists: bool,
    ) -> MigrationResult<Vec<MigrationFileOneWay>> {
        self.get_migrations_filenames(create_dir_if_not_exists)?
            .unidirectional_pair_meta(&self.resolve_migration_directory(false)?)
    }
}

/// The migration file names in `dir`, sorted. Files that don't end in `.surql`, such as a
/// README, are not migrations and are left out; a `.surql` file whose name is not a migration
/// file name is an error, so a mistyped migration is not silently skipped.
pub(crate) fn migration_filenames_in(dir: &Path) -> MigrationResult<Vec<MigrationFilename>> {
    let read_error = |source| MigrationError::Io {
        action: "reading the migration directory",
        path: dir.to_owned(),
        source,
    };
    let mut filenames = vec![];
    for entry in fs::read_dir(dir).map_err(read_error)? {
        let name = entry
            .map_err(read_error)?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if Path::new(&name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("surql"))
        {
            filenames.push(MigrationFilename::try_from(name)?);
        }
    }
    filenames.sort();
    Ok(filenames)
}

/// Generates, applies and lists one-way migrations.
#[derive(Debug, Clone)]
pub struct FileManagerUni(MigrationConfig);

impl FileManagerUni {
    pub(crate) fn new(file_manager: MigrationConfig) -> Self {
        Self(file_manager)
    }

    /// The migrations, oldest first.
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration in it.
    pub fn get_migrations(&self) -> MigrationResult<Vec<MigrationFileOneWay>> {
        self.0.get_oneway_migrations_sorted_asc(false)
    }

    /// Writes a one-way migration from the difference between the directory and the codebase,
    /// compared in `comparison`'s namespace (see [`Comparison`]), after checking the directory
    /// against the history of `history`, the database `up` applies to.
    ///
    /// # Errors
    ///
    /// As [`MigratorDatabase::generate_migrations`].
    pub async fn generate_migrations<C: Connection>(
        &self,
        comparison: &Comparison<C>,
        history: &Surreal<C>,
        migration_basename: &Basename,
        codebase_resources: impl DbResources,
        prompter: impl Prompter,
    ) -> MigrationResult<()> {
        MigratorDatabase::generate_migrations(
            comparison,
            history,
            migration_basename,
            &self.0,
            codebase_resources,
            prompter,
        )
        .await
    }

    /// Applies the directory's pending migrations to `db`, each in its own transaction (see
    /// [`MigrationRunner`]). The migration directory must exist, and its lock is held until the
    /// last migration is applied, so no other operation deletes or replaces a file meanwhile.
    ///
    /// # Errors
    ///
    /// [`MigrationError::DirectoryLocked`] while another operation holds the directory, and the
    /// failure of reading the files or applying them.
    pub async fn run_pending_migrations(
        &self,
        db: &Surreal<impl Connection>,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let directory = self.0.lock_directory()?;
        self.run_pending_migrations_locked(&directory, db, update_strategy)
            .await
    }

    /// [`run_pending_migrations`](Self::run_pending_migrations) under `directory`, a lock its
    /// caller holds on the migration directory.
    pub(crate) async fn run_pending_migrations_locked(
        &self,
        _directory: &DirectoryLock,
        db: &Surreal<impl Connection>,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let migrations = self.get_migrations()?;
        MigrationRunner::apply_pending_migrations(db, migrations, update_strategy, self.0.mode())
            .await
    }

    /// Applies pending embedded migrations, each in its own transaction (see
    /// [`MigrationRunner`]).
    ///
    /// # Errors
    ///
    /// The failure of reading an embedded file, and the runner's (see [`MigrationRunner`]).
    pub async fn run_embedded_pending_migrations(
        &self,
        db: &Surreal<impl Connection>,
        one_way_embedded_migrations: EmbeddedMigrationsOneWay,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let migrations = one_way_embedded_migrations.to_migrations_one_way()?;
        MigrationRunner::apply_pending_migrations(db, migrations, update_strategy, self.0.mode())
            .await
    }

    /// List all migrations
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration in it, or `db`'s history.
    pub async fn list_migrations(
        &self,
        db: &Surreal<impl Connection>,
        status: Status,
        mode: Mode,
    ) -> MigrationResult<Vec<MigrationFilename>> {
        let migrations = self
            .get_migrations()?
            .into_iter()
            .map(|m| m.name().to_owned())
            .collect::<Vec<_>>();

        let migrations = MigrationRunner::list_migrations(db, migrations, status, mode).await?;

        Ok(migrations)
    }
}

/// Generates, applies, rolls back and lists two-way migrations.
#[derive(Debug, Clone)]
pub struct FileManagerBi(MigrationConfig);

impl FileManagerBi {
    pub(crate) fn new(file_manager: MigrationConfig) -> Self {
        Self(file_manager)
    }

    /// Get all migrations
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration, including a missing up or down file.
    pub fn get_migrations(&self) -> MigrationResult<Vec<MigrationFileTwoWayPair>> {
        self.0
            .get_migrations_filenames(false)?
            .bidirectional_pair_meta_sorted_desc_checked(
                &self.0.resolve_migration_directory(false)?,
            )
    }

    /// Writes a two-way migration from the difference between the directory and the codebase,
    /// compared in `comparison`'s namespace (see [`Comparison`]), after checking the directory
    /// against the history of `history`, the database `up` applies to.
    ///
    /// # Errors
    ///
    /// As [`MigratorDatabase::generate_migrations`].
    pub async fn generate_migrations<C: Connection>(
        &self,
        comparison: &Comparison<C>,
        history: &Surreal<C>,
        migration_basename: &Basename,
        codebase_resources: impl DbResources,
        prompter: impl Prompter,
    ) -> MigrationResult<()> {
        MigratorDatabase::generate_migrations(
            comparison,
            history,
            migration_basename,
            &self.0,
            codebase_resources,
            prompter,
        )
        .await
    }

    /// Applies the directory's pending migrations to `db`, each in its own transaction (see
    /// [`MigrationRunner`]). The migration directory must exist, and its lock is held until the
    /// last migration is applied, so no other operation deletes or replaces a file meanwhile.
    ///
    /// # Errors
    ///
    /// [`MigrationError::DirectoryLocked`] while another operation holds the directory, and the
    /// failure of reading the files or applying them.
    pub async fn run_up_pending_migrations(
        &self,
        db: &Surreal<impl Connection>,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let directory = self.0.lock_directory()?;
        self.run_up_pending_migrations_locked(&directory, db, update_strategy)
            .await
    }

    /// [`run_up_pending_migrations`](Self::run_up_pending_migrations) under `directory`, a lock
    /// its caller holds on the migration directory.
    pub(crate) async fn run_up_pending_migrations_locked(
        &self,
        _directory: &DirectoryLock,
        db: &Surreal<impl Connection>,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let migrations = self.get_migrations()?;
        MigrationRunner::apply_pending_migrations(db, migrations, update_strategy, self.0.mode())
            .await
    }

    /// Applies pending embedded migrations, each in its own transaction (see
    /// [`MigrationRunner`]).
    ///
    /// # Errors
    ///
    /// The failure of reading an embedded file, and the runner's (see [`MigrationRunner`]).
    pub async fn run_up_embedded_pending_migrations(
        &self,
        db: &Surreal<impl Connection>,
        two_way_embedded_migrations: EmbeddedMigrationsTwoWay,
        update_strategy: UpdateStrategy,
    ) -> MigrationResult<()> {
        let migrations = two_way_embedded_migrations.to_migrations_two_way()?;
        MigrationRunner::apply_pending_migrations(db, migrations, update_strategy, self.0.mode())
            .await
    }

    /// Rolls back migrations as `rollback_options` says, each in its own transaction (see
    /// [`MigrationRunner`]).
    ///
    /// # Errors
    ///
    /// The runner's failure (see [`MigrationRunner`]), including
    /// [`MigrationError::RollbackStopped`] when a lax rollback stops at a migration without a down
    /// file.
    pub async fn run_down_migrations(
        &self,
        db: &Surreal<Any>,
        rollback_options: RollbackOptions,
    ) -> MigrationResult<()> {
        MigrationRunner::rollback_migrations(db, &self.0, rollback_options).await?;

        Ok(())
    }

    /// List all migrations
    ///
    /// # Errors
    ///
    /// The failure of reading the directory or a migration in it, or `db`'s history.
    pub async fn list_migrations(
        &self,
        db: &Surreal<impl Connection>,
        status: Status,
        mode: Mode,
    ) -> MigrationResult<Vec<MigrationFilename>> {
        let migrations = self
            .get_migrations()?
            .into_iter()
            .map(|m| m.up().name.clone())
            .collect::<Vec<_>>();

        let migrations = MigrationRunner::list_migrations(db, migrations, status, mode).await?;

        Ok(migrations)
    }
}
