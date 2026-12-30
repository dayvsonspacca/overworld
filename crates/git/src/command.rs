//! Runs external commands without prompts, windows or inherited git state.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use anyhow::{Context, Result, anyhow, bail};

/// Variables that would point git at another repository, or change how paths
/// are read, when the IDE itself is started from a git hook or alias.
const INHERITED: [&str; 12] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

pub(crate) struct Run {
    command: Command,
    program: OsString,
    input: Option<Vec<u8>>,
}

pub(crate) struct Finished {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// A `git` command that acts on `dir`.
pub(crate) fn git(dir: &Path) -> Run {
    let mut run = Run::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        // Only skips the opportunistic index refresh, so it is safe for writes too.
        .env("GIT_OPTIONAL_LOCKS", "0");
    for name in INHERITED {
        run.command.env_remove(name);
    }
    run.args(["-c", "color.ui=false", "-C"]).arg(dir)
}

impl Run {
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        let program = program.as_ref().to_owned();
        let mut command = Command::new(&program);
        command
            .env("LC_ALL", "C")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        Self {
            command,
            program,
            input: None,
        }
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.command.arg(arg);
        self
    }

    pub fn args<A: AsRef<OsStr>>(mut self, args: impl IntoIterator<Item = A>) -> Self {
        self.command.args(args);
        self
    }

    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.command.env(name, value);
        self
    }

    pub fn input(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.input = Some(bytes.into());
        self
    }

    /// Runs to the end, whatever the exit code.
    pub fn run(mut self) -> Result<Finished> {
        self.command.stdin(if self.input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let program = self.program.to_string_lossy().into_owned();
        let mut child = self.command.spawn().map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                anyhow!("The program `{program}` is not installed or not in the PATH.")
            } else {
                anyhow!(error).context(format!("Could not run `{program}`"))
            }
        })?;
        // Fed from another thread: git may fill its output before reading it all.
        let feeder = child.stdin.take().zip(self.input).map(|(mut pipe, bytes)| {
            thread::spawn(move || {
                // Git closing the pipe early shows up in its exit code.
                let _ = pipe.write_all(&bytes);
            })
        });
        let output = child
            .wait_with_output()
            .with_context(|| format!("Could not read the output of `{program}`"))?;
        if let Some(feeder) = feeder {
            let _ = feeder.join();
        }
        Ok(Finished {
            code: output.status.code(),
            stdout: output.stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// The raw output, or an error when the command fails.
    pub fn output(self) -> Result<Vec<u8>> {
        let finished = self.run()?;
        if !finished.ok() {
            bail!(finished.explain());
        }
        Ok(finished.stdout)
    }

    /// The output as one text, without the final line break.
    pub fn text(self) -> Result<String> {
        self.output().map(|bytes| to_text(&bytes))
    }
}

impl Finished {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    pub fn text(&self) -> String {
        to_text(&self.stdout)
    }

    /// The reason of a failure, in words the user can act on.
    pub fn explain(&self) -> String {
        // Some failures, such as a refusal from a commit hook, only use stdout.
        if self.stderr.trim().is_empty() {
            explain(&self.text())
        } else {
            explain(&self.stderr)
        }
    }
}

fn to_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_owned()
}

fn explain(message: &str) -> String {
    let message = message.trim();
    let has = |needles: &[&str]| needles.iter().any(|needle| message.contains(needle));
    let hint = if has(&[
        "tell me who you are",
        "empty ident",
        "unable to auto-detect email",
    ]) {
        "Git does not know who you are. Set it with `git config --global user.name` and `git config --global user.email`."
    } else if has(&["Host key verification failed"]) {
        "This computer does not know the server of the remote yet. Connect to it once with `ssh` in a terminal to accept it."
    } else if has(&[
        "Permission denied (",
        "Authentication failed",
        "could not read Username",
        "could not read Password",
        "terminal prompts disabled",
    ]) {
        "The remote denied you access. Check the SSH key or the Git credentials of this computer."
    } else if has(&[
        "Could not resolve host",
        "Connection timed out",
        "Connection refused",
        "Network is unreachable",
        "Failed to connect",
    ]) {
        "Could not reach the remote. Check its address and your internet connection."
    } else if has(&["dubious ownership"]) {
        "This folder belongs to another user, and Git does not trust it."
    } else if has(&["index.lock"]) {
        "Another Git command is using this folder. Wait for it to finish and try again."
    } else if message.is_empty() {
        return "Git failed without saying why.".into();
    } else {
        return format!("Git refused: {message}");
    };
    format!("{hint}\n\n{message}")
}

/// Like [`git`], for commands that talk to the remote. SSH fails instead of
/// asking, unless the user chose their own SSH command.
pub(crate) fn git_network(dir: &Path) -> Result<Run> {
    let run = git(dir);
    let chosen = env::var_os("GIT_SSH_COMMAND").is_some()
        || env::var_os("GIT_SSH").is_some()
        || config(dir, "core.sshCommand")?.is_some();
    Ok(if chosen {
        run
    } else {
        run.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")
    })
}

pub(crate) fn config(dir: &Path, key: &str) -> Result<Option<String>> {
    let found = git(dir).args(["config", "--get", key]).run()?;
    Ok(found.ok().then(|| found.text()))
}

/// The object a revision points to, or `None` when it does not exist.
pub(crate) fn resolve(dir: &Path, revision: &str) -> Result<Option<String>> {
    let found = git(dir)
        .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
        .arg(revision)
        .run()?;
    Ok(found.ok().then(|| found.text()))
}

/// Stands for "nothing" where git wants a commit to compare with.
pub(crate) fn empty_tree(dir: &Path) -> Result<String> {
    git(dir)
        .args(["hash-object", "-t", "tree", "--stdin"])
        .input("")
        .text()
}

pub(crate) fn is_ancestor(dir: &Path, ancestor: &str, descendant: &str) -> Result<bool> {
    let found = git(dir)
        .args(["merge-base", "--is-ancestor", ancestor, descendant])
        .run()?;
    match found.code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!(found.explain()),
    }
}

/// Splits the output of a `-z` command.
pub(crate) fn records(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
}

#[cfg(unix)]
pub(crate) fn to_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
pub(crate) fn to_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_program_is_explained() {
        let error = Run::new("program-that-does-not-exist").run().err().unwrap();
        assert!(error.to_string().contains("is not installed"));
    }

    #[test]
    fn input_larger_than_the_pipe_does_not_deadlock() {
        let dir = tempfile::tempdir().unwrap();
        let input = "0123456789\n".repeat(100_000);
        let run = git(dir.path()).args(["stripspace"]).input(input.clone());
        assert_eq!(run.output().unwrap(), input.into_bytes());
    }

    #[test]
    fn known_failures_come_with_a_hint_and_the_original_message() {
        let text = explain("git@github.com: Permission denied (publickey).\n");
        assert!(text.contains("SSH key") && text.contains("publickey"));
        assert!(explain("fatal: something odd").contains("something odd"));
    }
}
