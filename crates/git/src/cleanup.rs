//! Tells what a worktree still holds, and removes it.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};
use overworld_core::model::{Timestamp, Worktree};

use crate::command::{git, is_ancestor, resolve, to_path};
use crate::deliver::{MergeTree, merge_tree};
use crate::files::uncommitted;
use crate::repo::Repo;
use crate::worktree::{entries, same_path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeStatus {
    /// Never counts a `.env`.
    pub uncommitted_files: usize,
    /// Commits that are neither in a remote nor in the local default branch.
    pub unpushed_commits: usize,
    /// Whether all the work is already in the default branch.
    pub merged: bool,
    pub last_activity: Timestamp,
}

impl Repo {
    pub fn status(&self, worktree: &Worktree) -> Result<WorktreeStatus> {
        let dir = &worktree.path;
        let files = uncommitted(dir)?;
        let head = resolve(dir, "HEAD^{commit}")?;
        let (unpushed_commits, merged) = match &head {
            Some(head) => (
                self.unpushed(head)?,
                files.is_empty() && self.is_merged(&worktree.branch, head, &worktree.base)?,
            ),
            None => (0, false),
        };
        Ok(WorktreeStatus {
            uncommitted_files: files.len(),
            unpushed_commits,
            merged,
            last_activity: last_activity(dir, head.is_some(), &files)?,
        })
    }

    fn unpushed(&self, head: &str) -> Result<usize> {
        let default = format!("refs/heads/{}", self.default_branch()?);
        let mut run = git(&self.root).args(["rev-list", "--count", head, "--not", "--remotes"]);
        if resolve(&self.root, &default)?.is_some() {
            run = run.arg(default);
        }
        Ok(run.text()?.parse()?)
    }

    fn is_merged(&self, branch: &str, head: &str, base: &str) -> Result<bool> {
        if branch == self.default_branch()? {
            return Ok(false);
        }
        let new = git(&self.root)
            .args(["rev-list", "--max-count=1", head, "--not", base])
            .run()?;
        if !new.ok() || new.stdout.is_empty() {
            return Ok(false);
        }
        for target in self.mainlines()? {
            if is_ancestor(&self.root, head, &target)? {
                return Ok(true);
            }
            // Fails for unrelated histories, which are not merged either.
            if let Ok(MergeTree::Clean(tree)) = merge_tree(&self.root, &target, head)
                && resolve(&self.root, &format!("{target}^{{tree}}"))? == Some(tree)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Removes a linked worktree. Without `discard`, refuses to lose work. The
    /// branch goes too when it is merged or discarded.
    pub fn remove_worktree(&self, path: &Path, discard: bool) -> Result<()> {
        let entries = entries(&self.root)?;
        let Some(index) = entries.iter().position(|e| same_path(&e.path, path)) else {
            bail!("{} is not a worktree of this project.", path.display());
        };
        if index == 0 {
            bail!("{} is the main folder of the project.", path.display());
        }
        let entry = &entries[index];
        if let Some(reason) = &entry.locked {
            let reason = match reason.as_str() {
                "" => String::new(),
                reason => format!(" ({reason})"),
            };
            bail!(
                "The worktree {} is locked{reason}. Unlock it with `git worktree unlock` before deleting it.",
                path.display()
            );
        }

        // The folder may be gone already, leaving only the record and the branch.
        let files = if entry.path.is_dir() {
            uncommitted(&entry.path)?.len()
        } else {
            0
        };
        let merged = match &entry.head {
            Some(head) if files == 0 => {
                self.is_merged(&entry.branch, head, &self.base_of(entry)?)?
            }
            _ => false,
        };
        if !discard && !merged {
            let commits = match &entry.head {
                Some(head) => self.unpushed(head)?,
                None => 0,
            };
            if files > 0 || commits > 0 {
                bail!(
                    "The worktree {} has work that would be lost: {files} uncommitted file(s) and {commits} unpushed commit(s).",
                    path.display()
                );
            }
        }

        // Forced because of the copied `.env`. What matters was checked above.
        git(&self.root)
            .args(["worktree", "remove", "--force", "--"])
            .arg(&entry.path)
            .output()?;

        let elsewhere = entries.iter().filter(|e| e.branch == entry.branch).count() > 1;
        if (merged || discard)
            && !elsewhere
            && entry.branch != self.default_branch()?
            && self.local(&entry.branch)?.is_some()
        {
            git(&self.root)
                .args(["branch", "-D", "--", &entry.branch])
                .output()?;
        }
        Ok(())
    }
}

fn last_activity(dir: &Path, has_commit: bool, files: &[Vec<u8>]) -> Result<Timestamp> {
    let mut newest = 0;
    if has_commit {
        let seconds = git(dir)
            .args(["log", "-1", "--no-show-signature", "--format=%ct"])
            .text()?;
        newest = seconds.parse::<Timestamp>()? * 1000;
    }
    let git_dir = git(dir)
        .args(["rev-parse", "--path-format=absolute", "--git-dir"])
        .text()?;
    let git_dir = Path::new(&git_dir);
    let touched = files
        .iter()
        .map(|file| dir.join(to_path(file)))
        .chain([git_dir.join("index"), git_dir.join("logs/HEAD")])
        .filter_map(|path| fs::symlink_metadata(path).ok()?.modified().ok())
        .filter_map(|time| time.duration_since(UNIX_EPOCH).ok())
        .filter_map(|time| Timestamp::try_from(time.as_millis()).ok())
        .max();
    Ok(newest.max(touched.unwrap_or(0)))
}

/// Bytes of all the files below `path`. Links count as themselves, and what
/// cannot be read counts as nothing.
#[must_use]
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![path.to_owned()];
    while let Some(path) = pending.pop() {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            let items = fs::read_dir(&path).into_iter().flatten().flatten();
            pending.extend(items.map(|item| item.path()));
        } else {
            total += metadata.len();
        }
    }
    total
}
