//! Migration files (`orm/src/migrations/files/file_metadata.rs`): a two-way pair is the up and
//! down of one migration, and a one-way file is neither half of a pair.

use umbriel::migrations::*;

fn file(name: &str, content: &str) -> FileMetadata {
    FileMetadata::new(
        name.parse().expect("a migration file name"),
        content.to_owned().into(),
    )
}

/// A two-way migration's files arrive together: when the second move fails, the first is put
/// back, so the directory holds neither half and nothing is left beside it.
#[test]
fn a_pair_is_created_whole_or_not_at_all() {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let dir = temp.path().join("migrations");
    let config = MigrationConfig::new().set_custom_path(&dir);
    let migration = MigrationFile::TwoWay(
        MigrationFileTwoWayPair::new(
            file("20231030025711_note.up.surql", "DEFINE TABLE note;"),
            file("20231030025711_note.down.surql", "REMOVE TABLE note;"),
        )
        .expect("a pair"),
    );
    let mut moves = 0;
    let error = migration
        .create_file_moving(&config, |from, to| {
            moves += 1;
            if moves == 2 {
                return Err(std::io::Error::other("the second move fails"));
            }
            std::fs::rename(from, to)
        })
        .expect_err("the second move fails");
    assert!(matches!(error, MigrationError::Io { .. }), "{error:?}");
    let in_dir = || {
        std::fs::read_dir(&dir)
            .expect("the directory is read")
            .count()
    };
    assert_eq!(in_dir(), 0, "neither half is in the directory");
    assert!(
        !dir.with_extension("writing").exists(),
        "nothing is left beside the directory"
    );

    migration
        .create_file(&config)
        .expect("a later write succeeds");
    assert_eq!(in_dir(), 2, "both halves are written");
}

/// A write removes only the staging files it created: files already in the staging, the one
/// it refuses to overwrite and the one it never reaches, survive its failure.
#[test]
fn a_failed_write_keeps_staging_files_it_did_not_create() {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let dir = temp.path().join("migrations");
    let staging = dir.with_extension("writing");
    std::fs::create_dir_all(&staging).expect("another write's staging");
    let existing = [
        ("20231030025711_note.down.surql", "another write's down"),
        ("20231030025711_note.up.surql", "another write's up"),
    ];
    for (name, content) in existing {
        std::fs::write(staging.join(name), content).expect("written");
    }
    let config = MigrationConfig::new().set_custom_path(&dir);
    let migration = MigrationFile::TwoWay(
        MigrationFileTwoWayPair::new(
            file("20231030025711_note.up.surql", "DEFINE TABLE note;"),
            file("20231030025711_note.down.surql", "REMOVE TABLE note;"),
        )
        .expect("a pair"),
    );

    let error = migration
        .create_file(&config)
        .expect_err("the staging file exists");
    assert!(matches!(error, MigrationError::Io { .. }), "{error:?}");
    for (name, content) in existing {
        assert_eq!(
            std::fs::read_to_string(staging.join(name)).expect("the file survives"),
            content
        );
    }
    let in_dir = std::fs::read_dir(&dir)
        .expect("the directory is read")
        .count();
    assert_eq!(in_dir, 0, "nothing reaches the directory");
}

#[test]
fn a_pair_is_the_up_and_down_of_one_migration() {
    let up = || file("20231030025711_note.up.surql", "DEFINE TABLE note;");
    let down = || file("20231030025711_note.down.surql", "REMOVE TABLE note;");
    let pair = MigrationFileTwoWayPair::new(up(), down()).expect("a pair");
    assert_eq!(pair.up(), &up());
    assert_eq!(pair.down(), &down());

    for (up, down) in [
        (down(), up()),
        (up(), file("20231030025711_other.down.surql", "")),
        (up(), file("20231030025712_note.down.surql", "")),
        (up(), file("20231030025711_note.surql", "")),
    ] {
        let error = MigrationFileTwoWayPair::new(up, down).expect_err("not a pair");
        assert!(
            matches!(error, MigrationError::InvalidMigrationName(_)),
            "{error:?}"
        );
    }
}

#[test]
fn a_one_way_file_is_not_half_of_a_pair() {
    assert!(MigrationFileOneWay::new(file("20231030025711_note.surql", "")).is_ok());
    for half in [
        "20231030025711_note.up.surql",
        "20231030025711_note.down.surql",
    ] {
        let error = MigrationFileOneWay::new(file(half, "")).expect_err("a two-way half");
        assert!(
            matches!(error, MigrationError::InvalidMigrationName(_)),
            "{error:?}"
        );
    }
}
