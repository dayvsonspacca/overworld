//! Receives the commands of the interface and gives each to who does it.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use overworld_agent::gate::Gate;
use overworld_agent::process;
use overworld_agent::providers::Backend;
use overworld_core::engine::{Command, Engine, Event};
use overworld_core::model::{Provider, ThreadId};
use overworld_store::Store;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

use crate::connector::Connector;
use crate::core::{Core, Emit, blocking, lock};
use crate::delivery::{Step, remote_branches};
use crate::slot::Slot;
use crate::transcript::title_of;

struct Running {
    core: Arc<Core>,
    commands: mpsc::UnboundedSender<Command>,
    runtime: Option<Runtime>,
}

pub(crate) fn start(
    data_dir: PathBuf,
    emit: Emit,
    provider: Provider,
    backend: Box<dyn Backend>,
) -> Result<Arc<dyn Engine>> {
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("Could not create the folder {}", data_dir.display()))?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        // Almost all the time is spent waiting for the agent and for git.
        .worker_threads(2)
        .thread_name("overworld-engine")
        .enable_all()
        .build()?;
    let store = Store::open(&data_dir.join("overworld.db"))?;
    let threads = store.threads()?;
    let gate = {
        let _inside = runtime.enter();
        Gate::start()?
    };
    let core = Arc::new(Core::new(data_dir, store, Connector::new(provider, backend), gate, emit)?);
    for thread in threads {
        core.add_slot(thread).recover(&core);
    }
    {
        let _inside = runtime.enter();
        core.follow_pull_requests();
        core.follow_updates();
    }

    let (commands, mut received) = mpsc::unbounded_channel::<Command>();
    let worker = core.clone();
    runtime.spawn(async move {
        // In order, so that a stop never gets ahead of the message it stops.
        while let Some(command) = received.recv().await {
            if worker.is_quitting() {
                return;
            }
            if let Err(error) = worker.run(command.clone()).await {
                worker.failed(command, &error);
            }
        }
    });
    Ok(Arc::new(Running {
        core,
        commands,
        runtime: Some(runtime),
    }))
}

impl Engine for Running {
    fn send(&self, command: Command) {
        if command == Command::Quit {
            self.core.quit();
            process::kill_all();
            for slot in self.core.all_slots() {
                slot.save_text(&self.core);
            }
            return;
        }
        // Closed only when the engine is gone.
        let _ = self.commands.send(command);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.core.quit();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Core {
    /// Returns soon: what takes long goes on by itself.
    async fn run(self: &Arc<Self>, command: Command) -> Result<()> {
        let cause = command.clone();
        match command {
            Command::Load => self.load()?,
            Command::AddProject { path } => {
                self.behind(cause, move |core| core.add_project(&path));
            },
            Command::RemoveProject { project } => self.remove_project(project)?,
            Command::NewThread { project, prompt } => {
                self.project(project)?;
                let slot = self.new_thread(project, title_of(&prompt), None)?;
                slot.send(self, prompt, Vec::new());
            }
            Command::OpenThread { thread } => {
                let slot = self.slot(thread)?;
                slot.show(self);
                let core = self.clone();
                let looked = slot.clone();
                tokio::spawn(async move { core.look_at_pull_request(&looked).await });
                let available = self.models();
                if !available.is_empty() {
                    self.emit(Event::Models { thread, available });
                }
            }
            Command::CloseThread { thread, discard_changes } => {
                self.later(cause, move |core| async move { core.close_thread(thread, discard_changes).await });
            }
            Command::ReopenThread { thread } => self.reopen_thread(thread)?,
            Command::DeleteThread { thread } => {
                self.later(cause, move |core| async move { core.delete_thread(thread).await });
            }
            Command::SendPrompt { thread, text, images } => {
                let slot = self.slot(thread)?;
                // Writing in a closed thread goes on with it.
                slot.change(self, |thread| thread.closed = false);
                slot.send(self, text, images);
            }
            Command::Cancel { thread } => self.slot(thread)?.stop(),
            Command::Retry { thread } => self.slot(thread)?.retry(self),
            // Used from the next message on.
            Command::SetModel { thread, model } => {
                let slot = self.slot(thread)?;
                self.store.set_model_picked(thread)?;
                slot.change(self, |thread| thread.model = Some(model));
            }
            Command::Answer { thread, question, answer } => {
                self.slot(thread)?.answer(self, question, answer)?;
            }

            Command::ListFiles { thread } => {
                self.on_thread(cause, thread, |core, slot| slot.list_files(core))?;
            }
            Command::ReadFile { thread, path } => self.on_thread(cause, thread, move |core, slot| {
                slot.read_file(core, path);
                Ok(())
            })?,
            Command::LoadDiff { thread } => {
                self.on_thread(cause, thread, |core, slot| {
                    slot.load_diff(core);
                    Ok(())
                })?;
            }
            Command::CommentLine { thread, path, line, text } => {
                let text = format!("In `{path}`, line {line}:\n\n{text}");
                self.slot(thread)?.send(self, text, Vec::new());
            }

            Command::ListWorktrees => self.behind(cause, Core::list_worktrees),
            Command::RemoveWorktrees { paths, discard_changes } => {
                let slots = paths.iter().filter_map(|path| self.slot_in(path));
                let using: Vec<_> = slots.map(|slot| self.using(slot.project)).collect();
                let core = self.clone();
                tokio::spawn(async move {
                    core.remove_worktrees(paths, discard_changes, using).await;
                });
            }

            Command::Deliver { thread, how, message } => {
                self.hand_off_later(thread, Step::Deliver { how, message });
            }
            Command::Push { thread } => self.hand_off_later(thread, Step::Push),
            Command::PullBranch { thread } => self.hand_off_later(thread, Step::Pull),
            Command::PushMain { thread } => self.hand_off_later(thread, Step::PushMain),
            Command::ListRemoteBranches { project } => {
                self.behind(cause, move |core| remote_branches(core, project));
            }
            Command::ContinueBranch { project, branch } => {
                let using = self.using(project);
                let core = self.clone();
                tokio::spawn(async move {
                    let result = core.continue_branch(project, branch).await;
                    drop(using);
                    if let Err(error) = result {
                        core.failed(cause, &error);
                    }
                });
            }

            Command::ChangeSettings(settings) => self.change_settings(settings)?,

            Command::SignIn(_) => self.sign_in(),
            Command::CheckAgent(_) => {
                let core = self.clone();
                tokio::spawn(async move {
                    let _ = core.prepare_agent().await;
                    core.repeat_agent_status();
                });
            }
            Command::InstallUpdate => {
                self.later(cause, |core| async move { core.install_update().await });
            }
            Command::Quit => {}
        }
        Ok(())
    }

    fn load(self: &Arc<Self>) -> Result<()> {
        self.repeat_agent_status();
        self.repeat_update_status();
        self.tell_settings();
        self.tell_threads();
        {
            let _turn = lock(&self.projects);
            // Last, because the interface shows itself when it arrives.
            self.emit(Event::Projects(self.store.projects()?));
        }
        let core = self.clone();
        tokio::spawn(async move {
            let _ = core.prepare_agent().await;
        });
        Ok(())
    }

    /// Runs what blocks without holding the next commands.
    pub fn behind(
        self: &Arc<Self>,
        cause: Command,
        work: impl FnOnce(&Core) -> Result<()> + Send + 'static,
    ) {
        let core = self.clone();
        tokio::spawn(async move {
            let worker = core.clone();
            if let Err(error) = blocking(move || work(&worker)).await {
                core.failed(cause, &error);
            }
        });
    }

    /// Like [`Core::behind`], for work that waits instead of blocking.
    fn later<F>(self: &Arc<Self>, cause: Command, work: impl FnOnce(Arc<Core>) -> F + Send + 'static)
    where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let core = self.clone();
        tokio::spawn(async move {
            if let Err(error) = work(core.clone()).await {
                core.failed(cause, &error);
            }
        });
    }

    fn on_thread(
        self: &Arc<Self>,
        cause: Command,
        thread: ThreadId,
        work: impl FnOnce(&Core, &Slot) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let slot = self.slot(thread)?;
        self.behind(cause, move |core| work(core, &slot));
        Ok(())
    }

    fn hand_off_later(self: &Arc<Self>, thread: ThreadId, step: Step) {
        let using = self.slot(thread).map(|slot| self.using(slot.project));
        let core = self.clone();
        tokio::spawn(async move { core.hand_off(thread, step, using.ok()).await });
    }
}
