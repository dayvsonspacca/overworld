//! The session of a thread with the agent, opened when there is something to say.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use futures::FutureExt;
use overworld_agent::gate::Ticket;
use overworld_agent::{Agent, Briefing, Guard, Opened, PromptError, Session, SessionOptions, Update, mcp};
use overworld_core::skill::SkillId;
use tokio::sync::{mpsc, oneshot};

use crate::core::{Core, blocking, lock, words};
use crate::slot::Slot;
use crate::{gatekeeper, skills};

/// Each session is a process of tens of megabytes. Past this number, the one idle for longer is
/// closed. Not sooner, because a server that the agent left running ends with its session.
const MAX_SESSIONS: usize = 6;

pub(crate) struct Connected {
    pub session: Session,
    agent: Agent,
    agent_age: usize,
    pub folder: PathBuf,
    model: Option<String>,
    /// Which version of each skill it has.
    skills: Vec<(SkillId, u32)>,
    used: Instant,
    barrier: mpsc::Sender<oneshot::Sender<()>>,
    /// Without it, the gate refuses everything.
    _ticket: Ticket,
}

impl Connected {
    /// Waits until everything the agent already said is in the conversation.
    pub async fn catch_up(&mut self) {
        let (done, caught_up) = oneshot::channel();
        if self.barrier.send(done).await.is_ok() {
            let _ = caught_up.await;
        }
        self.used = Instant::now();
    }
}

fn failed(error: &anyhow::Error) -> PromptError {
    PromptError::Failed(words(error))
}

impl Slot {
    /// Leaves in `connected` a session in the thread's folder and with its model. One that is open
    /// keeps the skills it had, unless `needs_skills`.
    pub async fn connect(
        self: &Arc<Self>,
        core: &Arc<Core>,
        connected: &mut Option<Connected>,
        needs_skills: bool,
    ) -> Result<(), PromptError> {
        self.forget_lost_worktree(core);
        let folder = self.folder(core).map_err(|error| failed(&error))?;
        let mut model = self.thread().model;
        let available = core.store.skills().map_err(|error| failed(&error))?;
        let versions: Vec<_> = available.iter().map(|skill| (skill.id, skill.version)).collect();

        if let Some(open) = connected
            && open.agent.is_alive()
            && open.agent_age == core.agent_age()
            && open.folder == folder
            && (!needs_skills || open.skills == versions)
        {
            if open.model != model
                && let Some(model) = &model
            {
                let set = open.session.set_model(model).await;
                set.map_err(|error| failed(&error))?;
                open.model = Some(model.clone());
            }
            return Ok(());
        }
        self.disconnect(connected).await;

        let agent_age = core.agent_age();
        let agent = core.agent().await?;
        core.close_idle_sessions(self).await;
        let (data_dir, thread) = (core.data_dir.clone(), self.id);
        let skills = blocking(move || skills::lay_out(&data_dir, thread, &available)).await;
        let briefing = Briefing { skills: skills.map_err(|error| failed(&error))? };
        let ticket = core.gate.register(agent.adapter(), gatekeeper::handler(core, self, folder.clone()));
        let known = core.store.session(self.id).map_err(|error| failed(&error))?;
        // The one of the settings may no longer exist, and a new thread has to work even so.
        let may_fall_back = known.is_none()
            && !core.store.model_picked(self.id).map_err(|error| failed(&error))?;
        let options = || SessionOptions {
            cwd: folder.clone(),
            model: model.clone().filter(|_| !may_fall_back),
            guard: Some(Guard::new(&core.exe, &ticket)),
            mcp_servers: vec![mcp::mcp_server(&core.exe, &ticket)],
            briefing: briefing.clone(),
        };
        let opened = match &known {
            Some(id) => match agent.resume(id, options()).await {
                // Any other failure may pass, and must not cost the conversation.
                Err(PromptError::Forgotten) => {
                    self.notice(
                        core,
                        "The agent no longer has this conversation and starts over without its context.",
                    );
                    agent.open(options()).await
                }
                opened => opened,
            },
            None => agent.open(options()).await,
        };
        let Opened { session, updates } = opened?;
        if may_fall_back
            && let Some(wanted) = &model
            && let Err(error) = session.set_model(wanted).await
        {
            // Then it says nothing about the model.
            if !agent.is_alive() {
                return Err(failed(&error));
            }
            // Before the updates of the session, which bring what the agent uses instead.
            self.change(core, |thread| {
                if thread.model == model {
                    thread.model = None;
                }
            });
            let wanted = core.model_name(wanted);
            self.notice(core, format!(
                "The default model {wanted} could not be used, so the agent chose the model of \
                 this thread."
            ));
            model = None;
        }
        core.check(core.store.set_session(self.id, Some(session.id())));
        *lock(&self.session) = Some(session.clone());

        let (barrier, waiting) = mpsc::channel(1);
        tokio::spawn(follow(core.clone(), self.clone(), updates, waiting));
        *connected = Some(Connected {
            session,
            agent,
            agent_age,
            folder,
            model,
            skills: versions,
            used: Instant::now(),
            barrier,
            _ticket: ticket,
        });
        Ok(())
    }

    /// Frees what the session uses. The conversation goes on from the same point later.
    pub async fn disconnect(&self, connected: &mut Option<Connected>) {
        if let Some(mut open) = connected.take() {
            *lock(&self.session) = None;
            open.session.close().await;
            open.catch_up().await;
        }
    }

    /// Leaves a session that stopped answering, without waiting for it.
    pub fn abandon(&self, connected: &mut Option<Connected>) {
        if let Some(open) = connected.take() {
            *lock(&self.session) = None;
            let mut closing = async move { open.session.close().await }.boxed();
            // Asked for now, before the next message resumes the same conversation.
            if (&mut closing).now_or_never().is_none() {
                tokio::spawn(closing);
            }
        }
    }

    /// The user may have deleted the folder by hand.
    fn forget_lost_worktree(&self, core: &Core) {
        if let Some(worktree) = self.worktree()
            && !worktree.path.is_dir()
        {
            self.change(core, |thread| thread.worktree = None);
            self.notice(core, format!(
                "The worktree {} no longer exists. The thread is back in the project folder.",
                worktree.path.display()
            ));
        }
    }
}

/// Puts what the agent says into the conversation, also between turns.
async fn follow(
    core: Arc<Core>,
    slot: Arc<Slot>,
    mut updates: mpsc::UnboundedReceiver<Update>,
    mut waiting: mpsc::Receiver<oneshot::Sender<()>>,
) {
    loop {
        tokio::select! {
            biased;
            update = updates.recv() => match update {
                Some(update) => slot.update(&core, update),
                None => break,
            },
            done = waiting.recv() => match done {
                // Everything that was in the channel came first.
                Some(done) => { let _ = done.send(()); }
                None => break,
            },
        }
    }
}

impl Core {
    /// Makes room for one more session.
    async fn close_idle_sessions(&self, except: &Slot) {
        let mut idle = Vec::new();
        let mut open = 0;
        for slot in self.all_slots() {
            if slot.id == except.id || lock(&slot.session).is_none() {
                continue;
            }
            open += 1;
            let used = match slot.work.try_lock() {
                Ok(connected) => connected.as_ref().map(|connected| connected.used),
                Err(_) => None,
            };
            if let Some(used) = used {
                idle.push((used, slot));
            }
        }
        idle.sort_by_key(|(used, _)| *used);
        let excess = (open + 1_usize).saturating_sub(MAX_SESSIONS);
        for (_, slot) in idle.into_iter().take(excess) {
            if let Ok(mut connected) = slot.work.try_lock() {
                slot.disconnect(&mut connected).await;
            }
        }
    }
}
