//! Files and changes of a thread, for the Explorer and Review tools.

use anyhow::Result;
use overworld_core::engine::Event;
use overworld_core::model::FileDiff;
use overworld_git::{Repo, diff, list_files, read_file};

use crate::core::{Core, words};
use crate::slot::Slot;

impl Slot {
    pub fn list_files(&self, core: &Core) -> Result<()> {
        let entries = list_files(&self.folder(core)?)?;
        core.emit(Event::Files {
            thread: self.id,
            entries,
        });
        Ok(())
    }

    pub fn read_file(&self, core: &Core, path: String) {
        let folder = self.folder(core);
        let content = folder.and_then(|folder| read_file(&folder, &path));
        core.emit(Event::FileContent {
            thread: self.id,
            path,
            content: content.map_err(|error| words(&error)),
        });
    }

    pub fn load_diff(&self, core: &Core) -> Result<()> {
        // Answered even when it fails, or the interface would wait forever.
        let files = self.changes();
        core.emit(Event::Diff {
            thread: self.id,
            files: files.as_ref().cloned().unwrap_or_default(),
        });
        files.map(drop)
    }

    fn changes(&self) -> Result<Vec<FileDiff>> {
        let Some(worktree) = self.worktree() else {
            return Ok(Vec::new());
        };
        // The branch may have been rebased since it was created.
        let current = Repo::open(&worktree.path)?.worktrees()?;
        let current = current.into_iter().find(|w| w.path == worktree.path);
        let base = current.map_or(worktree.base, |current| current.base);
        diff(&worktree.path, &base)
    }
}
