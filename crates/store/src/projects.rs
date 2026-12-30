use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use overworld_core::model::{Project, ProjectId};
use rusqlite::{OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::{Store, now, path_text};

impl Store {
    /// The projects that have a folder on this machine, by name.
    pub fn projects(&self) -> Result<Vec<Project>> {
        self.listed(false)
    }

    /// Those that [`Store::remove_project`] took off the list, by name.
    pub fn removed_projects(&self) -> Result<Vec<Project>> {
        self.listed(true)
    }

    fn listed(&self, removed: bool) -> Result<Vec<Project>> {
        let mut projects = self
            .read_projects(removed)
            .context("Could not read the projects")?;
        projects.sort_by_cached_key(|project| (project.name.to_lowercase(), project.id));
        Ok(projects)
    }

    fn read_projects(&self, removed: bool) -> rusqlite::Result<Vec<Project>> {
        let connection = self.connection();
        let mut statement = connection.prepare_cached(
            "SELECT projects.id, name, path, remote
             FROM projects JOIN project_paths ON project_id = projects.id
             WHERE machine_id = ?1 AND removed = ?2",
        )?;
        let rows = statement.query_map((self.machine.as_bytes(), removed), |row| {
            Ok(Project {
                id: ProjectId(Uuid::from_bytes(row.get(0)?)),
                name: row.get(1)?,
                path: PathBuf::from(row.get::<_, String>(2)?),
                remote: row.get(3)?,
            })
        })?;
        rows.collect()
    }

    /// Saves the project, with its folder on this machine. Brings back a removed one.
    pub fn save_project(&self, project: &Project) -> Result<()> {
        let path = path_text(&project.path)?;
        self.write_project(project, path)
            .with_context(|| format!("Could not save the project {}", project.name))
    }

    fn write_project(&self, project: &Project, path: &str) -> Result<()> {
        let now = now();
        let id = project.id.0.as_bytes();
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction
            .prepare_cached(
                "INSERT INTO projects (id, name, remote, changed_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name,
                     remote = excluded.remote,
                     changed_at = max(excluded.changed_at, changed_at + 1)
                 WHERE (name, remote) IS NOT (excluded.name, excluded.remote)",
            )?
            .execute((id, &project.name, &project.remote, now))?;
        transaction
            .prepare_cached(
                "INSERT INTO project_paths (project_id, machine_id, path, changed_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (project_id, machine_id) DO UPDATE SET
                     path = excluded.path,
                     removed = 0,
                     changed_at = max(excluded.changed_at, changed_at + 1)
                 WHERE path IS NOT excluded.path OR removed",
            )?
            .execute((id, self.machine.as_bytes(), path, now))?;
        transaction.commit()?;
        Ok(())
    }

    /// Takes the project and its threads off the lists of this machine. Every row stays, and
    /// saving the project again brings all of them back.
    pub fn remove_project(&self, project: ProjectId) -> Result<()> {
        let update = || {
            self.connection()
                .prepare_cached(
                    "UPDATE project_paths SET removed = 1, changed_at = max(?3, changed_at + 1)
                     WHERE project_id = ?1 AND machine_id = ?2 AND NOT removed",
                )?
                .execute((project.0.as_bytes(), self.machine.as_bytes(), now()))
        };
        let found = update().context("Could not remove the project")?;
        ensure!(found == 1, "This project is not on this machine.");
        Ok(())
    }

    /// Finds a project by its normalized remote, even if it only has a folder
    /// on another machine, or was removed from this one. The oldest one, if several share the remote.
    pub fn project_by_remote(&self, remote: &str) -> Result<Option<ProjectId>> {
        let find = || {
            self.connection()
                .prepare_cached("SELECT id FROM projects WHERE remote = ?1 ORDER BY id LIMIT 1")?
                .query_row([remote], |row| Ok(ProjectId(Uuid::from_bytes(row.get(0)?))))
                .optional()
        };
        find().context("Could not look for the project")
    }
}
