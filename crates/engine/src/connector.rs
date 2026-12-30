//! The connection to the agent: one process for every thread, started when first needed.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use overworld_agent::providers::{Backend, Progress};
use overworld_agent::{Agent, PromptError};
use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::Provider;

use crate::core::{Core, lock, words};

pub(crate) struct Connector {
    provider: Provider,
    backend: Box<dyn Backend>,
    agent: tokio::sync::Mutex<Option<Agent>>,
    /// How many agents were retired. Sessions of an earlier one are opened again.
    retired: AtomicUsize,
    /// The provider refused a login that is still stored here, so only a new one helps.
    pub refused: AtomicBool,
    status: Mutex<Option<AgentStatus>>,
    signing_in: Mutex<Option<tokio::task::AbortHandle>>,
}

impl Connector {
    pub fn new(provider: Provider, backend: Box<dyn Backend>) -> Self {
        Self {
            provider,
            backend,
            agent: tokio::sync::Mutex::default(),
            retired: AtomicUsize::new(0),
            refused: AtomicBool::new(false),
            status: Mutex::default(),
            signing_in: Mutex::default(),
        }
    }
}

impl Core {
    pub fn set_agent_status(&self, status: AgentStatus) {
        let mut last = lock(&self.connector.status);
        if last.as_ref() != Some(&status) {
            *last = Some(status.clone());
            self.emit(Event::Agent { provider: self.connector.provider, status });
        }
    }

    /// Says again what is known about the agent, to who just arrived or asked.
    pub fn repeat_agent_status(&self) {
        let last = lock(&self.connector.status);
        if let Some(status) = last.clone() {
            self.emit(Event::Agent { provider: self.connector.provider, status });
        }
    }

    /// Installs the agent if needed and tells the interface whether it can be used.
    pub async fn prepare_agent(self: &Arc<Self>) -> Result<(), PromptError> {
        let core = Arc::downgrade(self);
        let progress: Progress = Arc::new(move |percent| {
            if let Some(core) = core.upgrade() {
                core.set_agent_status(AgentStatus::Downloading { percent });
            }
        });
        let ready = async {
            self.connector.backend.install(progress).await?;
            self.connector.backend.signed_in().await
        };
        match ready.await {
            Ok(true) => {
                self.set_agent_status(AgentStatus::Ready);
                Ok(())
            }
            Ok(false) => {
                self.set_agent_status(AgentStatus::SignedOut);
                Err(PromptError::SignedOut)
            }
            Err(error) => {
                let error = words(&error);
                self.set_agent_status(AgentStatus::Unavailable(error.clone()));
                Err(PromptError::Failed(error))
            }
        }
    }

    /// The running agent, started again if it ended.
    pub async fn agent(self: &Arc<Self>) -> Result<Agent, PromptError> {
        let mut agent = self.connector.agent.lock().await;
        if let Some(agent) = agent.as_ref().filter(|agent| agent.is_alive()) {
            return Ok(agent.clone());
        }
        self.prepare_agent().await?;
        // What starts after `Quit` killed everything would stay behind.
        if self.is_quitting() {
            return Err(PromptError::Failed("Overworld is closing.".into()));
        }
        let started = self.connector.backend.start().await;
        let started = started.map_err(|error| {
            let error = words(&error);
            self.set_agent_status(AgentStatus::Unavailable(error.clone()));
            PromptError::Failed(error)
        })?;
        Ok(agent.insert(started).clone())
    }

    /// An agent may remember that nobody was signed in, so the next message starts another. It
    /// ends with the last turn that uses it.
    pub async fn retire_agent(&self) {
        *self.connector.agent.lock().await = None;
        self.connector.retired.fetch_add(1, Ordering::SeqCst);
    }

    /// Changes when the sessions have to be opened again.
    pub fn agent_age(&self) -> usize {
        self.connector.retired.load(Ordering::SeqCst)
    }

    /// A second attempt gives up the first, whose page the user may have closed.
    pub fn sign_in(self: &Arc<Self>) {
        let core = self.clone();
        let task = tokio::spawn(async move {
            if core.connector.refused.load(Ordering::SeqCst)
                || core.prepare_agent().await == Err(PromptError::SignedOut)
            {
                if let Err(error) = core.connector.backend.sign_in().await {
                    core.failed(Command::SignIn(core.connector.provider), &error);
                    return;
                }
                core.connector.refused.store(false, Ordering::SeqCst);
                core.retire_agent().await;
                let _ = core.prepare_agent().await;
            }
            // An answer, even when nothing changed.
            core.repeat_agent_status();
        });
        if let Some(last) = lock(&self.connector.signing_in).replace(task.abort_handle()) {
            last.abort();
        }
    }
}
