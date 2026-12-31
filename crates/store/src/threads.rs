use anyhow::{Context, Result, ensure};
use overworld_core::model::{
    ProjectId, PullRequestLink, PullRequestState, Thread, ThreadId, ThreadState, Worktree,
};
use rusqlite::{OptionalExtension, Row, named_params};
use uuid::Uuid;

use crate::{Store, now, path_text};

impl Store {
    /// The threads that belong to this machine, last updated first. Without those of a removed
    /// project.
    pub fn threads(&self) -> Result<Vec<Thread>> {
        self.read_threads().context("Could not read the threads")
    }

    fn read_threads(&self) -> rusqlite::Result<Vec<Thread>> {
        let connection = self.connection();
        let mut statement = connection.prepare_cached(
            "SELECT id, project_id, parent_id, title, state, model, worktree_path,
                    worktree_branch, worktree_base, updated_at, usage, pull_request_url,
                    pull_request_state, closed
             FROM threads
             WHERE machine_id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM project_paths
                 WHERE project_paths.project_id = threads.project_id
                     AND project_paths.machine_id = threads.machine_id
                     AND removed)
             ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = statement.query_map([self.machine.as_bytes()], read)?;
        rows.collect()
    }

    /// Saves the thread. A new one belongs to this machine; an existing one
    /// keeps its owner.
    pub fn save_thread(&self, thread: &Thread) -> Result<()> {
        self.write_thread(thread)
            .with_context(|| format!("Could not save the thread {}", thread.title))
    }

    fn write_thread(&self, thread: &Thread) -> Result<()> {
        let worktree = thread.worktree.as_ref();
        let pull_request = thread.pull_request.as_ref();
        self.connection()
            .prepare_cached(
                "INSERT INTO threads (id, project_id, machine_id, parent_id, title, state, model,
                     worktree_path, worktree_branch, worktree_base, usage, pull_request_url,
                     pull_request_state, closed, updated_at, changed_at)
                 VALUES (:id, :project, :machine, :parent, :title, :state, :model,
                     :path, :branch, :base, :usage, :pr_url, :pr_state, :closed, :updated_at, :now)
                 ON CONFLICT (id) DO UPDATE SET
                     project_id = excluded.project_id,
                     parent_id = excluded.parent_id,
                     title = excluded.title,
                     state = excluded.state,
                     model = excluded.model,
                     worktree_path = excluded.worktree_path,
                     worktree_branch = excluded.worktree_branch,
                     worktree_base = excluded.worktree_base,
                     usage = excluded.usage,
                     pull_request_url = excluded.pull_request_url,
                     pull_request_state = excluded.pull_request_state,
                     closed = excluded.closed,
                     updated_at = excluded.updated_at,
                     changed_at = max(excluded.changed_at, changed_at + 1)
                 WHERE (project_id, parent_id, title, state, model, worktree_path,
                        worktree_branch, worktree_base, usage, pull_request_url,
                        pull_request_state, closed, updated_at)
                     IS NOT (excluded.project_id, excluded.parent_id, excluded.title,
                        excluded.state, excluded.model, excluded.worktree_path,
                        excluded.worktree_branch, excluded.worktree_base, excluded.usage,
                        excluded.pull_request_url, excluded.pull_request_state, excluded.closed,
                        excluded.updated_at)",
            )?
            .execute(named_params! {
                ":id": thread.id.0.as_bytes(),
                ":project": thread.project.0.as_bytes(),
                ":machine": self.machine.as_bytes(),
                ":parent": thread.parent.as_ref().map(|parent| parent.0.as_bytes()),
                ":title": thread.title,
                ":state": serde_json::to_string(&thread.state)?,
                ":model": thread.model,
                ":path": worktree.map(|worktree| path_text(&worktree.path)).transpose()?,
                ":branch": worktree.map(|worktree| &worktree.branch),
                ":base": worktree.map(|worktree| &worktree.base),
                ":usage": thread.usage.as_ref().map(serde_json::to_string).transpose()?,
                ":pr_url": pull_request.map(|link| &link.url),
                ":pr_state": pull_request.map(|link| serde_json::to_string(&link.state)).transpose()?,
                ":closed": thread.closed,
                ":updated_at": thread.updated_at,
                ":now": now(),
            })?;
        Ok(())
    }

    /// Deletes the thread and its messages. Its children stay, without a parent.
    pub fn delete_thread(&self, thread: ThreadId) -> Result<()> {
        let delete = || {
            let mut connection = self.connection();
            let transaction = connection.transaction()?;
            let id = thread.0.as_bytes();
            transaction.execute("DELETE FROM messages WHERE thread_id = ?1", [id])?;
            transaction.execute(
                "UPDATE threads SET parent_id = NULL, changed_at = max(?2, changed_at + 1)
                 WHERE parent_id = ?1",
                (id, now()),
            )?;
            transaction.execute("DELETE FROM threads WHERE id = ?1", [id])?;
            transaction.commit()
        };
        delete().context("Could not delete the thread")
    }

    /// The agent's session for this thread, if it has one.
    pub fn session(&self, thread: ThreadId) -> Result<Option<String>> {
        let find = || {
            self.connection()
                .prepare_cached("SELECT session FROM threads WHERE id = ?1")?
                .query_row([thread.0.as_bytes()], |row| row.get(0))
                .optional()
        };
        let session = find().context("Could not read the session of the thread")?;
        Ok(session.flatten())
    }

    pub fn set_session(&self, thread: ThreadId, session: Option<&str>) -> Result<()> {
        let update = || {
            // Always writes the row, to tell an unknown thread from an unchanged one.
            self.connection()
                .prepare_cached(
                    "UPDATE threads SET
                         session = ?2,
                         changed_at = iif(session IS ?2, changed_at, max(?3, changed_at + 1))
                     WHERE id = ?1",
                )?
                .execute((thread.0.as_bytes(), session, now()))
        };
        let found = update().context("Could not save the session of the thread")?;
        ensure!(found == 1, "The thread of the session does not exist.");
        Ok(())
    }

    /// Whether the user picked the model of this thread. See [`Store::set_model_picked`].
    pub fn model_picked(&self, thread: ThreadId) -> Result<bool> {
        let find = || {
            self.connection()
                .prepare_cached("SELECT model_picked FROM threads WHERE id = ?1")?
                .query_row([thread.0.as_bytes()], |row| row.get(0))
                .optional()
        };
        let picked = find().context("Could not read where the model of the thread came from")?;
        Ok(picked.unwrap_or_default())
    }

    /// Records that the user picked the model of this thread. Saving the thread keeps it.
    pub fn set_model_picked(&self, thread: ThreadId) -> Result<()> {
        self.connection()
            .prepare_cached(
                "UPDATE threads SET model_picked = 1, changed_at = max(?2, changed_at + 1)
                 WHERE id = ?1 AND NOT model_picked",
            )
            .and_then(|mut update| update.execute((thread.0.as_bytes(), now())))
            .context("Could not save where the model of the thread came from")?;
        Ok(())
    }
}

fn read(row: &Row) -> rusqlite::Result<Thread> {
    let parent: Option<[u8; 16]> = row.get("parent_id")?;
    let path: Option<String> = row.get("worktree_path")?;
    let worktree = match path {
        Some(path) => Some(Worktree {
            path: path.into(),
            branch: row.get("worktree_branch")?,
            base: row.get("worktree_base")?,
        }),
        None => None,
    };
    let state: String = row.get("state")?;
    let usage: Option<String> = row.get("usage")?;
    let url: Option<String> = row.get("pull_request_url")?;
    let pr_state: Option<String> = row.get("pull_request_state")?;
    let pull_request = url.zip(pr_state).map(|(url, state)| PullRequestLink {
        url,
        // The site is asked again, so an unknown state only waits for it.
        state: serde_json::from_str(&state).unwrap_or(PullRequestState::Open),
    });
    Ok(Thread {
        id: ThreadId(Uuid::from_bytes(row.get("id")?)),
        project: ProjectId(Uuid::from_bytes(row.get("project_id")?)),
        parent: parent.map(|parent| ThreadId(Uuid::from_bytes(parent))),
        title: row.get("title")?,
        // Both describe the moment, so losing one from a newer version is fine,
        // even when the thread is saved again.
        state: serde_json::from_str(&state).unwrap_or(ThreadState::Idle),
        usage: usage.and_then(|usage| serde_json::from_str(&usage).ok()),
        model: row.get("model")?,
        worktree,
        updated_at: row.get("updated_at")?,
        pull_request,
        closed: row.get("closed")?,
    })
}
