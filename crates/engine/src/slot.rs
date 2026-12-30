//! One thread while the IDE runs: what is known about it and who is using it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::Result;
use overworld_agent::{Prompt, Session};
use overworld_core::model::{ProjectId, Thread, ThreadId, Worktree};
use futures::FutureExt;
use tokio::sync::{Notify, OwnedMutexGuard, watch};

use crate::connection::Connected;
use crate::core::{Core, lock};
use crate::transcript::Conversation;

pub(crate) struct Slot {
    pub id: ThreadId,
    pub project: ProjectId,
    pub conversation: Mutex<Conversation>,
    /// Held by whoever works on the thread: a turn, or a delivery.
    pub work: Arc<tokio::sync::Mutex<Option<Connected>>>,
    /// The open session, for what happens during a turn.
    pub session: Mutex<Option<Session>>,
    /// Turns asked for and not finished. Changes with the conversation locked.
    pub turns: AtomicUsize,
    /// Goes up when the user stops the thread, which ends what was asked before.
    stops: watch::Sender<u64>,
    pub moving: Moving,
    /// The model did not come from the settings: the user picked it for this thread.
    pub model_chosen: AtomicBool,
    /// What was last sent, to try again.
    pub last_prompt: Mutex<Option<Prompt>>,
}

/// The change of a running thread to its new worktree.
#[derive(Default)]
pub(crate) struct Moving {
    /// Only one of the tools that run at the same time creates it.
    pub creating: tokio::sync::Mutex<()>,
    pub notify: Notify,
    /// Keys of the tool calls that became the notice about the worktree.
    pub taken: Mutex<HashSet<String>>,
}

impl Slot {
    pub fn new(thread: Thread) -> Self {
        Self {
            id: thread.id,
            project: thread.project,
            conversation: Mutex::new(Conversation::new(thread)),
            work: Arc::default(),
            session: Mutex::default(),
            turns: AtomicUsize::new(0),
            stops: watch::Sender::new(0),
            moving: Moving::default(),
            model_chosen: AtomicBool::new(false),
            last_prompt: Mutex::default(),
        }
    }

    pub fn thread(&self) -> Thread {
        lock(&self.conversation).thread.clone()
    }

    pub fn worktree(&self) -> Option<Worktree> {
        lock(&self.conversation).thread.worktree.clone()
    }

    /// Of a project that was removed.
    pub fn is_hidden(&self) -> bool {
        lock(&self.conversation).hidden
    }

    pub fn hide(&self, hidden: bool) {
        lock(&self.conversation).hidden = hidden;
    }

    /// Waits for whoever has the thread. The place in line is taken now, and not when the task that
    /// waits starts: tasks do not start in the order they are created.
    pub fn take_place(&self) -> impl Future<Output = OwnedMutexGuard<Option<Connected>>> + use<> {
        let mut place = Box::pin(self.work.clone().lock_owned());
        let free = (&mut place).now_or_never();
        async move {
            match free {
                Some(connected) => connected,
                None => place.await,
            }
        }
    }

    pub fn is_busy(&self) -> bool {
        self.turns.load(Ordering::SeqCst) > 0
    }

    pub fn stop(&self) {
        self.stops.send_modify(|stops| *stops += 1);
    }

    pub fn stops(&self) -> u64 {
        *self.stops.borrow()
    }

    /// Waits until the user stops what began at `since`.
    pub async fn stopped(&self, since: u64) {
        let mut stops = self.stops.subscribe();
        // The sender lives in `self`, so this only ends by the condition.
        let _ = stops.wait_for(|stops| *stops != since).await;
    }

    pub fn took_over(&self, key: &str) -> bool {
        lock(&self.moving.taken).contains(key)
    }

    /// Where the thread works: its worktree, or the project's own folder.
    pub fn folder(&self, core: &Core) -> Result<PathBuf> {
        match self.worktree() {
            Some(worktree) => Ok(worktree.path),
            None => Ok(core.project(self.project)?.path),
        }
    }
}
