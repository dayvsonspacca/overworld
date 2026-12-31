#![allow(dead_code)]

use std::path::{Path, PathBuf};

use overworld_core::model::{
    Message, MessageBody, MessageId, Project, ProjectId, Thread, ThreadId, ThreadState,
};
use overworld_store::Store;
use rusqlite::Connection;
use tempfile::TempDir;

/// A database in a temporary folder.
pub struct Fixture {
    pub path: PathBuf,
    pub store: Store,
    _dir: TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overworld.db");
        let store = Store::open(&path).unwrap();
        Self {
            path,
            store,
            _dir: dir,
        }
    }

    /// Another store on the same file, as after a restart.
    pub fn reopen(&self) -> Store {
        Store::open(&self.path).unwrap()
    }

    /// Direct access, to look at or break what the store wrote.
    pub fn raw(&self) -> Connection {
        raw(&self.path)
    }

    pub fn saved_project(&self) -> Project {
        let project = project("Overworld");
        self.store.save_project(&project).unwrap();
        project
    }

    pub fn saved_thread(&self) -> Thread {
        let thread = thread(self.saved_project().id);
        self.store.save_thread(&thread).unwrap();
        thread
    }
}

pub fn raw(path: &Path) -> Connection {
    let connection = Connection::open(path).unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    connection
}

pub fn project(name: &str) -> Project {
    Project {
        id: ProjectId::new(),
        name: name.into(),
        path: PathBuf::from("/projetos").join(name),
        remote: None,
    }
}

pub fn thread(project: ProjectId) -> Thread {
    Thread {
        id: ThreadId::new(),
        project,
        parent: None,
        title: "Nova thread".into(),
        state: ThreadState::Idle,
        model: None,
        worktree: None,
        updated_at: 1_000,
        usage: None,
        pull_request: None,
        closed: false,
    }
}

pub fn message(body: MessageBody) -> Message {
    Message {
        id: MessageId::new(),
        at: 1_000,
        body,
    }
}

pub fn agent(text: &str) -> Message {
    message(MessageBody::Agent { text: text.into() })
}
