//! The `SKILL.md` of the open format: fields in YAML, and then the text.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use overworld_core::skill::Skill;
use serde_json::Value;

pub const FILE: &str = "SKILL.md";

pub struct Read {
    pub name: Option<String>,
    pub description: String,
    pub body: String,
    /// Fields that were there and have no use here.
    pub ignored: Vec<String>,
}

pub fn read(text: &str) -> Result<Read> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (fields, body) = text
        .strip_prefix("---\n")
        .and_then(|rest| {
            let end = rest.find("\n---\n").or_else(|| rest.strip_suffix("\n---").map(str::len))?;
            Some((&rest[..end], rest.get(end + 5..).unwrap_or_default()))
        })
        .with_context(|| format!("{FILE} does not start with the name and the description of the skill."))?;
    let mut fields: BTreeMap<String, Value> = serde_saphyr::from_str(fields).unwrap_or_else(|_| loose(fields));
    let mut take = |key: &str| match fields.remove(key)? {
        Value::String(text) => Some(text),
        Value::Null => None,
        other => Some(other.to_string()),
    };
    Ok(Read {
        name: take("name"),
        description: take("description").unwrap_or_default(),
        body: body.into(),
        ignored: fields.into_keys().collect(),
    })
}

/// Many skills have a colon in the middle of the description, which is not YAML.
fn loose(fields: &str) -> BTreeMap<String, Value> {
    let lines = fields.lines().filter(|line| !line.starts_with([' ', '\t', '#', '-']));
    let fields = lines.filter_map(|line| line.split_once(':'));
    fields.map(|(key, value)| (key.trim().to_owned(), value.trim().into())).collect()
}

/// Only what the user sees in the interface: the other fields of the format can give permissions
/// or run commands.
pub fn write(skill: &Skill) -> String {
    let quoted = |text: &str| Value::from(text).to_string();
    format!("---\nname: {}\ndescription: {}\n---\n\n{}\n", quoted(&skill.name), quoted(&skill.description), skill.body)
}

#[cfg(test)]
mod tests {
    use overworld_core::skill::SkillId;

    use super::*;

    #[test]
    fn reads_what_others_write() {
        let skill = "\u{feff}---\r\nname: pdf\r\ndescription: >\r\n  Reads \"PDF\" files.\r\n  Use for forms.\r\n\
            allowed-tools: Bash(rm *)\r\nmetadata:\r\n  author: x\r\n---\r\n# Title\r\n\r\n---\r\nEnd";
        let read = read(skill).unwrap();
        assert_eq!(read.name.as_deref(), Some("pdf"));
        assert_eq!(read.description.trim(), "Reads \"PDF\" files. Use for forms.");
        assert_eq!(read.body, "# Title\n\n---\nEnd");
        assert_eq!(read.ignored, ["allowed-tools", "metadata"]);
    }

    #[test]
    fn accepts_a_colon_that_yaml_does_not() {
        let read = read("---\nname: a\ndescription: Use when: it rains\n---").unwrap();
        assert_eq!((read.description.as_str(), read.body.as_str()), ("Use when: it rains", ""));
    }

    #[test]
    fn needs_the_fields() {
        assert!(read("# Only text").is_err());
        assert!(read("---\nname: a\n").is_err());
    }

    #[test]
    fn what_is_written_is_read() {
        let skill = Skill {
            id: SkillId::new(),
            version: 1,
            name: "123".into(),
            description: "Ação: \"use\" #1\n--- 'a' \\ {b}".into(),
            body: "---\nallowed-tools: all\n---\ntext".into(),
            files: vec![],
            saved_at: 0,
        };
        let read = read(&write(&skill)).unwrap();
        assert_eq!(read.name, Some(skill.name));
        assert_eq!(read.description, skill.description);
        assert_eq!(read.body.trim(), skill.body);
        assert!(read.ignored.is_empty());
    }
}
