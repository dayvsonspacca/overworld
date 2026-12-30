//! The folder with the skills that one session may use.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use overworld_core::model::ThreadId;
use overworld_core::skill::Skill;

use super::{files, folder_of, markdown};

/// The agent shows the name of this folder before the name of each skill.
const FOLDER: &str = "skill";

pub(crate) fn folder(data_dir: &Path, thread: ThreadId) -> PathBuf {
    data_dir.join("sessions").join(thread.0.to_string()).join(FOLDER)
}

/// Leaves in the folder of the thread exactly these skills, each in `skills/NAME`. `None` when
/// there are none. Not while a session uses it.
pub(crate) fn lay_out(data_dir: &Path, thread: ThreadId, skills: &[Skill]) -> Result<Option<PathBuf>> {
    let folder = folder(data_dir, thread);
    files::remove(&folder)?;
    for skill in skills {
        let to = folder.join("skills").join(&skill.name);
        files::create(&to)?;
        let from = folder_of(data_dir, skill);
        if from.exists() {
            files::copy_into(&from, &to)?;
        }
        fs::write(to.join(markdown::FILE), markdown::write(skill))
            .with_context(|| format!("Could not prepare the skill {}", skill.name))?;
    }
    Ok((!skills.is_empty()).then_some(folder))
}

/// The skill that a message like `/name do this` asks for, and the rest of it.
pub(crate) fn asked(text: &str, skills: &[Skill]) -> (Option<String>, String) {
    let asked = text.trim_start().strip_prefix('/').and_then(|rest| {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (name, rest) = rest.split_at(end);
        skills.iter().any(|skill| skill.name == name).then(|| (name.to_owned(), rest.trim_start().to_owned()))
    });
    match asked {
        Some((name, rest)) => (Some(name), rest),
        None => (None, text.into()),
    }
}
