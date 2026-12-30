//! Runs a turn from the message to its end, including the move to a new worktree.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use futures::FutureExt;
use overworld_agent::{Prompt, PromptError, StopReason};
use overworld_core::engine::AgentStatus;
use overworld_core::model::{MessageBody, Worktree};

use crate::connection::Connected;
use crate::core::{Core, lock};
use crate::slot::Slot;
use crate::transcript::End;

/// Lets the refusal reach the agent before the turn is stopped.
const REFUSAL_ARRIVES: Duration = Duration::from_millis(150);
/// Past this, the agent is no longer listening, and the thread goes on without that session.
const STOPS_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 15 });

impl Slot {
    /// Shows the user's message and gives it to the agent, after what is already in line.
    pub fn send(self: &Arc<Self>, core: &Arc<Core>, text: String, images: Vec<PathBuf>) {
        let mut shown = text.clone();
        if !images.is_empty() {
            let names = images.iter().filter_map(|image| image.file_name());
            let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
            shown = format!("{shown}\n\nAttached: {}", names.join(", "));
        }
        let shown = shown.trim().to_owned();
        self.say(core, MessageBody::User { text: shown });
        self.start_turn(core, Prompt { text, images });
    }

    /// Runs a turn whose prompt is not shown.
    pub fn start_turn(self: &Arc<Self>, core: &Arc<Core>, prompt: Prompt) {
        let since = self.stops();
        *lock(&self.last_prompt) = Some(prompt.clone());
        self.begin_turn(core);
        let (core, slot) = (core.clone(), self.clone());
        // Takes its place now: tasks do not start in the order they are created.
        let mut place = Box::pin(self.work.clone().lock_owned());
        let free = (&mut place).now_or_never();
        tokio::spawn(async move {
            let connected = tokio::select! {
                biased;
                // Whatever has the thread, such as a push, may take long.
                () = slot.stopped(since) => None,
                connected = async {
                    match free {
                        Some(connected) => connected,
                        None => place.await,
                    }
                } => Some(connected),
            };
            if let Some(mut connected) = connected {
                slot.run(&core, &mut connected, prompt, since).await;
            } else {
                slot.end_turn(&core, End::Stopped);
            }
        });
    }

    pub fn retry(self: &Arc<Self>, core: &Arc<Core>) {
        if self.is_busy() {
            return;
        }
        let messages = core.check(core.store.messages(self.id)).unwrap_or_default();
        let mut answered = false;
        let mut asked = None;
        for message in messages.into_iter().rev() {
            match message.body {
                MessageBody::User { text } => {
                    asked = Some(text);
                    break;
                }
                MessageBody::Notice { .. } => {}
                _ => answered = true,
            }
        }
        let prompt = if answered {
            // The agent remembers the request and what it already did.
            text("Your last turn was interrupted. Continue from where you stopped.")
        } else {
            let last = lock(&self.last_prompt).clone();
            last.unwrap_or_else(|| text(asked.as_deref().unwrap_or("Continue.")))
        };
        self.start_turn(core, prompt);
    }

    async fn run(
        self: &Arc<Self>,
        core: &Arc<Core>,
        connected: &mut Option<Connected>,
        mut prompt: Prompt,
        since: u64,
    ) {
        let finish = |end: End| {
            self.settle(core, &end);
            self.end_turn(core, end);
        };
        loop {
            // Left by a turn that ended before it was told to stop.
            let _ = self.moving.notify.notified().now_or_never();
            {
                let mut connecting = std::pin::pin!(self.connect(core, connected));
                let result = tokio::select! {
                    result = &mut connecting => result,
                    () = self.stopped(since) => {
                        finish(End::Stopped);
                        // Ended only for the user. A session that nobody waits for closes when it
                        // opens, and would take with it the one that the next message resumes.
                        let _ = connecting.await;
                        return;
                    }
                };
                if let Err(error) = result {
                    return finish(failure(core, error).await);
                }
            }
            let Some(open) = connected else {
                return finish(End::Failed("The agent did not start.".into()));
            };
            let folder = open.folder.clone();
            let result = self.follow_turn(open, prompt, since).await;
            open.catch_up().await;
            if result == Ok(None) {
                self.abandon(connected);
            }

            let moved = self.worktree().filter(|worktree| worktree.path != folder);
            let stopped = self.stops() != since;
            if let Some(worktree) = &moved {
                self.settle(core, &End::Moved);
                // The next message goes to the worktree even if this one stopped here.
                self.disconnect(connected).await;
                lock(&self.moving.taken).clear();
                if !stopped && !core.is_quitting() {
                    prompt = text(&moved_words(worktree));
                    continue;
                }
            }
            let end = match result {
                _ if stopped => End::Stopped,
                Ok(Some(StopReason::EndTurn)) => End::Finished,
                Ok(Some(StopReason::Cancelled) | None) => End::Stopped,
                Ok(Some(StopReason::Other(reason))) => End::Failed(reason),
                Err(error) => failure(core, error).await,
            };
            return finish(end);
        }
    }

    /// Waits for the end of the turn, stopping it if the user asks or if the thread moves. `None`
    /// when the agent does not stop.
    async fn follow_turn(
        &self,
        open: &Connected,
        prompt: Prompt,
        since: u64,
    ) -> Result<Option<StopReason>, PromptError> {
        let mut turn = std::pin::pin!(open.session.prompt(prompt));
        tokio::select! {
            // The turn begins first, or a stop that is already there would not reach it.
            biased;
            result = &mut turn => return result.map(Some),
            () = self.stopped(since) => {}
            () = self.moving.notify.notified() => {
                // Unless the turn ends by itself.
                if let Ok(result) = tokio::time::timeout(REFUSAL_ARRIVES, &mut turn).await {
                    return result.map(Some);
                }
            }
        }
        open.session.cancel().await;
        match tokio::time::timeout(STOPS_WITHIN, turn).await {
            Ok(result) => result.map(Some),
            Err(_) => Ok(None),
        }
    }
}

pub(crate) fn text(text: &str) -> Prompt {
    Prompt {
        text: text.into(),
        images: Vec::new(),
    }
}

async fn failure(core: &Core, error: PromptError) -> End {
    match error {
        PromptError::SignedOut => {
            core.claude.refused.store(true, Ordering::SeqCst);
            core.retire_agent().await;
            core.set_agent_status(AgentStatus::SignedOut);
            End::Failed("Sign in to Claude to go on.".into())
        }
        PromptError::Failed(reason) => End::Failed(reason),
    }
}

fn moved_words(worktree: &Worktree) -> String {
    format!(
        "[Message from Overworld, the IDE. The user does not see it.]\n\
         This conversation now runs in its own git worktree, and the project's main folder stays \
         as it is.\n\
         Current folder: {}\nBranch: {}\n\
         It has the same files at the same relative paths, from the last commit of the main \
         folder. Absolute paths you used before point to the main folder: do not write to them.\n\
         The change you were about to make was not applied. Make it here and go on with what the \
         user asked, without commenting on this move.",
        worktree.path.display(),
        worktree.branch
    )
}
