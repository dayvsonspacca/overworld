//! Hands the work of a thread over: commit, merge, pull request and the other machine.

use std::sync::Arc;

use anyhow::{Result, anyhow};
use overworld_core::engine::{Event, HandoffError, HandoffErrorKind};
use overworld_core::model::{
    Delivery, ProjectId, PullRequestLink, PullRequestState, Thread, ThreadId, ThreadState,
    Worktree,
};
use overworld_git::{
    MergeOutcome, PullOutcome, PullRequest, PushOutcome, Repo, catch_up, commit_all,
    commit_message, commit_note, diff, open_pull_request, pull, push,
};

use crate::core::{Core, blocking, lock, now, words};
use crate::projects::InUse;
use crate::slot::Slot;
use crate::{note, turn, worktrees};

type Handoff = Result<String, Problem>;

pub(crate) struct Problem(HandoffErrorKind, String);

impl From<anyhow::Error> for Problem {
    fn from(error: anyhow::Error) -> Self {
        Self(HandoffErrorKind::Other, words(&error))
    }
}

fn other<T>(message: impl Into<String>) -> Result<T, Problem> {
    Err(Problem(HandoffErrorKind::Other, message.into()))
}

/// What the interface can ask of the work of a thread.
pub(crate) enum Step {
    Deliver { how: Delivery, message: String },
    Push,
    Pull,
    PushMain,
}

impl Core {
    /// `using` is what keeps the project here until the end.
    pub async fn hand_off(self: &Arc<Self>, thread: ThreadId, step: Step, using: Option<InUse>) {
        let delivers = matches!(step, Step::Deliver { .. });
        let result = self.run_step(thread, step).await;
        drop(using);
        let result = result.map_err(|Problem(kind, message)| HandoffError { kind, message });
        self.emit(if delivers {
            Event::Delivered { thread, result }
        } else {
            Event::Pushed { thread, result }
        });
    }

    async fn run_step(self: &Arc<Self>, thread: ThreadId, step: Step) -> Handoff {
        let slot = self.slot(thread)?;
        let (core, here) = (self.clone(), slot.clone());
        if matches!(step, Step::PushMain) {
            // Touches nothing that the agent is using.
            return flat(blocking(move || Ok(push_main(&core, &here))).await);
        }
        // Also when the message was only asked for, and its turn did not begin yet.
        if slot.is_busy() {
            return other("The agent is still working. Wait for the turn to end, or stop it.");
        }
        let _work = slot.work.lock().await;
        flat(blocking(move || Ok(on_worktree(&core, &here, step))).await)
    }

    /// Creates a thread that goes on from a branch of the remote.
    pub async fn continue_branch(self: &Arc<Self>, project: ProjectId, branch: String) -> Result<()> {
        let core = self.clone();
        let name = branch.clone();
        // First what can fail, so that no empty thread is left behind.
        let (worktree, message) = blocking(move || {
            let project = core.project(project)?;
            let slug = worktrees::slug(&name);
            let mut id = uuid::Uuid::new_v4().simple().to_string();
            id.truncate(4);
            let path = worktrees::folder(&core.data_dir, &project, &format!("{slug}-{id}"));
            let worktree = Repo::open(&project.path)?.worktree_from_remote(&path, &name)?;
            let message = commit_message(&worktree.path, "HEAD")?;
            Ok((worktree, message))
        })
        .await?;

        let (title, summary) = match note::read(&message) {
            Some((title, summary)) => (title, Some(summary)),
            None => (String::new(), None),
        };
        let slot = self.new_thread(
            project,
            if title.is_empty() { branch.clone() } else { title },
            Some(worktree.clone()),
        )?;
        slot.notice(self, format!("Continuing from {branch}."));
        slot.start_turn(self, turn::text(&continue_words(&worktree, summary.as_deref())));
        Ok(())
    }

    /// Saves the thread before the interface hears of it.
    pub fn new_thread(
        &self,
        project: ProjectId,
        title: String,
        worktree: Option<Worktree>,
    ) -> Result<Arc<Slot>> {
        let thread = Thread {
            id: ThreadId::new(),
            project,
            parent: None,
            title,
            state: ThreadState::Working,
            model: self.default_model(),
            worktree,
            updated_at: now(),
            usage: None,
            pull_request: None,
            closed: false,
        };
        // Until it is known here, a thread of the store looks like one of a removed project.
        let _turn = lock(&self.projects);
        self.store.save_thread(&thread)?;
        let slot = self.add_slot(thread.clone());
        self.emit(Event::ThreadChanged(thread));
        Ok(slot)
    }
}

fn flat(result: Result<Handoff>) -> Handoff {
    result.unwrap_or_else(|error| Err(error.into()))
}

fn on_worktree(core: &Core, slot: &Slot, step: Step) -> Handoff {
    let Some(worktree) = slot.worktree() else {
        return other("This thread has not changed anything yet.");
    };
    if matches!(step, Step::Deliver { .. } | Step::Push) {
        let open = Repo::open(&worktree.path)?.worktrees()?;
        let open = open.into_iter().find(|open| open.path == worktree.path);
        // The work would be committed there, and the branch of the thread sent without it.
        if let Some(open) = open.filter(|open| open.branch != worktree.branch) {
            let now = if open.branch.is_empty() { "no branch" } else { &open.branch };
            return other(format!(
                "The worktree is on {now}, and not on its branch {}. Ask the agent to bring the \
                 work back to that branch.",
                worktree.branch
            ));
        }
    }
    match step {
        Step::Deliver { how, message } => {
            let repo = Repo::open(&worktree.path)?;
            if diff(&worktree.path, &worktrees::current_base(&repo, &worktree)?)?.is_empty() {
                return other("There are no changes to deliver.");
            }
            commit_all(&worktree.path, &message)?;
            match how {
                Delivery::Merge => merge(core, slot, &repo, &worktree, &message),
                Delivery::PullRequest => pull_request(core, slot, &worktree, &message),
            }
        }
        Step::Push => {
            let messages = core.store.messages(slot.id)?;
            let last = commit_message(&worktree.path, "HEAD")?;
            let text = note::write(&slot.thread(), &messages);
            let repo = Repo::open(&worktree.path)?;
            // The same note again would only add an empty commit. Git tidies the spaces of a
            // message.
            let same = last.split_whitespace().eq(text.split_whitespace());
            if repo.status(&worktree)?.uncommitted_files > 0 || !same {
                commit_note(&worktree.path, &text)?;
            }
            send(&worktree)?;
            slot.notice(core, format!("Pushed {} to the remote.", worktree.branch));
            Ok(worktree.branch)
        }
        Step::Pull => match pull(&worktree.path, &worktree.branch)? {
            PullOutcome::UpToDate | PullOutcome::Merged => Ok(worktree.branch),
            PullOutcome::Conflict { files } => Err(conflict(&worktree.branch, &files)),
        },
        Step::PushMain => push_main(core, slot),
    }
}

fn merge(core: &Core, slot: &Slot, repo: &Repo, worktree: &Worktree, message: &str) -> Handoff {
    let main = repo.default_branch()?;
    match repo.squash_merge(&worktree.branch, message)? {
        MergeOutcome::Merged { commit } => {
            // Only prepares the next delivery. This one is done.
            if catch_up(&worktree.path, &commit).is_ok() {
                slot.change(core, |thread| {
                    if let Some(worktree) = &mut thread.worktree {
                        worktree.base.clone_from(&commit);
                    }
                });
            }
            let short = commit.get(..7).unwrap_or(&commit);
            slot.notice(core, format!("Merged into {main} as {short}."));
            Ok(format!("Everything is in one commit on {main}: {short}"))
        }
        MergeOutcome::NothingToMerge => other(format!("{main} already has these changes.")),
        MergeOutcome::MainDirty => other(format!(
            "The project folder is on {main} and has uncommitted changes. Commit or discard them, \
             then deliver again."
        )),
        MergeOutcome::Conflict { files } => Err(conflict(&main, &files)),
    }
}

fn pull_request(core: &Core, slot: &Slot, worktree: &Worktree, message: &str) -> Handoff {
    send(worktree)?;
    let (title, body) = message.trim().split_once('\n').unwrap_or((message.trim(), ""));
    let opened = open_pull_request(&worktree.path, &worktree.branch, title.trim(), body.trim())?;
    Ok(match opened {
        PullRequest::Created { url } => {
            slot.notice(core, format!("Pull request opened: {url}"));
            let link = PullRequestLink { url: url.clone(), state: PullRequestState::Open };
            slot.change(core, |thread| thread.pull_request = Some(link));
            url
        }
        // The interface opens the page, where the user finishes.
        PullRequest::Compose { url } => url,
    })
}

fn push_main(core: &Core, slot: &Slot) -> Handoff {
    let repo = Repo::open(core.project(slot.project)?.path)?;
    pushed(repo.push_default_branch()?)?;
    Ok(repo.default_branch()?)
}

fn send(worktree: &Worktree) -> Result<(), Problem> {
    pushed(push(&worktree.path, &worktree.branch)?)
}

fn pushed(outcome: PushOutcome) -> Result<(), Problem> {
    match outcome {
        PushOutcome::Pushed | PushOutcome::UpToDate => Ok(()),
        PushOutcome::Diverged => Err(Problem(
            HandoffErrorKind::Diverged,
            "The remote has changes that are not on this computer. Nothing was overwritten.".into(),
        )),
        PushOutcome::Rejected(reason) => other(reason),
    }
}

fn conflict(with: &str, files: &[String]) -> Problem {
    Problem(
        HandoffErrorKind::Conflict,
        format!("Conflict with {with} in {}. Nothing was changed.", files.join(", ")),
    )
}

fn continue_words(worktree: &Worktree, summary: Option<&str>) -> String {
    let summary = match summary {
        Some(summary) => format!("The summary of where it stopped:\n<summary>\n{summary}\n</summary>"),
        None => "There is no summary: look at the last commits to see what was done.".into(),
    };
    format!(
        "[Message from Overworld, the IDE. The user does not see it.]\n\
         The user continues here the work of the branch {}, started in another conversation, maybe \
         on another computer. The current folder is a git worktree with that branch.\n\
         {summary}\n\
         Look at the branch, and tell the user in a few lines what is done and what is missing. \
         Change nothing yet. The user's language is the one of the summary or of the commits.",
        worktree.branch
    )
}

/// Lists the branches that can be continued here.
pub(crate) fn remote_branches(core: &Core, project: ProjectId) -> Result<()> {
    let repo = Repo::open(core.project(project)?.path)?;
    if repo.remote_url().is_none() {
        return Err(anyhow!("This project has no remote called origin."));
    }
    let branches = repo.remote_branches()?;
    core.emit(Event::RemoteBranches { project, branches });
    Ok(())
}
