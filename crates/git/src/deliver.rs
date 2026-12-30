//! Commits the work of a thread and merges it into the default branch.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::command::{config, empty_tree, git, is_ancestor, records, resolve, to_path};
use crate::files::{is_binary, is_env};
use crate::repo::Repo;
use crate::worktree::{Entry, entries};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeOutcome {
    Merged {
        commit: String,
    },
    /// The default branch already has everything.
    NothingToMerge,
    /// The default branch is checked out with changes to tracked files.
    MainDirty,
    Conflict {
        files: Vec<String>,
    },
}

pub(crate) enum MergeTree {
    Clean(String),
    Conflict(Vec<String>),
}

/// Merges two commits without touching any folder or branch.
pub(crate) fn merge_tree(dir: &Path, ours: &str, theirs: &str) -> Result<MergeTree> {
    let merged = git(dir)
        .args(["merge-tree", "--write-tree", "--name-only"])
        .args(["--no-messages", "-z", ours, theirs])
        .run()?;
    let mut parts = records(&merged.stdout).map(|part| String::from_utf8_lossy(part).into_owned());
    match (merged.code, parts.next()) {
        (Some(0), Some(tree)) => Ok(MergeTree::Clean(tree)),
        (Some(1), Some(_)) => Ok(MergeTree::Conflict(parts.collect())),
        _ => bail!(merged.explain()),
    }
}

/// Commits everything but `.env` files. Returns `false` when there was nothing
/// to commit.
pub fn commit_all(dir: &Path, message: &str) -> Result<bool> {
    if message.trim().is_empty() {
        bail!("Write a message for the commit.");
    }
    refuse_conflicts(dir)?;
    git(dir)
        .args(["add", "--all", "--", ":(top)"])
        .args([
            ":(top,exclude,glob)**/.env",
            ":(top,exclude,glob)**/.env/**",
        ])
        .output()?;

    // A `.env` may have been staged by hand. One that the other side of a
    // merge also has was put there by git, and is already published.
    let mut staged = staged(dir)?;
    let merging = resolve(dir, "MERGE_HEAD")?.is_some();
    let mut env = Vec::new();
    for path in staged.iter().filter(|path| is_env(path)) {
        let other_side = format!("MERGE_HEAD:{}", String::from_utf8_lossy(path));
        if !merging || resolve(dir, &other_side)?.is_none() {
            env.push(path.clone());
        }
    }
    if !env.is_empty() {
        git(dir)
            .env("GIT_LITERAL_PATHSPECS", "1")
            .args(["reset", "--quiet"])
            .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
            .input(env.join(&0))
            .output()?;
        staged.retain(|path| !env.contains(path));
    }
    if staged.is_empty() && !merging {
        return Ok(false);
    }
    git(dir)
        .args(["commit", "--quiet", "--file=-"])
        .input(message)
        .output()?;
    Ok(true)
}

fn staged(dir: &Path) -> Result<Vec<Vec<u8>>> {
    let last = match resolve(dir, "HEAD")? {
        Some(commit) => commit,
        None => empty_tree(dir)?,
    };
    let output = git(dir)
        .args(["diff", "--cached", "--name-only", "-z", "--no-renames"])
        .args(["--no-ext-diff", "--no-relative", &last, "--"])
        .output()?;
    Ok(records(&output).map(<[u8]>::to_vec).collect())
}

/// Staging a file marks its conflict as solved, so check that it really is.
fn refuse_conflicts(dir: &Path) -> Result<()> {
    let output = git(dir).args(["ls-files", "-z", "--unmerged"]).output()?;
    let mut stages: BTreeMap<&[u8], Vec<u8>> = BTreeMap::new();
    for record in records(&output) {
        // "<mode> <object> <stage>\t<path>"
        if let Some(tab) = record.iter().position(|byte| *byte == b'\t') {
            let found = stages.entry(&record[tab + 1..]).or_default();
            found.push(record[tab - 1]);
        }
    }
    let unsolved: Vec<_> = stages
        .iter()
        .filter(|(path, stages)| {
            // Both sides are there, so git merged the text and left markers.
            let both = stages.contains(&b'2') && stages.contains(&b'3');
            is_env(path) || !is_solved(&dir.join(to_path(path)), both)
        })
        .map(|(path, _)| String::from_utf8_lossy(path))
        .collect();
    if !unsolved.is_empty() {
        bail!(
            "There are still conflicts in: {}. Solve them and mark each file with `git add`.",
            unsolved.join(", ")
        );
    }
    Ok(())
}

/// Only a merged text shows by itself that somebody solved it. Of anything
/// else, git leaves one of the versions in the folder.
fn is_solved(path: &Path, has_both_sides: bool) -> bool {
    if fs::symlink_metadata(path).is_err() {
        return true;
    }
    has_both_sides
        && fs::read(path).is_ok_and(|content| {
            let mut lines = content.split(|byte| *byte == b'\n');
            !is_binary(&content) && !lines.any(|line| line.starts_with(b"<<<<<<< "))
        })
}

/// Files in conflict in a checkout.
pub(crate) fn unmerged(dir: &Path) -> Result<Vec<Vec<u8>>> {
    let output = git(dir)
        .args(["diff", "--name-only", "--diff-filter=U", "-z"])
        .args(["--no-ext-diff", "--no-relative"])
        .output()?;
    Ok(records(&output).map(<[u8]>::to_vec).collect())
}

impl Repo {
    /// Turns the branch into one commit on the local default branch. Whatever
    /// the outcome, nothing is left half done.
    pub fn squash_merge(&self, branch: &str, message: &str) -> Result<MergeOutcome> {
        if message.trim().is_empty() {
            bail!("Write a message for the commit.");
        }
        let default = self.default_branch()?;
        if branch == default {
            bail!("The branch {branch} is already the default one.");
        }
        let missing = |name: &str| format!("The branch {name} does not exist on this computer.");
        let theirs = self.local(branch)?.with_context(|| missing(branch))?;
        let ours = self.local(&default)?.with_context(|| missing(&default))?;
        if is_ancestor(&self.root, &theirs, &ours)? {
            return Ok(MergeOutcome::NothingToMerge);
        }
        let merged = merge_tree(&self.root, &ours, &theirs)?;
        if let MergeTree::Clean(tree) = &merged
            && resolve(&self.root, &format!("{ours}^{{tree}}"))?.as_ref() == Some(tree)
        {
            return Ok(MergeOutcome::NothingToMerge);
        }

        let entries = entries(&self.root)?;
        let checkout = entries
            .iter()
            .find(|entry| entry.branch == default && entry.path.is_dir());
        if let Some(entry) = checkout {
            let changes = git(&entry.path)
                .args(["status", "--porcelain=v1", "-z", "--untracked-files=no"])
                .output()?;
            if !changes.is_empty() {
                return Ok(MergeOutcome::MainDirty);
            }
        } else if self.being_rebased(&entries, &default)? {
            return Ok(MergeOutcome::MainDirty);
        }

        let tree = match merged {
            MergeTree::Clean(tree) => tree,
            MergeTree::Conflict(files) => return Ok(MergeOutcome::Conflict { files }),
        };
        let commit = self.commit_tree(&tree, &ours, message)?;
        match checkout {
            Some(entry) => fast_forward(&entry.path, &commit)?,
            None => {
                let log = format!("overworld: merge {branch}");
                git(&self.root)
                    .args(["update-ref", "-m", &log])
                    .args([&format!("refs/heads/{default}"), &commit, &ours])
                    .output()?;
            }
        }
        Ok(MergeOutcome::Merged { commit })
    }

    fn commit_tree(&self, tree: &str, parent: &str, message: &str) -> Result<String> {
        // Unlike `git commit`, this command ignores the setting.
        let sign = config(&self.root, "commit.gpgsign")?.is_some_and(|value| {
            matches!(value.to_lowercase().as_str(), "true" | "yes" | "on" | "1")
        });
        git(&self.root)
            .args(["commit-tree", "-p", parent, "-F", "-"])
            .args(sign.then_some("-S"))
            .arg(tree)
            .input(format!("{}\n", message.trim()))
            .text()
    }

    /// A rebase detaches the checkout while it works on the branch, so the
    /// list of worktrees does not show it.
    fn being_rebased(&self, entries: &[Entry], branch: &str) -> Result<bool> {
        let name = format!("refs/heads/{branch}");
        for entry in entries
            .iter()
            .filter(|e| e.branch.is_empty() && e.path.is_dir())
        {
            let git_dir = git(&entry.path)
                .args(["rev-parse", "--path-format=absolute", "--git-dir"])
                .text()?;
            for state in ["rebase-merge", "rebase-apply"] {
                let head = Path::new(&git_dir).join(state).join("head-name");
                if fs::read_to_string(head).is_ok_and(|head| head.trim() == name) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

fn fast_forward(dir: &Path, commit: &str) -> Result<()> {
    let merged = git(dir)
        .args([
            "merge",
            "--ff-only",
            "--quiet",
            "--no-overwrite-ignore",
            commit,
        ])
        .run()?;
    if merged.ok() {
        return Ok(());
    }
    // Git lists the files one per line, after a tab.
    let files: Vec<&str> = merged
        .stderr
        .lines()
        .filter_map(|line| line.strip_prefix('\t'))
        .collect();
    if merged.stderr.contains("untracked working tree files") && !files.is_empty() {
        bail!(
            "The merge would overwrite files that are not in Git yet in {}: {}. Move or delete them and try again.",
            dir.display(),
            files.join(", ")
        );
    }
    bail!(merged.explain())
}
