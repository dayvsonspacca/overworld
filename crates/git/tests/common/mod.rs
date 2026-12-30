//! Real repositories in a temporary folder.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use overworld_git::Repo;
use tempfile::TempDir;

pub struct Sandbox {
    dir: TempDir,
}

pub fn try_git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .output()
        .unwrap()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = try_git(dir, args);
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

pub fn write(dir: &Path, path: &str, content: impl AsRef<[u8]>) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

pub fn read(dir: &Path, path: &str) -> String {
    fs::read_to_string(dir.join(path)).unwrap()
}

/// Writes a file and commits everything. Returns the commit.
pub fn commit(dir: &Path, path: &str, content: &str) -> String {
    write(dir, path, content);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", &format!("muda {path}")]);
    git(dir, &["rev-parse", "HEAD"])
}

pub fn configure(dir: &Path) {
    for (key, value) in [
        ("user.name", "Teste"),
        ("user.email", "teste@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(dir, &["config", key, value]);
    }
}

impl Sandbox {
    /// A repository called `teste avaliação` with one commit on `main`.
    pub fn new() -> Self {
        let sandbox = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        let main = sandbox.main();
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-q"]);
        configure(&main);
        commit(&main, "leia.txt", "um\ndois\ntrês\n");
        sandbox
    }

    /// The same, with a bare `origin` that has `main`.
    pub fn with_origin() -> Self {
        let sandbox = Self::new();
        git(sandbox.dir.path(), &["init", "-q", "--bare", "origem.git"]);
        let main = sandbox.main();
        git(&main, &["remote", "add", "origin", "../origem.git"]);
        git(&main, &["push", "-q", "-u", "origin", "main"]);
        sandbox
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }

    pub fn main(&self) -> PathBuf {
        self.path("teste avaliação")
    }

    pub fn origin(&self) -> PathBuf {
        self.path("origem.git")
    }

    pub fn repo(&self) -> Repo {
        Repo::open(self.main()).unwrap()
    }

    /// Another machine with the same project.
    pub fn clone(&self, name: &str) -> PathBuf {
        git(self.dir.path(), &["clone", "-q", "origem.git", name]);
        let path = self.path(name);
        configure(&path);
        path
    }
}
