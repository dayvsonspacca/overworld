//! Notes that travel with a branch, in the message of its last commit.

use std::path::Path;

use anyhow::{Context, Result};

use crate::command::{git, resolve};
use crate::deliver::commit_all;

/// Commits what is pending with `message`, or an empty commit when nothing is.
pub fn commit_note(dir: &Path, message: &str) -> Result<()> {
    if !commit_all(dir, message)? {
        git(dir)
            .args(["commit", "--quiet", "--allow-empty", "--file=-"])
            .input(message)
            .output()?;
    }
    Ok(())
}

/// The whole message of a commit.
pub fn commit_message(dir: &Path, revision: &str) -> Result<String> {
    let commit = resolve(dir, &format!("{revision}^{{commit}}"))?
        .with_context(|| format!("Commit {revision} not found."))?;
    git(dir)
        .args(["log", "-1", "--no-show-signature", "--format=%B", &commit])
        .text()
}
