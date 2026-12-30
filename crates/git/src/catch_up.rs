//! Goes on with a branch after it was delivered.

use std::path::Path;

use anyhow::{Result, bail};

use crate::command::git;

/// Merges `commit` into the branch checked out in `dir`. After a squash merge, this makes the
/// branch start again from what was delivered: without it, the next delivery would conflict with
/// the first one. Undone when it does not merge by itself.
pub fn catch_up(dir: &Path, commit: &str) -> Result<()> {
    let merged = git(dir)
        .args([
            "merge",
            "--quiet",
            "--no-edit",
            "--no-overwrite-ignore",
            commit,
        ])
        .run()?;
    if !merged.ok() {
        let _ = git(dir).args(["merge", "--abort"]).run();
        bail!(merged.explain());
    }
    Ok(())
}
