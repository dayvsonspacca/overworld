//! Implements [`Engine`] by composing the agent, git and store crates.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use overworld_core::engine::{Command, Engine, Event};

/// Starts the engine. `data_dir` holds everything the IDE writes. `on_event`
/// is called from background threads and must return quickly.
pub fn start(
    data_dir: PathBuf,
    on_event: impl Fn(Event) + Send + Sync + 'static,
) -> anyhow::Result<Arc<dyn Engine>> {
    std::fs::create_dir_all(&data_dir)?;
    Ok(Arc::new(Unfinished { on_event }))
}

/// The agent runs this same executable to consult the gate and to reach the
/// IDE's own tools. Must be the first thing `main` does: when it returns an
/// exit code, `main` returns it without opening a window.
#[must_use]
pub fn run_hook_if_requested() -> Option<ExitCode> {
    None
}

struct Unfinished<F> {
    on_event: F,
}

impl<F: Fn(Event) + Send + Sync> Engine for Unfinished<F> {
    fn send(&self, command: Command) {
        if command == Command::Load {
            (self.on_event)(Event::Projects(Vec::new()));
            (self.on_event)(Event::Threads(Vec::new()));
        }
    }
}
