//! Skills of the demo, and what each command does to them.

use overworld_core::engine::{Command, Event};
use overworld_core::model::Timestamp;
use overworld_core::skill::{Skill, SkillId, Version};

use super::{Demo, now};

const DAY: i64 = 24 * 60 * 60_000;

const RELEASE: &str = "# Preparing a release

1. Run `scripts/changes.sh` to list what changed since the last tag.
2. Group the changes by what the user notices. Leave out what they do not.
3. Write the notes from `template.md`, in the present tense.
4. Show them to me before creating the tag.

Never publish by yourself.";

pub fn sample(now: Timestamp) -> Vec<Skill> {
    let skill = |id, version, name: &str, description: &str, body: &str, files: &[&str], age| Skill {
        id,
        version,
        name: name.into(),
        description: description.into(),
        body: body.into(),
        files: files.iter().map(|file| (*file).to_owned()).collect(),
        saved_at: now - age,
    };
    let release = SkillId::new();
    let about = "Writes the notes of a release. Use when I ask for a release, a tag or a changelog.";
    let first = "List the changes since the last tag and write the notes.";
    vec![
        skill(release, 1, "release-notes", about, first, &[], 9 * DAY),
        skill(release, 2, "release-notes", about, RELEASE, &["scripts/changes.sh"], 3 * DAY),
        skill(release, 3, "release-notes", about, RELEASE, &["scripts/changes.sh", "template.md"], 2 * 60 * 60_000),
        skill(
            SkillId::new(),
            1,
            "rust-style",
            "How I write Rust: errors, names and modules. Use when changing any Rust file.",
            "No `unwrap` outside tests.",
            &[],
            20 * DAY,
        ),
        skill(
            SkillId::new(),
            1,
            "write-tests",
            "How I write tests. Use when adding or changing behaviour, in any language.",
            "Test what the user sees, and not how it is done.",
            &["references/examples.md"],
            12 * DAY,
        ),
    ]
}

impl Demo {
    pub(super) fn say_skills(&self) {
        let mut skills: Vec<Skill> = Vec::new();
        {
            let d = self.data();
            for skill in d.skills.iter().filter(|skill| !d.deleted_skills.contains(&skill.id)) {
                match skills.iter_mut().find(|known| known.id == skill.id) {
                    Some(known) => *known = skill.clone(),
                    None => skills.push(skill.clone()),
                }
            }
        }
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        (self.emit)(Event::Skills(skills));
    }

    fn versions(&self, id: SkillId) -> Vec<Skill> {
        self.data().skills.iter().filter(|skill| skill.id == id).cloned().collect()
    }

    fn add(&self, skill: Skill) {
        self.data().skills.push(skill);
        self.say_skills();
    }

    pub(super) fn on_skill(&self, command: Command) {
        match command {
            Command::SaveSkill(draft) => {
                let last = self.versions(draft.id).pop();
                let mut files = last.as_ref().map(|skill| skill.files.clone()).unwrap_or_default();
                files.retain(|file| !draft.remove.contains(file));
                files
                    .extend(draft.add.iter().filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())));
                files.sort();
                self.add(Skill {
                    id: draft.id,
                    version: last.map_or(1, |skill| skill.version + 1),
                    name: draft.name,
                    description: draft.description,
                    body: draft.body,
                    files,
                    saved_at: now(),
                });
            }
            Command::DeleteSkill { skill } => {
                self.data().deleted_skills.insert(skill);
                self.say_skills();
            }
            Command::ImportSkill { path } => {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                // One folder that is refused, to see how it looks.
                if name == "Downloads" {
                    let message = format!("Could not read {}/SKILL.md. Choose the folder of a skill", path.display());
                    (self.emit)(Event::Error { command: Some(Command::ImportSkill { path }), message });
                    return;
                }
                let id = SkillId::new();
                self.add(Skill {
                    id,
                    version: 1,
                    name,
                    description: "Fills PDF forms. Use when the user has a form to fill.".into(),
                    body: "Run `scripts/fill.py`.".into(),
                    files: vec!["scripts/fill.py".into()],
                    saved_at: now(),
                });
                let ignored = vec!["allowed-tools".into(), "license".into()];
                (self.emit)(Event::SkillImported { skill: id, ignored });
            }
            Command::ListSkillVersions { skill } => {
                let versions = self
                    .versions(skill)
                    .iter()
                    .rev()
                    .map(|skill| Version { number: skill.version, at: skill.saved_at })
                    .collect();
                (self.emit)(Event::SkillVersions { skill, versions });
            }
            Command::ReadSkillVersion { skill, version } => {
                if let Some(skill) = self.versions(skill).into_iter().find(|skill| skill.version == version) {
                    (self.emit)(Event::SkillVersion(skill));
                }
            }
            Command::RestoreSkillVersion { skill, version } => {
                let versions = self.versions(skill);
                let last = versions.len();
                if let Some(old) = versions.into_iter().find(|skill| skill.version == version) {
                    self.add(Skill { version: u32::try_from(last).unwrap_or(0) + 1, saved_at: now(), ..old });
                }
            }
            _ => {}
        }
    }
}
