//! Adds projects and gives them an identity that holds on every machine.

use std::path::Path;

use anyhow::{Result, bail};
use overworld_core::engine::Event;
use overworld_core::model::{Project, ProjectId};
use overworld_git::{Repo, normalize_remote};

use crate::core::{Core, lock};

impl Core {
    pub fn add_project(&self, path: &Path) -> Result<()> {
        let repo = Repo::open(path)?;
        let root = repo.root().to_owned();
        let _turn = lock(&self.projects);
        let known = self.store.projects()?;
        if !known.iter().any(|project| project.path == root) {
            let remote = repo.remote_url().map(|url| normalize_remote(&url));
            let id = match &remote {
                Some(remote) => self.store.project_by_remote(remote)?,
                None => None,
            };
            // The threads point to worktrees of that folder, so it cannot just change.
            if let Some(other) = known.iter().find(|project| Some(project.id) == id)
                && other.path.is_dir()
            {
                bail!(
                    "This repository is already here, from {}.",
                    other.path.display()
                );
            }
            let name = root.file_name().map(|name| name.to_string_lossy());
            self.store.save_project(&Project {
                id: id.unwrap_or_else(ProjectId::new),
                name: name.map_or_else(|| root.display().to_string(), Into::into),
                path: root,
                remote,
            })?;
        }
        self.emit(Event::Projects(self.store.projects()?));
        Ok(())
    }
}
