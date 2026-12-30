//! The agents that can be connected. Each has a folder, and nothing outside it knows which one is
//! in use. A new one needs a [`Provider`] and a line in each function here.

mod claude;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Result;
use futures::future::BoxFuture;
use overworld_core::model::Provider;
use serde_json::{Value, json};

use crate::{Adapter, Agent};

/// Receives the percentage of a download.
pub type Progress = Arc<dyn Fn(u8) + Send + Sync>;

/// An agent on this machine.
pub trait Backend: Send + Sync {
    /// Installs what is missing.
    fn install(&self, progress: Progress) -> BoxFuture<'static, Result<()>>;
    fn signed_in(&self) -> BoxFuture<'static, Result<bool>>;
    /// Opens the sign-in page of the provider and waits for the user. Dropping it gives up.
    fn sign_in(&self) -> BoxFuture<'static, Result<()>>;
    fn start(&self) -> BoxFuture<'static, Result<Agent>>;
}

/// `data_dir` is where the IDE writes.
#[must_use]
pub fn backend(provider: Provider, data_dir: PathBuf) -> Box<dyn Backend> {
    match provider {
        Provider::Claude => Box::new(claude::Installation::new(data_dir)),
    }
}

#[must_use]
pub fn adapter(provider: Provider) -> &'static dyn Adapter {
    match provider {
        Provider::Claude => &claude::Claude,
    }
}

/// What the IDE's executable does when an agent starts it to ask the gate, with the arguments
/// that come after `hook`. Call it before anything else in `main`.
pub fn run_hook(args: impl IntoIterator<Item = String>) -> ExitCode {
    // The only one that asks through a process.
    claude::run_hook(args)
}

/// Metadata of the tools that the IDE offers. An agent ignores what is meant for others.
pub(crate) fn tool_hints() -> Value {
    json!({ (claude::ALWAYS_LOAD): true })
}
