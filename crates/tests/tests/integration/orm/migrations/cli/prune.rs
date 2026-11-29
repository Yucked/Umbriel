//! `prune` (`orm/src/migrations/cli/prune.rs`): deleting the files of migrations not applied,
//! and only those, once the user confirms the list.

use pretty_assertions::assert_eq;
use umbriel::migrations::*;
use umbriel_tests::migrations::{helpers::*, *};

/// The base names a confirmation listed, each once, in order.
fn listed(files: &[String]) -> Vec<Basename> {
    let mut names = files
        .iter()
        .map(|name| {
            MigrationFilename::try_from(name.clone())
                .expect("a migration file name")
                .basename()
        })
        .collect::<Vec<_>>();
    names.dedup();
    names
}

/// A project of `flag` with all twelve migrations written and the first five applied.
async fn five_applied(flag: MigrationFlag) -> Project {
    let project = Project::new(flag, Mode::Strict).await;
    generate_twelve(&project).await;
    project
        .run(Up::new(UpdateStrategy::Number(5)), Resources, allow_empty())
        .await;
    project
}

#[tokio::test]
async fn prune_deletes_only_unapplied_migrations_once_confirmed() {
    for flag in [MigrationFlag::OneWay, MigrationFlag::TwoWay] {
        let project = five_applied(flag).await;
        let prompter = allow_empty();
        project
            .run(Prune::default(), Resources, prompter.clone())
            .await;
        project.assert_state(first(5), first(5)).await;

        let confirmations = prompter.confirmations();
        assert_eq!(confirmations.len(), 1, "{confirmations:?}");
        let expected = TWELVE[5..]
            .iter()
            .map(|&name| Basename::from(name.to_owned()))
            .collect::<Vec<_>>();
        assert_eq!(listed(&confirmations[0]), expected);
        let per_migration = if project.reversible() { 2 } else { 1 };
        assert_eq!(confirmations[0].len(), expected.len() * per_migration);
    }
}

/// Regression (UMB-010): a missing history table read as an empty history, so prune against
/// the wrong database deleted every migration file.
#[tokio::test]
async fn prune_without_a_history_table_deletes_nothing() {
    for flag in [MigrationFlag::OneWay, MigrationFlag::TwoWay] {
        let project = Project::new(flag, Mode::Strict).await;
        generate_twelve(&project).await;
        let prompter = allow_empty();
        let error = project
            .try_run(Prune::default(), Resources, prompter.clone())
            .await
            .expect_err("refused");
        assert!(matches!(error, MigrationError::NoHistory), "{error:?}");
        project.assert_state(&TWELVE, &[]).await;
        assert!(prompter.confirmations().is_empty(), "nothing is asked");
    }
}

/// A database whose history was applied from another directory, with no name in common, makes
/// every file look unapplied: prune refuses it in both modes and deletes nothing.
#[tokio::test]
async fn prune_refuses_a_history_from_another_directory() {
    let project = five_applied(MigrationFlag::TwoWay).await;
    let files = migration_files(&project.dir);
    let mut stranger = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    stranger
        .run(
            Init::new("elsewhere".into(), true, true),
            Resources,
            allow_empty(),
        )
        .await;
    stranger.dir = project.dir.clone();

    for mode in [Mode::Strict, Mode::Lax] {
        stranger.mode = mode;
        let error = stranger
            .try_run(Prune::default().yes(), Resources, allow_empty())
            .await
            .expect_err("the history is not this directory's");
        assert!(
            matches!(&error, MigrationError::AppliedFileMissing { .. }),
            "{mode:?}: {error:?}"
        );
        assert_eq!(
            migration_files(&project.dir),
            files,
            "{mode:?}: nothing is deleted"
        );
    }
}

#[tokio::test]
async fn prune_refuses_to_delete_a_staged_reset() {
    let project = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    project
        .run(
            Init::new("initial".into(), true, true),
            Resources,
            allow_empty(),
        )
        .await;
    project
        .run(
            Reset::new("replacement".into(), true, false),
            ResourcesV3,
            allow_empty(),
        )
        .await;
    let files = migration_files(&project.dir);
    let backup = Reset::backup_dir(&project.dir);
    let backup_files = migration_files(&backup);

    project
        .try_run(Prune::default().yes(), ResourcesV3, allow_empty())
        .await
        .expect_err("prune refuses a directory with a pending reset");
    assert_eq!(migration_files(&project.dir), files);
    assert_eq!(migration_files(&backup), backup_files);
    project
        .run(Up::default().replace_history(), ResourcesV3, allow_empty())
        .await;
    project
        .assert_state(&["replacement"], &["replacement"])
        .await;
}

/// Databases sharing a migration directory each have a history lock of their own, so only the
/// directory's lock keeps a prune on one apart from a reset on the other: while it is held, both
/// refuse and change nothing, and once the reset has staged, the prune finds it pending.
#[tokio::test]
async fn databases_sharing_a_directory_take_turns_with_its_files() {
    use umbriel::test_support::DirectoryLock;

    let project = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    project
        .run(
            Init::new("initial".into(), true, true),
            Resources,
            allow_empty(),
        )
        .await;
    let mut other = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    other.dir = project.dir.clone();
    other.run(Up::default(), Resources, allow_empty()).await;
    let reset = || Reset::new("replacement".into(), true, false);
    let files = migration_files(&project.dir);

    // Standing in for a command on either database part-way through changing the files.
    let held = DirectoryLock::acquire(&std::fs::canonicalize(&project.dir).expect("resolved"))
        .expect("the directory is free");
    let error = project
        .try_run(Prune::default().yes(), ResourcesV3, allow_empty())
        .await
        .expect_err("the directory is held");
    assert!(
        matches!(&error, MigrationError::DirectoryLocked { .. }),
        "{error:?}"
    );
    let error = other
        .try_run(reset(), ResourcesV3, allow_empty())
        .await
        .expect_err("the directory is held");
    assert!(
        matches!(&error, MigrationError::DirectoryLocked { .. }),
        "{error:?}"
    );
    assert_eq!(migration_files(&project.dir), files, "nothing changed");
    drop(held);

    other.run(reset(), ResourcesV3, allow_empty()).await;
    let staged = migration_files(&project.dir);
    let error = project
        .try_run(Prune::default().yes(), ResourcesV3, allow_empty())
        .await
        .expect_err("the other database's reset is pending");
    assert!(
        matches!(&error, MigrationError::ResetIncomplete { .. }),
        "{error:?}"
    );
    assert_eq!(migration_files(&project.dir), staged, "nothing is deleted");
}

/// A directory reached through a symbolic link is the same directory: a reset staged through
/// the link and a prune through the real path share its lock and its backup, so the prune finds
/// the reset pending and deletes nothing.
#[cfg(unix)]
#[tokio::test]
async fn a_directory_reached_through_a_link_shares_its_lock_and_backup() {
    use umbriel::test_support::DirectoryLock;

    let project = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    project
        .run(
            Init::new("initial".into(), true, true),
            Resources,
            allow_empty(),
        )
        .await;
    let links = tempfile::tempdir().expect("a directory for the link");
    let link = links.path().join("alias");
    std::os::unix::fs::symlink(&project.dir, &link).expect("the link is made");
    let mut other = Project::new(MigrationFlag::TwoWay, Mode::Strict).await;
    other.dir = link;
    other.run(Up::default(), Resources, allow_empty()).await;
    let reset = || Reset::new("replacement".into(), true, false);

    let held = DirectoryLock::acquire(&std::fs::canonicalize(&project.dir).expect("resolved"))
        .expect("the directory is free");
    let error = other
        .try_run(reset(), ResourcesV3, allow_empty())
        .await
        .expect_err("the directory is held under its real path");
    assert!(
        matches!(&error, MigrationError::DirectoryLocked { .. }),
        "{error:?}"
    );
    drop(held);

    other.run(reset(), ResourcesV3, allow_empty()).await;
    let staged = migration_files(&project.dir);
    let error = project
        .try_run(Prune::default().yes(), ResourcesV3, allow_empty())
        .await
        .expect_err("the reset staged through the link is pending");
    assert!(
        matches!(&error, MigrationError::ResetIncomplete { .. }),
        "{error:?}"
    );
    assert_eq!(migration_files(&project.dir), staged, "nothing is deleted");
}

#[tokio::test]
async fn a_declined_prune_deletes_nothing() {
    let project = five_applied(MigrationFlag::TwoWay).await;
    let error = project
        .try_run(Prune::default(), Resources, allow_empty().confirming(false))
        .await
        .expect_err("declined");
    assert!(matches!(error, MigrationError::Declined), "{error:?}");
    project.assert_state(&TWELVE, first(5)).await;
}

/// `--yes` deletes without asking.
#[tokio::test]
async fn prune_with_yes_does_not_ask() {
    let project = five_applied(MigrationFlag::TwoWay).await;
    let prompter = allow_empty().confirming(false);
    project
        .run(Prune::default().yes(), Resources, prompter.clone())
        .await;
    project.assert_state(first(5), first(5)).await;
    assert!(prompter.confirmations().is_empty(), "nothing is asked");
}
