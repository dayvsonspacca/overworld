//! Opening the file, and bringing it to the current version.

use std::{
    fs::{self, OpenOptions},
    io::ErrorKind,
    path::{self, Path},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use uuid::Uuid;

use crate::now;

/// `user_version` counts how many of these ran. Never change one that shipped.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/1.sql"),
    include_str!("migrations/2.sql"),
    include_str!("migrations/3.sql"),
    include_str!("migrations/4.sql"),
];

/// How long to wait for another process that is writing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn open(path: &Path) -> Result<(Connection, Uuid)> {
    // SQLite reads a path that starts with `file:` as an address with options.
    // An absolute one never does.
    let path = &path::absolute(path)?;
    create_private(path)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(path, flags)?;
    connection.busy_timeout(BUSY_TIMEOUT)?;

    // Before anything is written, so a newer database stays as it was.
    version(&connection)?;
    if use_wal(&connection)? {
        // Safe only with WAL: a power cut may undo the last writes, never more.
        connection.pragma_update(None, "synchronous", "NORMAL")?;
    }
    connection.pragma_update(None, "foreign_keys", true)?;
    let machine = migrate(&mut connection)?;
    Ok((connection, machine))
}

/// Creates the file when it is missing, and keeps it to the user: it has whole
/// conversations.
///
/// An existing file is never opened here. Closing it would drop the locks that
/// another store of this process holds on it.
fn create_private(path: &Path) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    #[cfg(unix)]
    restrict(path)?;
    Ok(())
}

/// SQLite copies the permissions to the `-wal` and `-shm` files it creates, but
/// those left by a crash keep the ones they had.
#[cfg(unix)]
fn restrict(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        let restricted = fs::metadata(&file).and_then(|metadata| {
            if metadata.permissions().mode() & 0o777 == 0o600 {
                return Ok(());
            }
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600))
        });
        match restricted {
            // The companions come and go with the other stores.
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(())
}

/// How many migrations already ran.
fn version(connection: &Connection) -> Result<usize> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match usize::try_from(version) {
        Ok(version) if version <= MIGRATIONS.len() => Ok(version),
        _ => bail!("It was created by a newer version of Overworld. Update Overworld to use it."),
    }
}

/// Returns whether the file system allows WAL.
///
/// SQLite does not always wait for others when entering WAL, so we do.
fn use_wal(connection: &Connection) -> Result<bool> {
    let started = Instant::now();
    loop {
        let mode = connection
            .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0));
        match mode {
            Err(error)
                if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && started.elapsed() < BUSY_TIMEOUT =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            mode => return Ok(mode? == "wal"),
        }
    }
}

fn migrate(connection: &mut Connection) -> Result<Uuid> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Read again: another process may have migrated while this one waited.
    let version = version(&transaction)?;
    for migration in &MIGRATIONS[version..] {
        transaction
            .execute_batch(migration)
            .context("Could not update the data to this version")?;
    }
    if version < MIGRATIONS.len() {
        transaction.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
    }
    if version == 0 {
        create_machine(&transaction)?;
    }
    let machine = transaction.query_row("SELECT machine_id FROM this_machine", [], |row| {
        row.get(0).map(Uuid::from_bytes)
    })?;
    transaction.commit()?;
    Ok(machine)
}

fn create_machine(connection: &Connection) -> Result<()> {
    let machine = Uuid::now_v7();
    let now = now();
    connection.execute(
        "INSERT INTO machines (id, changed_at) VALUES (?1, ?2)",
        (machine.as_bytes(), now),
    )?;
    connection.execute(
        "INSERT INTO this_machine (only_row, machine_id, changed_at) VALUES (1, ?1, ?2)",
        (machine.as_bytes(), now),
    )?;
    Ok(())
}
