//! Local persistence in SQLite.
//!
//! Everything here is synchronous. Rows are ready to be synced between
//! machines later; the files in `migrations` describe them.

mod messages;
mod open;
mod projects;
mod skills;
mod threads;

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use overworld_core::model::Timestamp;
use rusqlite::Connection;
use uuid::Uuid;

/// The database of the app. Share one between threads: calls take turns.
pub struct Store {
    connection: Mutex<Connection>,
    machine: Uuid,
}

impl Store {
    /// Opens the database, creating or migrating it when needed.
    pub fn open(path: &Path) -> Result<Self> {
        let (connection, machine) = open::open(path)
            .with_context(|| format!("Could not open the data in {}", path.display()))?;
        Ok(Self {
            connection: Mutex::new(connection),
            machine,
        })
    }

    /// Identifies this computer. Created with the database.
    #[must_use]
    pub fn machine(&self) -> Uuid {
        self.machine
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        // A panic midway rolls its transaction back, so the connection is fine.
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn now() -> Timestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| elapsed.as_millis().try_into().ok())
        .unwrap_or(0)
}

/// Paths are stored as text, the only form every system can read back.
fn path_text(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| {
        format!(
            "The path {} has characters that cannot be saved.",
            path.display()
        )
    })
}
