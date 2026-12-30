//! Finds the commit where the work of a branch starts.

use anyhow::Result;

use crate::command::{empty_tree, git, is_ancestor, resolve};
use crate::repo::Repo;
use crate::worktree::Entry;

impl Repo {
    /// Where the branch of a worktree started, or where it last caught up with
    /// the default branch, so that a diff shows only the work of the branch.
    pub(crate) fn base_of(&self, entry: &Entry) -> Result<String> {
        let Some(head) = &entry.head else {
            // Nothing was committed yet, so everything in the folder is new.
            return empty_tree(&self.root);
        };
        let created = match entry.branch.as_str() {
            "" => None,
            branch => self.created_at(branch)?,
        };
        if let Some(mut base) = created
            && is_ancestor(&self.root, &base, head)?
        {
            for target in self.mainlines()? {
                // Sharing everything means it was merged, not that it is empty.
                if let Some(shared) = self.merge_base(head, &target)?
                    && shared != *head
                    && is_ancestor(&self.root, &base, &shared)?
                {
                    base = shared;
                }
            }
            return Ok(base);
        }
        Ok(self.fork_point(head)?.unwrap_or_else(|| head.clone()))
    }

    /// First commit of the branch according to its reflog, unless the reflog
    /// lost its beginning or the branch came from its own remote copy.
    fn created_at(&self, branch: &str) -> Result<Option<String>> {
        let log = git(&self.root)
            .args(["log", "--walk-reflogs", "--no-show-signature"])
            .args(["--format=%H %gs", &format!("refs/heads/{branch}"), "--"])
            .run()?;
        let text = log.text();
        let created = text.lines().last().and_then(|oldest| {
            let (commit, action) = oldest.split_once(' ')?;
            let source = action.strip_prefix("branch: Created from ")?;
            let source = source.strip_prefix("refs/remotes/").unwrap_or(source);
            (source != format!("origin/{branch}")).then(|| commit.to_owned())
        });
        Ok(created.filter(|_| log.ok()))
    }

    /// Last commit shared with the default branch before the two were merged.
    pub(crate) fn fork_point(&self, commit: &str) -> Result<Option<String>> {
        for target in self.mainlines()? {
            let Some(shared) = self.merge_base(commit, &target)? else {
                continue;
            };
            if shared == commit
                && let Some(before) = self.merged_onto(commit, &target)?
            {
                return self.merge_base(commit, &before);
            }
            return Ok(Some(shared));
        }
        Ok(None)
    }

    /// The commit of the default branch that received `commit` in a merge.
    fn merged_onto(&self, commit: &str, target: &str) -> Result<Option<String>> {
        let merges = git(&self.root)
            .args(["rev-list", "--merges", "--parents", "--reverse", target])
            .args(["--not", commit])
            .text()?;
        // "<merge> <first parent> <merged commit>..."
        Ok(merges.lines().find_map(|line| {
            let mut parents = line.split(' ').skip(1);
            let first = parents.next()?;
            parents
                .any(|parent| parent == commit)
                .then(|| first.to_owned())
        }))
    }

    fn merge_base(&self, a: &str, b: &str) -> Result<Option<String>> {
        let found = git(&self.root).args(["merge-base", a, b]).run()?;
        Ok(found.ok().then(|| found.text()))
    }

    /// Commits of the default branch, in the remote and here.
    pub(crate) fn mainlines(&self) -> Result<Vec<String>> {
        let default = self.default_branch()?;
        let mut commits = Vec::new();
        for prefix in ["refs/remotes/origin/", "refs/heads/"] {
            commits.extend(resolve(&self.root, &format!("{prefix}{default}"))?);
        }
        commits.dedup();
        Ok(commits)
    }
}
