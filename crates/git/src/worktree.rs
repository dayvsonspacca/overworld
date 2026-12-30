//! Creates and lists worktrees.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, bail};
use overworld_core::model::Worktree;

use crate::command::{git, git_network, is_ancestor, records, resolve, to_path};
use crate::repo::Repo;

/// Creation checks that names are free and undoes itself on failure. A second
/// one with the same names at the same time would undo the work of the first.
static CREATING: Mutex<()> = Mutex::new(());

fn creating() -> MutexGuard<'static, ()> {
    CREATING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One item of `git worktree list`. The first one is the main checkout.
#[derive(Clone, Debug, Default)]
pub(crate) struct Entry {
    pub path: PathBuf,
    /// `None` for a branch without commits.
    pub head: Option<String>,
    /// Empty when detached.
    pub branch: String,
    pub bare: bool,
    /// The reason, which may be empty.
    pub locked: Option<String>,
}

pub(crate) fn entries(dir: &Path) -> Result<Vec<Entry>> {
    let output = git(dir)
        .args(["worktree", "list", "--porcelain", "-z"])
        .output()?;
    let mut entries: Vec<Entry> = Vec::new();
    for record in records(&output) {
        let space = record.iter().position(|byte| *byte == b' ');
        let (name, value) = match space {
            Some(at) => (&record[..at], &record[at + 1..]),
            None => (record, &b""[..]),
        };
        if name == b"worktree" {
            entries.push(Entry {
                path: to_path(value),
                ..Entry::default()
            });
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        let text = String::from_utf8_lossy(value);
        match name {
            b"HEAD" if text.bytes().any(|byte| byte != b'0') => {
                entry.head = Some(text.into_owned());
            }
            b"branch" => {
                entry.branch = text.strip_prefix("refs/heads/").unwrap_or(&text).to_owned();
            }
            b"bare" => entry.bare = true,
            b"locked" => entry.locked = Some(text.into_owned()),
            _ => {}
        }
    }
    Ok(entries)
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

impl Repo {
    /// Creates a worktree with a new branch that starts at `from`, and copies
    /// the `.env` files of the main checkout to it.
    pub fn create_worktree(&self, path: &Path, branch: &str, from: &str) -> Result<Worktree> {
        self.check_branch_name(branch)?;
        let _turn = creating();
        let path = free_path(path)?;
        self.forget_missing(&path, branch)?;
        if self.local(branch)?.is_some() {
            bail!("The branch {branch} already exists.");
        }
        let base = resolve(&self.root, &format!("{from}^{{commit}}"))?
            .with_context(|| format!("Could not find the commit {from}."))?;
        self.add_new_branch(&path, branch, &base)?;
        Ok(Worktree {
            path: self.listed_path(path)?,
            branch: branch.to_owned(),
            base,
        })
    }

    /// Brings a branch of `origin` to a worktree, to go on with work started
    /// on another machine.
    pub fn worktree_from_remote(&self, path: &Path, branch: &str) -> Result<Worktree> {
        self.check_branch_name(branch)?;
        fetch_branch(&self.root, branch)?;
        let _turn = creating();
        let path = free_path(path)?;
        self.forget_missing(&path, branch)?;
        if let Some(entry) = entries(&self.root)?.iter().find(|e| e.branch == branch) {
            bail!(
                "The branch {branch} is already open in {}.",
                entry.path.display()
            );
        }
        let remote = format!("refs/remotes/origin/{branch}");
        let tip = resolve(&self.root, &remote)?
            .with_context(|| format!("The branch {branch} does not exist on the remote."))?;

        let head = match self.local(branch)? {
            Some(local) => self.reuse_branch(&path, branch, &local, &tip)?,
            None => {
                self.add_new_branch(&path, branch, &remote)?;
                tip
            }
        };
        // Written by hand because `--track` refuses a clone of a single branch.
        for (key, value) in [
            ("remote", "origin"),
            ("merge", &format!("refs/heads/{branch}")),
        ] {
            git(&self.root)
                .args(["config", &format!("branch.{branch}.{key}"), value])
                .output()?;
        }
        Ok(Worktree {
            path: self.listed_path(path)?,
            branch: branch.to_owned(),
            base: self.fork_point(&head)?.unwrap_or(head),
        })
    }

    /// Linked worktrees, including those created outside the IDE.
    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        entries(&self.root)?
            .into_iter()
            .skip(1)
            .filter(|entry| entry.path.is_dir())
            .map(|entry| {
                Ok(Worktree {
                    base: self.base_of(&entry)?,
                    path: entry.path,
                    branch: entry.branch,
                })
            })
            .collect()
    }

    /// Makes the worktrees work again after the main checkout moved to another folder, which breaks
    /// the links from them to it.
    pub fn repair_worktrees(&self) -> Result<()> {
        git(&self.root).args(["worktree", "repair"]).output()?;
        Ok(())
    }

    pub(crate) fn local(&self, branch: &str) -> Result<Option<String>> {
        resolve(&self.root, &format!("refs/heads/{branch}"))
    }

    fn check_branch_name(&self, branch: &str) -> Result<()> {
        let full = format!("refs/heads/{branch}");
        let valid = git(&self.root)
            .args(["check-ref-format", &full])
            .run()?
            .ok();
        if !valid || branch.starts_with('-') || branch == "HEAD" {
            bail!("{branch:?} is not a valid branch name.");
        }
        Ok(())
    }

    fn add_new_branch(&self, path: &Path, branch: &str, start: &str) -> Result<()> {
        let added = git(&self.root)
            .args(["worktree", "add", "--no-track", "-b", branch, "--"])
            .arg(path)
            .arg(start)
            .output()
            .and_then(|_| self.copy_env(path));
        if added.is_err() {
            self.undo_add(path);
            let _ = git(&self.root).args(["branch", "-D", "--", branch]).run();
        }
        added.with_context(|| format!("Could not create the worktree of the branch {branch}"))
    }

    /// Opens an existing branch, moved forward to `tip` when it is behind.
    /// Returns the commit it ends at.
    fn reuse_branch(&self, path: &Path, branch: &str, local: &str, tip: &str) -> Result<String> {
        let behind = is_ancestor(&self.root, local, tip)?;
        if !behind && !is_ancestor(&self.root, tip, local)? {
            bail!(
                "The branch {branch} changed both on this computer and on the remote. Merge the two before continuing, or delete the local branch."
            );
        }
        let head = if behind { tip } else { local };
        let name = format!("refs/heads/{branch}");
        let move_to = |new: &str, old: &str| {
            git(&self.root)
                .args([
                    "update-ref",
                    "-m",
                    "overworld: fast-forward",
                    &name,
                    new,
                    old,
                ])
                .output()
        };
        move_to(head, local)?;
        let added = git(&self.root)
            .args(["worktree", "add", "--"])
            .arg(path)
            .arg(branch)
            .output()
            .and_then(|_| self.copy_env(path));
        if added.is_err() {
            self.undo_add(path);
            let _ = move_to(local, head);
        }
        added.with_context(|| format!("Could not create the worktree of the branch {branch}"))?;
        Ok(head.to_owned())
    }

    /// Drops the record of a worktree whose folder was deleted by hand, which
    /// would keep its branch and its path taken.
    fn forget_missing(&self, path: &Path, branch: &str) -> Result<()> {
        for entry in entries(&self.root)?.iter().skip(1) {
            let in_the_way = entry.branch == branch || entry.path == path;
            if in_the_way && entry.locked.is_none() && !entry.path.exists() {
                git(&self.root)
                    .args(["worktree", "remove", "--force", "--"])
                    .arg(&entry.path)
                    .output()?;
            }
        }
        Ok(())
    }

    fn undo_add(&self, path: &Path) {
        let _ = git(&self.root)
            .args(["worktree", "remove", "--force", "--"])
            .arg(path)
            .run();
    }

    /// The path as git lists it, so that it matches [`Repo::worktrees`].
    fn listed_path(&self, path: PathBuf) -> Result<PathBuf> {
        let entry = entries(&self.root)?
            .into_iter()
            .find(|entry| same_path(&entry.path, &path));
        Ok(entry.map_or(path, |entry| entry.path))
    }

    /// Copies each untracked `.env` that sits next to tracked files.
    fn copy_env(&self, worktree: &Path) -> Result<()> {
        let output = git(&self.root).args(["ls-files", "-z"]).output()?;
        let tracked: BTreeSet<PathBuf> = records(&output).map(to_path).collect();
        let folders: BTreeSet<&Path> = tracked
            .iter()
            .flat_map(|path| path.ancestors().skip(1))
            .chain([Path::new("")])
            .collect();
        let root = fs::canonicalize(worktree)?;
        for folder in folders {
            let env = folder.join(".env");
            let (from, to) = (self.root.join(&env), root.join(&env));
            if !from.is_file() || tracked.contains(&env) || fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            // The branch may lack the folder, or have a link out of the
            // worktree in its place.
            let target = fs::canonicalize(root.join(folder));
            if target.is_ok_and(|target| target.starts_with(&root)) {
                fs::copy(&from, &to)
                    .with_context(|| format!("Could not copy {}", from.display()))?;
            }
        }
        Ok(())
    }
}

fn free_path(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path).context("Invalid folder path")?;
    let free = match fs::read_dir(&path) {
        Ok(mut items) => items.next().is_none(),
        Err(_) => fs::symlink_metadata(&path).is_err(),
    };
    if !free {
        bail!("The folder {} already exists.", path.display());
    }
    Ok(path)
}

/// Updates the remote copy of one branch.
pub(crate) fn fetch_branch(dir: &Path, branch: &str) -> Result<()> {
    if crate::repo::origin_url(dir)?.is_none() {
        bail!("The project has no remote called origin.");
    }
    let fetched = git_network(dir)?
        .args(["fetch", "--no-recurse-submodules", "--no-write-fetch-head"])
        .args(["--", "origin"])
        .arg(format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"))
        .run()?;
    if fetched.stderr.contains("couldn't find remote ref") {
        bail!("The branch {branch} does not exist on the remote.");
    }
    if !fetched.ok() {
        bail!(fetched.explain());
    }
    Ok(())
}
