//! Creates, lists and removes the worktrees of the threads.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, bail};
use overworld_core::engine::{Command, Event, UnreadableProject};
use overworld_core::model::{CleanupReason, Project, Timestamp, Worktree, WorktreeInfo};
use overworld_git::{Repo, dir_size};

use crate::core::{Core, blocking, lock, now, words};
use crate::projects::InUse;
use crate::slot::Slot;

const ABANDONED_AFTER_DAYS: i64 = 14;
const DAY: Timestamp = 24 * 60 * 60 * 1000;
/// Windows still has programs that stop at paths of 260 characters.
const MAX_NAME: usize = 32;

/// A worktree with a new branch, from the last commit of the project's folder.
pub(crate) fn create(data_dir: &Path, project: &Project, title: &str) -> Result<Worktree> {
    let repo = Repo::open(&project.path)?;
    let mut random = uuid::Uuid::new_v4().simple().to_string();
    random.truncate(4);
    let name = match slug(title) {
        name if name.is_empty() => random,
        name => format!("{name}-{random}"),
    };
    let path = folder(data_dir, project, &name);
    repo.create_worktree(&path, &format!("overworld/{name}"), &repo.head()?)
}

/// Where the worktree called `name` goes, outside the repository.
pub(crate) fn folder(data_dir: &Path, project: &Project, name: &str) -> PathBuf {
    // Two projects may have the same name.
    let id = project.id.0.simple().to_string();
    let project = format!("{}-{}", slug(&project.name), &id[id.len() - 4..]);
    data_dir.join("worktrees").join(project).join(name)
}

/// The commit that a diff of the worktree starts from. Git's own answer follows a branch that was
/// rebased, and ours is what was last delivered.
pub(crate) fn current_base(repo: &Repo, worktree: &Worktree) -> Result<String> {
    let found = repo.worktrees()?.into_iter().find(|w| w.path == worktree.path);
    match found {
        Some(found) => repo.newer(&found.base, &worktree.base),
        None => Ok(worktree.base.clone()),
    }
}

/// Files with changes in the project's own folder. Only informs, so an error counts as none.
pub(crate) fn uncommitted(folder: &Path) -> usize {
    let count = || -> Result<usize> {
        let repo = Repo::open(folder)?;
        let main = Worktree {
            path: repo.root().to_owned(),
            branch: String::new(),
            base: repo.head()?,
        };
        Ok(repo.status(&main)?.uncommitted_files)
    };
    count().unwrap_or(0)
}

/// Lower case ASCII with dashes, for branches and folders.
pub(crate) fn slug(text: &str) -> String {
    let mut slug = String::new();
    for letter in text.to_lowercase().chars() {
        let letter = match letter {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        };
        if letter.is_ascii_alphanumeric() {
            slug.push(letter);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    if slug.len() > MAX_NAME {
        slug.truncate(MAX_NAME);
        if let Some((whole, _)) = slug.rsplit_once('-') {
            slug = whole.to_owned();
        }
    }
    slug.trim_end_matches('-').to_owned()
}

impl Core {
    pub fn list_worktrees(&self) -> Result<()> {
        let (mut worktrees, mut unreadable) = (Vec::new(), Vec::new());
        for project in self.store.projects()? {
            // One project with a problem does not hide the others.
            match self.worktrees_of(&project) {
                Ok(found) => worktrees.extend(found),
                Err(error) => unreadable.push(UnreadableProject {
                    project: project.id,
                    reason: words(&error),
                }),
            }
        }
        // Measuring takes long, and a project may have been removed meanwhile.
        let _turn = lock(&self.projects);
        let listed: Vec<_> = self.store.projects()?.iter().map(|project| project.id).collect();
        worktrees.retain(|row| listed.contains(&row.project));
        unreadable.retain(|row| listed.contains(&row.project));
        self.emit(Event::Worktrees { worktrees, unreadable });
        Ok(())
    }

    fn worktrees_of(&self, project: &Project) -> Result<Vec<WorktreeInfo>> {
        let repo = Repo::open(&project.path)?;
        let mut rows = Vec::new();
        for worktree in repo.worktrees()? {
            let slot = self.slot_in(&worktree.path);
            let status = repo.status(&worktree)?;
            let last = slot.as_ref().map_or(0, |slot| slot.thread().updated_at);
            let idle_days = (now() - status.last_activity.max(last)) / DAY;
            let busy = slot.as_ref().is_some_and(|slot| slot.is_busy());
            let cleanup = if busy {
                None
            } else if status.merged {
                Some(CleanupReason::Merged)
            } else if idle_days >= ABANDONED_AFTER_DAYS {
                Some(CleanupReason::Abandoned {
                    days: idle_days.try_into().unwrap_or(u32::MAX),
                })
            } else {
                None
            };
            rows.push(WorktreeInfo {
                project: project.id,
                thread: slot.map(|slot| slot.id),
                size_bytes: dir_size(&worktree.path),
                worktree,
                uncommitted_files: status.uncommitted_files,
                unpushed_commits: status.unpushed_commits,
                cleanup,
            });
        }
        Ok(rows)
    }

    pub fn slot_in(&self, path: &Path) -> Option<Arc<Slot>> {
        let slots = self.all_slots();
        let mut slots = slots.into_iter().filter(|slot| !slot.is_hidden());
        slots.find(|slot| slot.worktree().is_some_and(|worktree| worktree.path == path))
    }

    /// `using` is what keeps the projects here until the end.
    pub async fn remove_worktrees(
        self: &Arc<Self>,
        paths: Vec<PathBuf>,
        discard: bool,
        using: Vec<InUse>,
    ) {
        let mut failures = Vec::new();
        for path in paths.clone() {
            if let Err(error) = self.remove_worktree(path, discard).await {
                failures.push(words(&error));
            }
        }
        drop(using);
        if !failures.is_empty() {
            self.emit(Event::Error {
                command: Some(Command::RemoveWorktrees {
                    paths,
                    discard_changes: discard,
                }),
                message: failures.join("\n"),
            });
        }
        self.behind(Command::ListWorktrees, Core::list_worktrees);
    }

    pub async fn remove_worktree(self: &Arc<Self>, path: PathBuf, discard: bool) -> Result<()> {
        let slot = self.slot_in(&path);
        // Kept until the end, so that no turn starts in a folder that is going away.
        let mut work = None;
        if let Some(slot) = &slot {
            // Also when the message was only asked for, and its turn did not begin yet.
            if slot.is_busy() {
                bail!("The thread \"{}\" is working in {}.", slot.thread().title, path.display());
            }
            let mut connected = slot.work.lock().await;
            // Its processes hold files open, which stops the removal on Windows.
            slot.disconnect(&mut connected).await;
            work = Some(connected);
        }
        let core = self.clone();
        let folder = path.clone();
        let project = slot.as_ref().map(|slot| slot.project);
        blocking(move || {
            // Git no longer lists one whose folder was deleted by hand.
            let repo = match project {
                Some(project) => Repo::open(core.project(project)?.path)?,
                None => core.repo_of(&folder)?,
            };
            repo.remove_worktree(&folder, discard)
        })
        .await?;
        if let Some(slot) = &slot {
            slot.change(self, |thread| thread.worktree = None);
        }
        drop(work);
        Ok(())
    }

    /// The repository of a worktree that no thread has.
    fn repo_of(&self, path: &Path) -> Result<Repo> {
        for project in self.store.projects()? {
            if let Ok(repo) = Repo::open(&project.path)
                && let Ok(worktrees) = repo.worktrees()
                && worktrees.iter().any(|worktree| worktree.path == path)
            {
                return Ok(repo);
            }
        }
        bail!("{} is not a worktree of any project here.", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_plain() {
        assert_eq!(slug("Corrigir a Validação do CEP!"), "corrigir-a-validacao-do-cep");
        assert_eq!(slug("  ../..  "), "");
        assert_eq!(slug("日本"), "");
        assert_eq!(slug("one two three four five six seven eight"), "one-two-three-four-five-six");
        assert!(slug(&"a".repeat(90)).len() <= MAX_NAME);
    }
}
