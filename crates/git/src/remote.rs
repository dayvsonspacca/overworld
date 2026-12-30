//! Exchanges branches with `origin`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::command::{git, git_network, is_ancestor, records, resolve, to_path};
use crate::deliver::unmerged;
use crate::files::{is_env, uncommitted};
use crate::repo::{Repo, current_branch, origin_url};
use crate::worktree::fetch_branch;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushOutcome {
    Pushed,
    UpToDate,
    /// The remote has commits that this machine does not.
    Diverged,
    /// Refused for another reason, explained to the user.
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullOutcome {
    UpToDate,
    Merged,
    /// The merge was undone.
    Conflict {
        files: Vec<String>,
    },
}

/// Sends a branch to `origin`, never replacing what is there nor sending a `.env`.
pub fn push(dir: &Path, branch: &str) -> Result<PushOutcome> {
    let name = format!("refs/heads/{branch}");
    if resolve(dir, &name)?.is_none() {
        bail!("The branch {branch} does not exist on this computer.");
    }
    if origin_url(dir)?.is_none() {
        return Ok(PushOutcome::Rejected(
            "The project has no remote called origin.".into(),
        ));
    }
    let env = unpushed_env(dir, &name)?;
    if !env.is_empty() {
        return Ok(PushOutcome::Rejected(format!(
            "The `.env` file is never sent, because each computer has its own, and the commits to push have one: {}. Remove it from every commit that has it, because deleting it in a new commit is not enough, and push again.",
            env.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    let pushed = git_network(dir)?
        .args(["push", "--porcelain", "--no-force", "--set-upstream"])
        // The commits of a submodule were not checked for a `.env`.
        .arg("--no-recurse-submodules")
        .args(["--", "origin", &format!("{name}:{name}")])
        .run()?;
    let outcome = parse_push(&pushed.text(), &name);
    Ok(match outcome {
        Some(PushOutcome::Rejected(reason)) => {
            PushOutcome::Rejected(with_remote_words(&reason, &pushed.stderr))
        }
        Some(outcome) if pushed.ok() || outcome == PushOutcome::Diverged => outcome,
        _ => PushOutcome::Rejected(pushed.explain()),
    })
}

/// Every `.env` that a commit no remote has yet adds or changes, even if a later one removes it.
fn unpushed_env(dir: &Path, name: &str) -> Result<BTreeSet<String>> {
    // `-c` lists, of a merge, only what differs from all its parents: what it brings from the
    // remote is left out, and what was slipped into the merge itself is not. The user's settings
    // can hide the files of the first commit, hence `--root`.
    let changed = git(dir)
        .args(["log", "--format=", "--raw", "--no-abbrev", "-z", "-c"])
        .args(["--root", "--diff-filter=d", "--no-renames"])
        .args(["--no-ext-diff", "--no-relative", "--no-show-signature"])
        .args([name, "--not", "--remotes", "--"])
        .output()?;
    let mut found = BTreeSet::new();
    let mut changed = records(&changed);
    while let (Some(change), Some(path)) = (changed.next(), changed.next()) {
        if is_env(path) && !remote_has_env(dir, &new_object(change)?)? {
            found.insert(String::from_utf8_lossy(path).into_owned());
        }
    }
    Ok(found)
}

/// Reads `:<modes> <objects> <status>`. There is one colon for each parent, and the new version
/// comes after those of the parents.
fn new_object(change: &[u8]) -> Result<String> {
    let change = String::from_utf8_lossy(change);
    let fields = change.trim_start_matches(':');
    let parents = change.len() - fields.len();
    let object = fields.split(' ').nth(2 * parents + 1);
    Ok(object
        .context("Git returned an incomplete list of changes.")?
        .to_owned())
}

/// Whether some `.env` of a remote already had this content. A squash or a cherry-pick repeats it
/// in a new commit, which reveals nothing.
fn remote_has_env(dir: &Path, object: &str) -> Result<bool> {
    let found = git(dir)
        .args(["log", "--format=", "--name-only", "-1", "-c", "--root"])
        .args(["--full-history", "--no-show-signature"])
        .args([&format!("--find-object={object}"), "--remotes", "--"])
        .args([":(top,glob)**/.env", ":(top,glob)**/.env/**"])
        .text()?;
    Ok(!found.is_empty())
}

/// Reads the line `<flag>\t<from>:<to>\t<summary> (<reason>)` of the branch.
fn parse_push(output: &str, name: &str) -> Option<PushOutcome> {
    let refs = format!("{name}:{name}");
    output.lines().find_map(|line| {
        let mut fields = line.splitn(3, '\t');
        let flag = fields.next()?;
        if fields.next()? != refs {
            return None;
        }
        let summary = fields.next().unwrap_or_default();
        Some(match flag {
            "=" => PushOutcome::UpToDate,
            // The words "[remote rejected]" mean a decision of the server.
            "!" if summary.starts_with("[rejected]")
                && ["(fetch first)", "(non-fast-forward)"]
                    .iter()
                    .any(|reason| summary.ends_with(reason)) =>
            {
                PushOutcome::Diverged
            }
            "!" => PushOutcome::Rejected(summary.to_owned()),
            _ => PushOutcome::Pushed,
        })
    })
}

/// Servers explain a refusal, such as a protected branch, in `remote:` lines.
fn with_remote_words(reason: &str, stderr: &str) -> String {
    let words: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("remote:"))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut text = format!("The remote refused the push: {reason}");
    if !words.is_empty() {
        text = format!("{text}\n\n{}", words.join("\n"));
    }
    text
}

/// Merges the remote copy of the branch into the checkout at `dir`.
pub fn pull(dir: &Path, branch: &str) -> Result<PullOutcome> {
    if current_branch(dir)?.as_deref() != Some(branch) {
        bail!(
            "The folder {} is not on the branch {branch}.",
            dir.display()
        );
    }
    if !uncommitted(dir)?.is_empty() {
        bail!("There are uncommitted changes. Commit them before pulling.");
    }
    if resolve(dir, "MERGE_HEAD")?.is_some() {
        bail!("A merge is in progress. Finish it with a commit before pulling.");
    }
    fetch_branch(dir, branch)?;
    let remote = format!("refs/remotes/origin/{branch}");
    let theirs = resolve(dir, &remote)?
        .with_context(|| format!("The branch {branch} does not exist on the remote."))?;
    if is_ancestor(dir, &theirs, "HEAD")? {
        return Ok(PullOutcome::UpToDate);
    }
    refuse_overwrite(dir, &theirs)?;

    let merged = git(dir)
        .args(["merge", "--ff", "--no-edit", "--quiet", "--no-squash"])
        .args(["--commit", "--no-rerere-autoupdate", &remote])
        .run()?;
    if merged.ok() {
        return Ok(PullOutcome::Merged);
    }
    let files: Vec<String> = unmerged(dir)?
        .iter()
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect();
    if resolve(dir, "MERGE_HEAD")?.is_some() {
        git(dir).args(["merge", "--abort"]).output()?;
    }
    if files.is_empty() {
        bail!(merged.explain());
    }
    Ok(PullOutcome::Conflict { files })
}

/// Git replaces ignored files without a word when a merge brings a tracked one
/// with the same name. A local `.env` would be lost.
fn refuse_overwrite(dir: &Path, theirs: &str) -> Result<()> {
    let added = |range: &[&str]| -> Result<BTreeSet<Vec<u8>>> {
        let output = git(dir)
            .args(["diff", "--name-only", "--diff-filter=A", "-z"])
            .args(["--no-renames", "--no-ext-diff", "--no-relative"])
            .args(range)
            .arg("--")
            .output()?;
        Ok(records(&output).map(<[u8]>::to_vec).collect())
    };
    let since_fork = added(&[&format!("HEAD...{theirs}")])?;
    let missing_here = added(&["HEAD", theirs])?;
    let files: Vec<String> = since_fork
        .intersection(&missing_here)
        .filter(|path| fs::symlink_metadata(dir.join(to_path(path))).is_ok())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect();
    if !files.is_empty() {
        bail!(
            "The changes from the remote would overwrite files that are not in Git yet: {}. Move or delete them and try again.",
            files.join(", ")
        );
    }
    Ok(())
}

impl Repo {
    pub fn push_default_branch(&self) -> Result<PushOutcome> {
        push(&self.root, &self.default_branch()?)
    }

    /// Branches of `origin` other than the default, most recent first.
    pub fn remote_branches(&self) -> Result<Vec<String>> {
        const PREFIX: &str = "refs/remotes/origin/";
        if self.remote_url().is_none() {
            bail!("The project has no remote called origin.");
        }
        git_network(&self.root)?
            .args(["fetch", "--prune", "--no-recurse-submodules"])
            .args(["--no-write-fetch-head", "--", "origin"])
            .arg("+refs/heads/*:refs/remotes/origin/*")
            .output()?;
        let default = self.default_branch()?;
        let refs = git(&self.root)
            .args(["for-each-ref", "--sort=-committerdate"])
            .args(["--format=%(refname)", PREFIX])
            .text()?;
        Ok(refs
            .lines()
            .filter_map(|name| name.strip_prefix(PREFIX))
            .filter(|name| *name != "HEAD" && *name != default)
            .map(str::to_owned)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<PushOutcome> {
        parse_push(&format!("To /tmp/x\n{line}\nDone"), "refs/heads/a")
    }

    #[test]
    fn push_results_are_told_apart() {
        let refs = "refs/heads/a:refs/heads/a";
        let case = |flag: &str, summary: &str| parse(&format!("{flag}\t{refs}\t{summary}"));
        assert_eq!(case("*", "[new branch]"), Some(PushOutcome::Pushed));
        assert_eq!(case(" ", "123..456"), Some(PushOutcome::Pushed));
        assert_eq!(case("=", "[up to date]"), Some(PushOutcome::UpToDate));
        for reason in ["(fetch first)", "(non-fast-forward)"] {
            let summary = format!("[rejected] {reason}");
            assert_eq!(case("!", &summary), Some(PushOutcome::Diverged));
        }
        let hook = "[remote rejected] (pre-receive hook declined)";
        assert_eq!(case("!", hook), Some(PushOutcome::Rejected(hook.into())));
        assert_eq!(parse("*\trefs/heads/b:refs/heads/b\t[new branch]"), None);
    }
}
