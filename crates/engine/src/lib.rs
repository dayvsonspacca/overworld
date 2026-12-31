//! Implements [`Engine`] by composing the agent, git and store crates.

mod commands;
mod connection;
mod connector;
mod core;
mod delivery;
mod explorer;
mod gatekeeper;
mod lifecycle;
mod note;
mod projects;
mod settings;
mod slot;
#[cfg(test)]
mod tests;
mod transcript;
mod turn;
mod updates;
mod worktrees;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use overworld_agent::{mcp, providers};
use overworld_core::engine::{Engine, Event};
use overworld_core::model::Provider;

/// Starts the engine. `data_dir` holds everything the IDE writes. `on_event`
/// is called from background threads and must return quickly.
pub fn start(
    data_dir: PathBuf,
    on_event: impl Fn(Event) + Send + Sync + 'static,
) -> anyhow::Result<Arc<dyn Engine>> {
    let provider = Provider::default();
    let backend = providers::backend(provider, data_dir.clone());
    commands::start(data_dir, Box::new(on_event), provider, backend)
}

/// The version this program was released as, like `0.0.12`. `None` for a build made from the
/// source.
#[must_use]
pub fn version() -> Option<String> {
    overworld_update::current().map(|version| version.to_string())
}

/// The agent runs this same executable to consult the gate and to reach the
/// IDE's own tools. Must be the first thing `main` does: when it returns an
/// exit code, `main` returns it without opening a window.
#[must_use]
pub fn run_hook_if_requested() -> Option<ExitCode> {
    // Not `args`, which panics when another argument is not Unicode.
    let mut args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    match args.next()?.as_str() {
        "hook" => Some(providers::run_hook(args)),
        "mcp" => Some(mcp::run_mcp(args)),
        _ => None,
    }
}
