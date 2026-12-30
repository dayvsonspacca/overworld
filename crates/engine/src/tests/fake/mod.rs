//! An agent that does what the messages say, line by line. See `script.rs` for what they can say.
//!
//! It speaks its own way (`adapter.rs`), so the engine cannot depend on how the real ones do.

mod adapter;
mod gate;
mod script;
mod server;
mod tools;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use futures::FutureExt;
use futures::future::BoxFuture;
use overworld_agent::Agent;
use overworld_agent::providers::{Backend, Progress};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use self::script::Step;
use crate::core::lock;

/// What the engine asked of the agent, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    Start,
    New { session: String, folder: PathBuf },
    Resume { session: String, folder: PathBuf },
    Close { session: String },
    Model { session: String, model: String },
    Prompt { session: String, folder: PathBuf, text: String },
}

/// Outlives the engine, as what the agent keeps on disk does.
pub struct Fake {
    did: Mutex<Vec<Did>>,
    /// Conversations that can be resumed, with what was left to do in each.
    left: Mutex<HashMap<String, Vec<Step>>>,
    /// Points where the agent waits until the test lets it go on.
    held: watch::Sender<HashSet<String>>,
    reached: Mutex<Vec<String>>,
    /// What the agent says about the login, which may no longer be accepted.
    signed_in: AtomicBool,
    accepted: AtomicBool,
    /// Of the agent that started last.
    kill: Mutex<CancellationToken>,
    installed: Mutex<Result<(), String>>,
    /// The folder that the last session was opened with.
    skills: Mutex<Option<PathBuf>>,
    /// Why no conversation can be resumed for now.
    no_resume: Mutex<Option<String>>,
}

impl Fake {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            did: Mutex::default(),
            left: Mutex::default(),
            held: watch::Sender::default(),
            reached: Mutex::default(),
            signed_in: AtomicBool::new(true),
            accepted: AtomicBool::new(true),
            kill: Mutex::default(),
            installed: Mutex::new(Ok(())),
            skills: Mutex::default(),
            no_resume: Mutex::default(),
        })
    }

    pub fn backend(self: &Arc<Self>) -> Box<dyn Backend> {
        Box::new(Installed(self.clone()))
    }

    /// Makes the agent wait at `point`: `start`, `open`, `resume`, or the name of a `pause` line.
    pub fn hold(&self, point: &str) {
        self.held.send_modify(|held| {
            held.insert(point.into());
        });
    }

    pub fn release(&self, point: &str) {
        self.held.send_modify(|held| {
            held.remove(point);
        });
    }

    /// How often the agent got to `point`, even if it still waits there.
    pub fn times_at(&self, point: &str) -> usize {
        lock(&self.reached).iter().filter(|reached| *reached == point).count()
    }

    async fn reach(&self, point: &str) {
        lock(&self.reached).push(point.into());
        let mut held = self.held.subscribe();
        // The sender is in `self`, so this only ends by the condition.
        let _ = held.wait_for(|held| !held.contains(point)).await;
    }

    pub fn sign(&self, signed_in: bool) {
        self.signed_in.store(signed_in, Ordering::SeqCst);
    }

    pub fn break_install(&self, reason: Option<&str>) {
        *lock(&self.installed) = reason.map_or(Ok(()), |reason| Err(reason.into()));
    }

    pub fn break_resume(&self, reason: Option<&str>) {
        *lock(&self.no_resume) = reason.map(Into::into);
    }

    /// Ends the agent, as a crash does.
    pub fn kill(&self) {
        lock(&self.kill).cancel();
    }

    /// The agent deletes old conversations by itself.
    pub fn forget_conversations(&self) {
        lock(&self.left).clear();
    }

    pub fn skills(&self) -> Option<PathBuf> {
        lock(&self.skills).clone()
    }

    pub fn did(&self) -> Vec<Did> {
        lock(&self.did).clone()
    }

    fn note(&self, did: Did) {
        lock(&self.did).push(did);
    }

    /// Folder and text of each message the agent received.
    pub fn prompts(&self) -> Vec<(PathBuf, String)> {
        let prompts = self.did().into_iter().filter_map(|did| match did {
            Did::Prompt { folder, text, .. } => Some((folder, text)),
            _ => None,
        });
        prompts.collect()
    }

    pub fn count(&self, matching: impl Fn(&Did) -> bool) -> usize {
        self.did().iter().filter(|did| matching(did)).count()
    }

    /// Sessions opened or resumed and not closed since.
    pub fn open_sessions(&self) -> HashSet<String> {
        let mut open = HashSet::new();
        for did in self.did() {
            match did {
                Did::New { session, .. } | Did::Resume { session, .. } => {
                    open.insert(session);
                }
                Did::Close { session } => {
                    open.remove(&session);
                }
                _ => {}
            }
        }
        open
    }
}

struct Installed(Arc<Fake>);

impl Backend for Installed {
    fn install(&self, _progress: Progress) -> BoxFuture<'static, Result<()>> {
        let installed = lock(&self.0.installed).clone();
        async move { installed.map_err(anyhow::Error::msg) }.boxed()
    }

    fn signed_in(&self) -> BoxFuture<'static, Result<bool>> {
        let signed_in = self.0.signed_in.load(Ordering::SeqCst);
        async move { Ok(signed_in) }.boxed()
    }

    fn sign_in(&self) -> BoxFuture<'static, Result<()>> {
        let fake = self.0.clone();
        async move {
            fake.reach("browser").await;
            fake.sign(true);
            fake.accepted.store(true, Ordering::SeqCst);
            Ok(())
        }
        .boxed()
    }

    fn start(&self) -> BoxFuture<'static, Result<Agent>> {
        let fake = self.0.clone();
        async move {
            fake.reach("start").await;
            fake.note(Did::Start);
            Agent::over(server::start(&fake), &adapter::Fake).await
        }
        .boxed()
    }
}
