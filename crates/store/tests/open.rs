mod common;

use std::fs;

use common::{Fixture, raw};
use overworld_store::Store;

#[test]
fn is_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Store>();
}

#[test]
fn creates_the_folder_even_with_accents_and_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir
        .path()
        .join("Configurações do João/dados #%20/overworld.db");
    let machine = Store::open(&path).unwrap().machine();
    assert!(path.is_file());
    assert_eq!(Store::open(&path).unwrap().machine(), machine);
}

#[test]
fn keeps_the_machine() {
    let fixture = Fixture::new();
    assert_eq!(fixture.reopen().machine(), fixture.store.machine());
    assert_ne!(Fixture::new().store.machine(), fixture.store.machine());
}

#[test]
fn migrates_an_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overworld.db");
    fs::write(&path, "").unwrap();
    let store = Store::open(&path).unwrap();
    assert!(store.threads().unwrap().is_empty());
    let version: i64 = raw(&path)
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert!(version > 0);
}

#[test]
fn keeps_what_the_first_version_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overworld.db");
    let old = raw(&path);
    old.execute_batch(include_str!("../src/migrations/1.sql"))
        .unwrap();
    old.execute_batch(
        "INSERT INTO machines VALUES (x'00000000000000000000000000000001', 1);
         INSERT INTO this_machine VALUES (1, x'00000000000000000000000000000001', 1);
         INSERT INTO projects VALUES (x'00000000000000000000000000000002', 'shop', NULL, 1);
         INSERT INTO project_paths VALUES (x'00000000000000000000000000000002',
             x'00000000000000000000000000000001', '/shop', 1);
         INSERT INTO threads (id, project_id, machine_id, title, state, updated_at, changed_at)
             VALUES (x'00000000000000000000000000000003', x'00000000000000000000000000000002',
                 x'00000000000000000000000000000001', 'Old', '\"Idle\"', 1, 1);
         PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(old);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.machine().as_u128(), 1);
    assert_eq!(store.projects().unwrap()[0].name, "shop");
    assert_eq!(store.threads().unwrap()[0].title, "Old");
}

#[test]
fn uses_wal() {
    let fixture = Fixture::new();
    let mode: String = fixture
        .raw()
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
}

#[test]
fn refuses_a_newer_version_without_touching_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overworld.db");
    raw(&path)
        .pragma_update(None, "user_version", 9_999)
        .unwrap();
    let before = fs::read(&path).unwrap();

    let error = Store::open(&path).err().unwrap();
    assert!(format!("{error:#}").contains("newer version"), "{error:#}");
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn refuses_a_file_that_is_not_a_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overworld.db");
    let content = "isto não é um banco de dados. ".repeat(100);
    fs::write(&path, &content).unwrap();
    assert!(Store::open(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
}

#[test]
fn opens_a_new_file_from_many_threads_at_once() {
    for _ in 0..50 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overworld.db");
        let machines: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| Store::open(&path).unwrap().machine()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(machines.iter().all(|machine| *machine == machines[0]));
    }
}

#[cfg(unix)]
#[test]
fn is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let fixture = Fixture::new();
    fixture.saved_project();
    assert_eq!(mode(&fixture.path), 0o600);
    assert_eq!(mode(&fixture.path.with_extension("db-wal")), 0o600);

    let files = ["db", "db-wal", "db-shm"].map(|end| fixture.path.with_extension(end));
    for file in &files {
        fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
    }
    fixture.reopen();
    for file in &files {
        assert_eq!(mode(file), 0o600, "{}", file.display());
    }
}

/// Unix drops every lock of a process on a file when it closes any handle to
/// it, so opening again must not open the file behind SQLite's back.
#[cfg(target_os = "linux")]
#[test]
fn keeps_its_locks_when_opened_again() {
    use std::os::unix::fs::MetadataExt;

    let fixture = Fixture::new();
    let inode = format!(":{} ", fs::metadata(&fixture.path).unwrap().ino());
    let locked = || {
        let locks = fs::read_to_string("/proc/locks").unwrap();
        locks.lines().any(|lock| lock.contains(&inode))
    };
    assert!(locked());
    let _again = fixture.reopen();
    assert!(locked());
}
