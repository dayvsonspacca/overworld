//! What every part of the engine shares.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use overworld_agent::gate::Gate;
use overworld_core::engine::{Command, Event};
use overworld_core::model::{Project, ProjectId, Thread, ThreadId, Timestamp};
use overworld_store::Store;

use crate::connector::Connector;
use crate::slot::Slot;

pub(crate) type Emit = Box<dyn Fn(Event) + Send + Sync>;

pub(crate) struct Core {
    pub data_dir: PathBuf,
    pub store: Store,
    pub connector: Connector,
    pub gate: Gate,
    /// This program, which the agent starts as its hook.
    pub exe: PathBuf,
    pub slots: Mutex<HashMap<ThreadId, Arc<Slot>>>,
    /// Held from reading the projects to telling the interface, so that two additions neither
    /// repeat a project nor arrive out of order.
    pub projects: Mutex<()>,
    /// The models offered the last time, to show before a session opens.
    pub models: Mutex<Vec<String>>,
    emit: Emit,
    /// The agents are being killed: how their turns end says nothing.
    quitting: AtomicBool,
}

impl Core {
    pub fn new(data_dir: PathBuf, store: Store, connector: Connector, gate: Gate, emit: Emit) -> Result<Self> {
        let models = std::fs::read(data_dir.join(MODELS_FILE))
            .ok()
            .and_then(|content| serde_json::from_slice(&content).ok())
            .unwrap_or_default();
        Ok(Self {
            exe: std::env::current_exe().context("Could not find the program's own file")?,
            data_dir,
            store,
            connector,
            gate,
            slots: Mutex::default(),
            projects: Mutex::default(),
            models: Mutex::new(models),
            emit,
            quitting: AtomicBool::new(false),
        })
    }

    pub fn emit(&self, event: Event) {
        if !self.is_quitting() {
            (self.emit)(event);
        }
    }

    /// Tells the user that `command` failed.
    pub fn failed(&self, command: Command, error: &anyhow::Error) {
        self.emit(Event::Error {
            command: Some(command),
            message: words(error),
        });
    }

    /// Tells the user when something done behind the scenes, such as saving, failed.
    pub fn check<T>(&self, result: Result<T>) -> Option<T> {
        result
            .inspect_err(|error| {
                self.emit(Event::Error {
                    command: None,
                    message: words(error),
                });
            })
            .ok()
    }

    pub fn quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn slot(&self, thread: ThreadId) -> Result<Arc<Slot>> {
        lock(&self.slots)
            .get(&thread)
            .cloned()
            .context("This thread no longer exists")
    }

    pub fn all_slots(&self) -> Vec<Arc<Slot>> {
        lock(&self.slots).values().cloned().collect()
    }

    pub fn add_slot(&self, thread: Thread) -> Arc<Slot> {
        let id = thread.id;
        let slot = Arc::new(Slot::new(thread));
        lock(&self.slots).insert(id, slot.clone());
        slot
    }

    pub fn project(&self, id: ProjectId) -> Result<Project> {
        let projects = self.store.projects()?;
        let mut projects = projects.into_iter();
        projects
            .find(|project| project.id == id)
            .context("This project is not on this machine")
    }

    pub fn set_models(&self, available: &[String]) {
        let mut models = lock(&self.models);
        if *models != available {
            available.clone_into(&mut models);
            // Only spares an empty list the next time.
            if let Ok(content) = serde_json::to_vec(available) {
                let _ = std::fs::write(self.data_dir.join(MODELS_FILE), content);
            }
        }
    }
}

const MODELS_FILE: &str = "models.json";

/// The whole chain of causes, for the user.
pub(crate) fn words(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now() -> Timestamp {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |elapsed| {
        elapsed.as_millis().try_into().unwrap_or(Timestamp::MAX)
    })
}

/// Runs what blocks, such as git, away from the threads that serve the agents.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .context("An internal task failed")?
}
