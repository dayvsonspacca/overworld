//! Real repositories in a temporary folder, standing for one or more computers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tempfile::TempDir;

use super::fake::Fake;
use super::ide::Ide;

pub struct World {
    dir: TempDir,
    pub claude: Arc<Fake>,
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {error}");
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

pub fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

pub fn read(dir: &Path, path: &str) -> String {
    fs::read_to_string(dir.join(path)).unwrap()
}

/// Writes a file and commits everything.
pub fn commit(dir: &Path, path: &str, content: &str) {
    write(dir, path, content);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", &format!("change {path}")]);
}

fn configure(dir: &Path) {
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(dir, &["config", key, value]);
    }
}

impl World {
    /// A repository called `shop`, with one commit on `main` that is also in its `origin`.
    pub fn new() -> Self {
        let world = Self {
            dir: tempfile::tempdir().unwrap(),
            claude: Fake::new(),
        };
        git(world.dir.path(), &["init", "-q", "--bare", "origin.git"]);
        let main = world.repository("shop");
        let origin = world.path("origin.git");
        git(&main, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(&main, &["push", "-q", "-u", "origin", "main"]);
        world
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }

    pub fn main(&self) -> PathBuf {
        self.path("shop")
    }

    /// Another repository, without a remote.
    pub fn repository(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q"]);
        configure(&path);
        write(&path, ".gitignore", ".env\n");
        write(&path, ".env", "SECRET=1\n");
        commit(&path, "app.txt", "one\ntwo\nthree\n");
        path
    }

    /// The same project somewhere else.
    pub fn clone(&self, name: &str) -> PathBuf {
        let (origin, path) = (self.path("origin.git"), self.path(name));
        git(&origin, &["clone", "-q", origin.to_str().unwrap(), path.to_str().unwrap()]);
        configure(&path);
        path
    }

    /// Opens the IDE of this computer, with what it knew the last time.
    pub fn open(&self) -> Ide {
        Ide::start(&self.path("data"), &self.claude)
    }

    /// Opens the IDE and adds `shop` to it.
    pub fn ide(&self) -> Ide {
        let mut ide = self.open();
        ide.add_project(&self.main());
        ide
    }
}
