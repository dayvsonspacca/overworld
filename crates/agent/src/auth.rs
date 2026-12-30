//! Sign-in through the agent's own CLI. The IDE never sees the credential.

use std::process::Stdio;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use tokio::process::Command;

use crate::Adapter;
use crate::process::clean_environment;

/// Whether the CLI has a usable login on this machine.
pub async fn signed_in(adapter: &Adapter) -> Result<bool> {
    /// The output also has personal data. Only this field is read, and nothing is logged.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Status {
        logged_in: bool,
    }

    let output = cli(adapter, &["auth", "status", "--json"])
        .stdout(Stdio::piped())
        .output()
        .await
        .context("Could not check the sign-in")?;
    // The exit code is not zero when signed out, so only the content tells.
    let Ok(status) = serde_json::from_slice::<Status>(&output.stdout) else {
        bail!("The agent did not say whether you are signed in.");
    };
    Ok(status.logged_in)
}

/// Opens the official sign-in page in the browser and waits for it to finish.
/// Dropping the future gives up.
pub async fn sign_in(adapter: &Adapter) -> Result<()> {
    let status = cli(adapter, &["auth", "login", "--claudeai"])
        .stdout(Stdio::null())
        .status()
        .await
        .context("Could not open the sign-in")?;
    if !status.success() {
        bail!("The sign-in was not completed. Try again.");
    }
    Ok(())
}

/// Not marked as started by the IDE: the browser may be born from here, and must survive it.
fn cli(adapter: &Adapter, args: &[&str]) -> Command {
    let mut command = Command::new(&adapter.cli);
    command
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    clean_environment(&mut command);
    #[cfg(windows)]
    command.creation_flags(crate::process::CREATE_NO_WINDOW);
    command
}
