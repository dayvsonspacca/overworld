//! Adds projects, gives them an identity that holds on every machine, and takes them off the lists.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, bail};
use overworld_core::engine::Event;
use overworld_core::model::{Project, ProjectId, ThreadState};
use overworld_git::{Repo, normalize_remote};

use crate::core::{Core, lock};
use crate::slot::Slot;

/// Keeps a project from being removed during work that is not a turn, such as a push. Taken when
/// the work is asked for, which may be long before it begins.
pub(crate) struct InUse {
    core: Arc<Core>,
    project: ProjectId,
}

impl Drop for InUse {
    fn drop(&mut self) {
        let mut in_use = lock(&self.core.in_use);
        if let Some(at) = in_use.iter().position(|project| *project == self.project) {
            in_use.swap_remove(at);
        }
    }
}

impl Core {
    pub fn using(self: &Arc<Self>, project: ProjectId) -> InUse {
        lock(&self.in_use).push(project);
        InUse {
            core: self.clone(),
            project,
        }
    }

    pub fn add_project(&self, path: &Path) -> Result<()> {
        let repo = Repo::open(path)?;
        let root = repo.root().to_owned();
        let _turn = lock(&self.projects);
        let known = self.store.projects()?;
        let id = match known.iter().find(|project| project.path == root) {
            Some(project) => project.id,
            None => self.save_project(&repo, &known)?,
        };
        if self.bring_back(id, &repo)? {
            self.tell_threads();
        }
        self.emit(Event::Projects(self.store.projects()?));
        Ok(())
    }

    /// Saves the project of a folder that is not in `known`, with the identity it had before.
    fn save_project(&self, repo: &Repo, known: &[Project]) -> Result<ProjectId> {
        let root = repo.root();
        let remote = repo.remote_url().map(|url| normalize_remote(&url));
        let same_remote = |project: &&Project| remote.is_some() && project.remote == remote;
        let other = known.iter().find(same_remote);
        // The threads point to worktrees of that folder, so it cannot just change.
        if let Some(other) = other
            && other.path.is_dir()
        {
            bail!(
                "This repository is already here, from {}.",
                other.path.display()
            );
        }
        let removed = self.store.removed_projects()?;
        let mut before = removed.iter().find(|project| project.path == root).or(other);
        if before.is_none() {
            // One whose folder is still there keeps it, with its threads, for when that folder is
            // added again.
            let mut gone = removed.iter().filter(|project| !project.path.is_dir());
            before = gone.find(same_remote);
        }
        let id = match (before, &remote) {
            (Some(before), _) => Some(before.id),
            (None, Some(remote)) => {
                let id = self.store.project_by_remote(remote)?;
                id.filter(|id| removed.iter().all(|project| project.id != *id))
            }
            (None, None) => None,
        };
        let name = root.file_name().map(|name| name.to_string_lossy());
        let project = Project {
            id: id.unwrap_or_else(ProjectId::new),
            name: name.map_or_else(|| root.display().to_string(), Into::into),
            path: root.to_owned(),
            remote,
        };
        self.store.save_project(&project)?;
        if let Some(before) = before {
            if before.path != root {
                // Works when the folder only moved. The threads that it does not save are told.
                let _ = repo.repair_worktrees();
            }
            // Those of a removed project are not there yet.
            for slot in self.all_slots() {
                if slot.project == project.id {
                    slot.forget_foreign_worktree(self, repo);
                }
            }
        }
        Ok(project.id)
    }

    /// Lists again the threads of a project that had been removed. Returns whether there were any.
    fn bring_back(&self, project: ProjectId, repo: &Repo) -> Result<bool> {
        let mut back = Vec::new();
        for thread in self.store.threads()? {
            if thread.project != project {
                continue;
            }
            let known = lock(&self.slots).get(&thread.id).cloned();
            match known {
                Some(slot) if slot.is_hidden() => back.push(slot),
                Some(_) => {}
                None => {
                    let slot = Arc::new(Slot::new(thread));
                    slot.hide(true);
                    slot.recover(self);
                    slot.forget_foreign_worktree(self, repo);
                    lock(&self.slots).insert(slot.id, slot.clone());
                    back.push(slot);
                }
            }
        }
        for slot in &back {
            slot.hide(false);
        }
        Ok(!back.is_empty())
    }

    /// Runs in line with the other commands, so that no turn begins in the middle.
    pub fn remove_project(self: &Arc<Self>, id: ProjectId) -> Result<()> {
        let _turn = lock(&self.projects);
        self.project(id)?;
        let mut slots = self.all_slots();
        slots.retain(|slot| slot.project == id);
        if let Some(busy) = slots.iter().find(|slot| slot.is_busy()) {
            let thread = busy.thread();
            let does = match thread.state {
                ThreadState::WaitingForUser => "is waiting for your answer",
                _ => "is working",
            };
            bail!(
                "The thread \"{}\" {does}. Wait for its turn to end, or stop it, and then remove \
                 the project.",
                thread.title
            );
        }
        if lock(&self.in_use).contains(&id) {
            bail!(
                "A branch or a worktree of this project is still being delivered, sent, received \
                 or removed. Wait for it to end, and then remove the project."
            );
        }
        self.store.remove_project(id)?;
        for slot in slots {
            slot.hide(true);
            // In line before any message sent after the project is back.
            let place = slot.take_place();
            tokio::spawn(async move { slot.disconnect(&mut *place.await).await });
        }
        self.tell_threads();
        self.emit(Event::Projects(self.store.projects()?));
        Ok(())
    }
}

impl Slot {
    /// The project's folder may be another one now, and a worktree only works with its own.
    fn forget_foreign_worktree(&self, core: &Core, repo: &Repo) {
        let Some(worktree) = self.worktree().filter(|worktree| worktree.path.is_dir()) else {
            return;
        };
        if Repo::open(&worktree.path).is_ok_and(|its| its.root() == repo.root()) {
            return;
        }
        self.change(core, |thread| thread.worktree = None);
        self.notice(core, format!(
            "The worktree {} belongs to a project folder that is gone. Its files are still there, \
             but the thread is back in the project folder.",
            worktree.path.display()
        ));
    }
}
