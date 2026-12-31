//! The end of a thread: following its pull request, closing, reopening and deleting it.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use overworld_core::engine::Event;
use overworld_core::model::{PullRequestLink, PullRequestState, ThreadId, Worktree};
use overworld_git::{Repo, pull_request_state};

use crate::core::{Core, blocking, lock};
use crate::slot::Slot;

/// How often open pull requests are looked at.
const FOLLOW_EVERY: Duration = Duration::from_secs(5 * 60);

impl Core {
    /// Looks at the open pull requests now and then, while the IDE runs.
    pub fn follow_pull_requests(self: &Arc<Self>) {
        let core = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(FOLLOW_EVERY).await;
                if core.is_quitting() {
                    return;
                }
                for slot in core.all_slots() {
                    core.look_at_pull_request(&slot).await;
                }
            }
        });
    }

    /// Asks the site whether the thread's pull request is still open. Failures are quiet: the
    /// network comes and goes, and the next look tries again.
    pub async fn look_at_pull_request(self: &Arc<Self>, slot: &Arc<Slot>) {
        let thread = slot.thread();
        let Some(PullRequestLink { url, state: PullRequestState::Open }) = thread.pull_request else {
            return;
        };
        if thread.closed {
            return;
        }
        let asked = url.clone();
        let Ok(state) = blocking(move || pull_request_state(&asked)).await else {
            return;
        };
        if state == PullRequestState::Open {
            return;
        }
        slot.change(self, |thread| thread.pull_request = Some(PullRequestLink { url, state }));
        slot.notice(
            self,
            match state {
                PullRequestState::Merged => "The pull request was merged. The thread can be closed.",
                _ => "The pull request was closed without merging.",
            },
        );
    }

    pub async fn close_thread(self: &Arc<Self>, thread: ThreadId, discard: bool) -> Result<()> {
        let slot = self.slot(thread)?;
        refuse_while_working(&slot)?;
        if let Some(worktree) = slot.worktree() {
            let merged = slot
                .thread()
                .pull_request
                .is_some_and(|link| link.state == PullRequestState::Merged);
            // After a merge on the site, the branch only exists there. What was pushed is safe.
            let discard = discard || (merged && all_pushed(worktree.clone()).await);
            self.remove_worktree(worktree.path, discard).await?;
        }
        slot.change(self, |thread| thread.closed = true);
        Ok(())
    }

    pub fn reopen_thread(&self, thread: ThreadId) -> Result<()> {
        self.slot(thread)?.change(self, |thread| thread.closed = false);
        Ok(())
    }

    pub async fn delete_thread(self: &Arc<Self>, thread: ThreadId) -> Result<()> {
        let slot = self.slot(thread)?;
        refuse_while_working(&slot)?;
        // Only one whose folder is gone, and that git forgot, is left behind.
        if let Some(worktree) = slot.worktree().filter(|worktree| worktree.path.exists()) {
            self.remove_worktree(worktree.path, true).await?;
        }
        let mut connected = slot.work.lock().await;
        slot.disconnect(&mut connected).await;
        refuse_while_working(&slot)?;
        lock(&self.slots).remove(&thread);
        if let Err(error) = self.store.delete_thread(thread) {
            lock(&self.slots).insert(thread, slot.clone());
            return Err(error);
        }
        drop(connected);
        self.emit(Event::ThreadDeleted(thread));
        // The store already forgot the parent.
        for child in self.all_slots() {
            if child.thread().parent == Some(thread) {
                child.change(self, |child| child.parent = None);
            }
        }
        Ok(())
    }
}

fn refuse_while_working(slot: &Slot) -> Result<()> {
    if slot.is_busy() {
        bail!("The agent is still working. Wait for the turn to end, or stop it.");
    }
    Ok(())
}

/// Whether every change of the worktree is committed and on the remote.
async fn all_pushed(worktree: Worktree) -> bool {
    let status = blocking(move || Repo::open(&worktree.path)?.status(&worktree)).await;
    status.is_ok_and(|status| status.uncommitted_files == 0 && status.unpushed_commits == 0)
}
