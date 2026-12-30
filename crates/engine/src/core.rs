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
use crate::settings::Preferences;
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
    /// Held from reading the projects to telling the interface, so that two changes neither
    /// repeat a project nor arrive out of order.
    pub projects: Mutex<()>,
    /// Held while the skills change, for the same reasons.
    pub skills: Mutex<()>,
    /// See [`InUse`](crate::projects::InUse). A project comes once for each use.
    pub in_use: Mutex<Vec<ProjectId>>,
    pub preferences: Mutex<Preferences>,
    emit: Emit,
    /// The agents are being killed: how their turns end says nothing.
    quitting: AtomicBool,
}

impl Core {
    pub fn new(data_dir: PathBuf, store: Store, connector: Connector, gate: Gate, emit: Emit) -> Result<Self> {
        Ok(Self {
            exe: std::env::current_exe().context("Could not find the program's own file")?,
            preferences: Mutex::new(Preferences::read(&data_dir)),
            data_dir,
            store,
            connector,
            gate,
            slots: Mutex::default(),
            projects: Mutex::default(),
            skills: Mutex::default(),
            in_use: Mutex::default(),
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
            .filter(|slot| !slot.is_hidden())
            .cloned()
            .context("This thread no longer exists")
    }

    /// Also those of removed projects.
    pub fn all_slots(&self) -> Vec<Arc<Slot>> {
        lock(&self.slots).values().cloned().collect()
    }

    pub fn add_slot(&self, thread: Thread) -> Arc<Slot> {
        let id = thread.id;
        let slot = Arc::new(Slot::new(thread));
        lock(&self.slots).insert(id, slot.clone());
        slot
    }

    /// Sends the list of threads.
    pub fn tell_threads(&self) {
        // Nothing changes until the list is sent, or it would undo a newer change.
        let slots = lock(&self.slots);
        let threads: Vec<_> = slots.values().map(|slot| lock(&slot.conversation)).collect();
        let shown = threads.iter().filter(|conversation| !conversation.hidden);
        self.emit(Event::Threads(shown.map(|shown| shown.thread.clone()).collect()));
    }

    pub fn project(&self, id: ProjectId) -> Result<Project> {
        let projects = self.store.projects()?;
        let mut projects = projects.into_iter();
        projects
            .find(|project| project.id == id)
            .context("This project is not on this machine")
    }
}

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
