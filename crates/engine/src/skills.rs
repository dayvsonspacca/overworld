//! The skills of the user: saving, versions and importing. What the store keeps is the text; the
//! supporting files of each version are in `skills/ID/VERSION` of the data folder.

mod files;
mod markdown;
mod session;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use overworld_core::engine::Event;
use overworld_core::skill::{Skill, SkillDraft, SkillId, description_problem, name_problem};

pub(crate) use self::session::{asked, folder, lay_out};
use crate::core::{Core, lock, now};

impl Core {
    pub fn tell_skills(&self) -> Result<()> {
        self.emit(Event::Skills(self.store.skills()?));
        Ok(())
    }

    pub fn save_skill(&self, draft: SkillDraft) -> Result<()> {
        let _turn = lock(&self.skills);
        let known = self.store.skills()?.into_iter().find(|skill| skill.id == draft.id);
        let (version, old) = match &known {
            Some(skill) => (skill.version + 1, Some(self.skill_folder(skill))),
            None => (1, None),
        };
        let skill = Skill {
            id: draft.id,
            version,
            name: draft.name,
            description: draft.description.trim().into(),
            body: draft.body.trim().into(),
            files: Vec::new(),
            saved_at: now(),
        };
        self.add_version(skill, |folder| {
            if let Some(old) = old.filter(|old| old.exists()) {
                files::copy_into(&old, folder)?;
            }
            for file in &draft.remove {
                // Only what the skill itself has: the name comes from outside.
                let ours = known.as_ref().is_some_and(|skill| skill.files.contains(file));
                ensure!(ours, "{file} is not a file of this skill.");
                std::fs::remove_file(folder.join(file)).with_context(|| format!("Could not remove {file}"))?;
            }
            for path in &draft.add {
                files::add(path, folder)?;
            }
            Ok(())
        })?;
        self.tell_skills()
    }

    pub fn restore_skill(&self, id: SkillId, version: u32) -> Result<()> {
        let _turn = lock(&self.skills);
        let old = self.store.skill_version(id, version)?;
        let last = self.store.skill_versions(id)?.first().map_or(0, |last| last.number);
        let folder = self.skill_folder(&old);
        let skill = Skill { version: last + 1, saved_at: now(), ..old };
        self.add_version(skill, |new| if folder.exists() { files::copy_into(&folder, new) } else { Ok(()) })?;
        self.tell_skills()
    }

    pub fn delete_skill(&self, id: SkillId) -> Result<()> {
        let _turn = lock(&self.skills);
        self.store.delete_skill(id)?;
        self.tell_skills()
    }

    /// From the folder of a skill, or from its `SKILL.md`.
    pub fn import_skill(&self, path: &Path) -> Result<()> {
        let _turn = lock(&self.skills);
        let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
        let file = folder.join(markdown::FILE);
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("Could not read {}. Choose the folder of a skill", file.display()))?;
        let read = markdown::read(&text)?;
        let name = read.name.or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()));
        let skill = Skill {
            id: SkillId::new(),
            version: 1,
            name: name.unwrap_or_default(),
            description: read.description.trim().into(),
            body: read.body.trim().into(),
            files: Vec::new(),
            saved_at: now(),
        };
        let id = skill.id;
        self.add_version(skill, |new| {
            files::copy_into(folder, new)?;
            std::fs::remove_file(new.join(markdown::FILE)).context("Could not import the skill")
        })?;
        self.tell_skills()?;
        self.emit(Event::SkillImported { skill: id, ignored: read.ignored });
        Ok(())
    }

    pub fn tell_skill_versions(&self, skill: SkillId) -> Result<()> {
        let versions = self.store.skill_versions(skill)?;
        self.emit(Event::SkillVersions { skill, versions });
        Ok(())
    }

    pub fn tell_skill_version(&self, skill: SkillId, version: u32) -> Result<()> {
        self.emit(Event::SkillVersion(self.store.skill_version(skill, version)?));
        Ok(())
    }

    fn skill_folder(&self, skill: &Skill) -> PathBuf {
        folder_of(&self.data_dir, skill)
    }

    /// The files are complete before the store knows of the version, so one that failed midway is
    /// never the current one.
    fn add_version(&self, mut skill: Skill, fill: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        if let Some(problem) = name_problem(&skill.name).or_else(|| description_problem(&skill.description)) {
            bail!(problem);
        }
        let folder = self.skill_folder(&skill);
        // Of a version that was never saved.
        files::remove(&folder)?;
        files::create(&folder)?;
        let saved = fill(&folder).and_then(|()| files::list(&folder)).and_then(|files| {
            skill.files = files;
            self.store.save_skill(&skill)
        });
        if saved.is_err() {
            let _ = files::remove(&folder);
        }
        saved
    }
}

fn folder_of(data_dir: &Path, skill: &Skill) -> PathBuf {
    let (id, version) = (skill.id.0.to_string(), skill.version.to_string());
    data_dir.join("skills").join(id).join(version)
}
