//! Starts processes and makes sure none of them outlives the IDE.

use std::io;
use std::process::ExitStatus;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use process_wrap::tokio::{ChildWrapper, CommandWrap};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout, Command};

/// Environment variable that marks everything started by this instance of the IDE.
pub const MARKER: &str = "OVERWORLD_INSTANCE";

static INSTANCE: LazyLock<String> = LazyLock::new(|| uuid::Uuid::now_v7().to_string());
static RUNNING: Mutex<Vec<Arc<Shared>>> = Mutex::new(Vec::new());

type Shared = Mutex<Box<dyn ChildWrapper>>;

/// A process started by the IDE, together with everything it starts.
pub(crate) struct Process(Arc<Shared>);

impl Process {
    /// Spawns in a group of its own (a job on Windows), marked and without a console window.
    pub(crate) fn spawn(mut command: Command) -> io::Result<Self> {
        command.env(MARKER, INSTANCE.as_str());
        let mut command = CommandWrap::from(command);
        #[cfg(unix)]
        command.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        {
            command.wrap(process_wrap::tokio::CreationFlags(CREATE_NO_WINDOW));
            // Read by the job, which then ends its processes when its last handle closes. That is
            // what happens when the IDE dies without calling `kill_all`.
            command.wrap(process_wrap::tokio::KillOnDrop);
            command.wrap(process_wrap::tokio::JobObject);
        }
        let child = Arc::new(Mutex::new(command.spawn()?));
        lock(&RUNNING).push(child.clone());
        Ok(Self(child))
    }

    pub(crate) fn stdin(&self) -> Option<ChildStdin> {
        lock(&self.0).stdin().take()
    }

    pub(crate) fn stdout(&self) -> Option<ChildStdout> {
        lock(&self.0).stdout().take()
    }

    pub(crate) fn stderr(&self) -> Option<ChildStderr> {
        lock(&self.0).stderr().take()
    }

    pub(crate) fn exited(&self) -> Option<ExitStatus> {
        lock(&self.0).try_wait().ok().flatten()
    }

    pub(crate) fn kill(&self) {
        let _ = lock(&self.0).start_kill();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // On Windows the job is the only way to reach what the process left behind, so it stays
        // registered until `kill_all`.
        #[cfg(unix)]
        if self.exited().is_some() {
            lock(&RUNNING).retain(|child| !Arc::ptr_eq(child, &self.0));
        }
    }
}

/// Ends everything this instance of the IDE started, including what was moved to other process
/// groups or sessions. Returns when nothing is left, or after a few seconds.
pub fn kill_all() {
    for child in std::mem::take(&mut *lock(&RUNNING)) {
        let mut child = lock(&child);
        // An exited leader is skipped on Unix: its group number may already belong to others.
        if cfg!(windows) || matches!(child.try_wait(), Ok(None)) {
            let _ = child.start_kill();
        }
    }
    #[cfg(target_os = "linux")]
    marked::kill(&format!("{MARKER}={}", INSTANCE.as_str()));
}

/// Leaves out what belongs to an agent session the IDE itself may have been started from.
/// Without this, the agent would believe it is a child of that session.
pub(crate) fn clean_environment(command: &mut Command) {
    // How the user chose to reach the provider, not session state.
    const KEEP: [&str; 6] = [
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_SKIP_BEDROCK_AUTH",
        "CLAUDE_CODE_SKIP_VERTEX_AUTH",
    ];
    let nested = std::env::var_os("CLAUDECODE").is_some();
    for (name, _) in std::env::vars_os() {
        let Some(name) = name.to_str() else { continue };
        let session = matches!(
            name,
            "CLAUDECODE"
                | "CLAUDE_CODE_ENTRYPOINT"
                | "CLAUDE_CODE_EXECUTABLE"
                | "CLAUDE_PID"
                | "CLAUDE_EFFORT"
                | "AI_AGENT"
        ) || name.starts_with("CLAUDE_AGENT_SDK_")
            || (nested && name.starts_with("CLAUDE_CODE_") && !KEEP.contains(&name));
        if session {
            command.env_remove(name);
        }
    }
}

/// `CREATE_NO_WINDOW` of the Windows API.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(target_os = "linux")]
mod marked {
    use std::fs;
    use std::thread::sleep;
    use std::time::Duration;

    use rustix::process::{Pid, PidfdFlags, Signal, getpid, pidfd_open, pidfd_send_signal};

    /// Kills every process whose environment has `entry`, until two scans in a row find none.
    /// One is not enough: a process has no readable environment for an instant during `exec`.
    pub(super) fn kill(entry: &str) {
        let mut clean = 0;
        for _ in 0..200 {
            clean = if kill_once(entry) { 0 } else { clean + 1 };
            if clean == 2 {
                return;
            }
            sleep(Duration::from_millis(15));
        }
    }

    fn kill_once(entry: &str) -> bool {
        let Ok(processes) = fs::read_dir("/proc") else {
            return false;
        };
        let mut found = false;
        for process in processes.flatten() {
            let name = process.file_name();
            let Some(pid) = name.to_str().and_then(|name| name.parse().ok()) else {
                continue;
            };
            let Some(pid) = Pid::from_raw(pid).filter(|pid| *pid != getpid()) else {
                continue;
            };
            // Held before reading, so the signal cannot reach another process that got the number.
            let Ok(handle) = pidfd_open(pid, PidfdFlags::empty()) else {
                continue;
            };
            let Ok(environment) = fs::read(process.path().join("environ")) else {
                continue;
            };
            if environment
                .split(|byte| *byte == 0)
                .any(|item| item == entry.as_bytes())
            {
                found = true;
                let _ = pidfd_send_signal(&handle, Signal::KILL);
            }
        }
        found
    }
}
