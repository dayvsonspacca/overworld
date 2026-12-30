//! What the user teaches the agent: how something is done.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{Timestamp, id};

id!(SkillId);

pub const MAX_NAME: usize = 64;
pub const MAX_DESCRIPTION: usize = 1024;
/// Past this many lines the text is better split into files. Only advice.
pub const LONG_BODY: usize = 500;

/// A skill as it was saved in one of its versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub id: SkillId,
    /// From 1. Goes up each time it is saved.
    pub version: u32,
    pub name: String,
    /// What it does and when to use it. All that the agent sees until it needs the rest.
    pub description: String,
    /// Markdown.
    pub body: String,
    /// Supporting files, relative to the skill, with `/` separators.
    pub files: Vec<String>,
    pub saved_at: Timestamp,
}

/// What the user wants a skill to be. A new `id` creates one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillDraft {
    pub id: SkillId,
    pub name: String,
    pub description: String,
    pub body: String,
    /// Files and folders of this machine to copy into the skill.
    pub add: Vec<PathBuf>,
    /// Some of `Skill::files`.
    pub remove: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub number: u32,
    pub at: Timestamp,
}

/// Names that Windows keeps for devices, even with an extension.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Why `name` cannot be the name of a skill, for the user. It is also the name of a folder.
#[must_use]
pub fn name_problem(name: &str) -> Option<&'static str> {
    let numbered = |device| {
        name.strip_prefix(device)
            .is_some_and(|rest: &str| rest.len() == 1 && rest != "0" && rest.as_bytes()[0].is_ascii_digit())
    };
    if name.is_empty() {
        Some("Give the skill a name.")
    } else if !name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
        Some("Use only lowercase letters, numbers and hyphens in the name.")
    } else if name.len() > MAX_NAME {
        Some("The name can have at most 64 characters.")
    } else if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        Some("A hyphen in the name goes between two words.")
    } else if DEVICES.contains(&name) || numbered("com") || numbered("lpt") {
        Some("Windows reserves this name. Choose another.")
    } else {
        None
    }
}

/// Why `description` cannot be the description of a skill, for the user.
#[must_use]
pub fn description_problem(description: &str) -> Option<&'static str> {
    if description.trim().is_empty() {
        Some("Say what the skill does and when to use it.")
    } else if description.chars().count() > MAX_DESCRIPTION {
        Some("The description can have at most 1024 characters.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_also_a_folder_everywhere() {
        for good in ["rust", "write-tests", "k8s", "console", "com", "com10", "a"] {
            assert_eq!(name_problem(good), None, "{good}");
        }
        let long = "a".repeat(MAX_NAME + 1);
        for bad in ["", "Rust", "a b", "ação", "a_b", "../a", "-a", "a-", "a--b", "con", "nul", "com1", "lpt9", &long]
        {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
        assert_eq!(name_problem(&long[1..]), None);
    }

    #[test]
    fn a_description_is_counted_in_characters() {
        assert!(description_problem(" \n").is_some());
        assert_eq!(description_problem(&"ã".repeat(MAX_DESCRIPTION)), None);
        assert!(description_problem(&"ã".repeat(MAX_DESCRIPTION + 1)).is_some());
    }
}
