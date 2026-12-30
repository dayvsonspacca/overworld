use anyhow::{Context, Result, bail, ensure};
use overworld_core::skill::{Skill, SkillId, Version};
use rusqlite::{ErrorCode, OptionalExtension, Row, TransactionBehavior};
use uuid::Uuid;

use crate::{Store, now};

const COLUMNS: &str = "skill_id, number, skill_versions.name, description, body, files, saved_at";

impl Store {
    /// The current version of each skill, by name.
    pub fn skills(&self) -> Result<Vec<Skill>> {
        let read = || -> rusqlite::Result<Vec<_>> {
            let connection = self.connection();
            let mut statement = connection.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM skills JOIN skill_versions ON skill_id = id AND number = version
                 WHERE NOT deleted ORDER BY skills.name"
            ))?;
            statement.query_map([], skill)?.collect()
        };
        read().context("Could not read the skills")
    }

    /// Any version, also of a deleted skill.
    pub fn skill_version(&self, id: SkillId, number: u32) -> Result<Skill> {
        let read = || {
            self.connection()
                .prepare_cached(&format!("SELECT {COLUMNS} FROM skill_versions WHERE skill_id = ?1 AND number = ?2"))?
                .query_row((id.0.as_bytes(), number), skill)
                .optional()
        };
        read().context("Could not read the skill")?.context("This version no longer exists.")
    }

    /// Newest first.
    pub fn skill_versions(&self, id: SkillId) -> Result<Vec<Version>> {
        let read = || -> rusqlite::Result<Vec<_>> {
            let connection = self.connection();
            let mut statement = connection.prepare_cached(
                "SELECT number, saved_at FROM skill_versions WHERE skill_id = ?1 ORDER BY number DESC",
            )?;
            let version = |row: &Row<'_>| Ok(Version { number: row.get(0)?, at: row.get(1)? });
            statement.query_map([id.0.as_bytes()], version)?.collect()
        };
        read().context("Could not read the versions of the skill")
    }

    /// Adds `skill` as the current version. Its number has to follow the last one, from 1.
    pub fn save_skill(&self, skill: &Skill) -> Result<()> {
        self.write_skill(skill).with_context(|| format!("Could not save the skill {}", skill.name))
    }

    fn write_skill(&self, skill: &Skill) -> Result<()> {
        let id = skill.id.0.as_bytes();
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let last: Option<(u32, bool)> = transaction
            .query_row("SELECT version, deleted FROM skills WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        ensure!(!matches!(last, Some((_, true))), "It was deleted.");
        ensure!(skill.version == last.map_or(0, |(version, _)| version) + 1, "It changed meanwhile. Try again.");
        let saved = transaction.execute(
            "INSERT INTO skills (id, name, version, changed_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name,
                 version = excluded.version,
                 changed_at = max(excluded.changed_at, changed_at + 1)",
            (id, &skill.name, skill.version, now()),
        );
        match saved {
            // The only other rule that a row can break here.
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
                bail!("Another skill already has this name.");
            }
            saved => saved?,
        };
        transaction.execute(
            "INSERT INTO skill_versions (skill_id, number, name, description, body, files, saved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                id,
                skill.version,
                &skill.name,
                &skill.description,
                &skill.body,
                serde_json::to_string(&skill.files)?,
                skill.saved_at,
            ),
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Takes it off the list. Its versions stay.
    pub fn delete_skill(&self, id: SkillId) -> Result<()> {
        let update = || {
            self.connection().execute(
                "UPDATE skills SET deleted = 1, changed_at = max(?2, changed_at + 1)
                 WHERE id = ?1 AND NOT deleted",
                (id.0.as_bytes(), now()),
            )
        };
        let found = update().context("Could not delete the skill")?;
        ensure!(found == 1, "This skill no longer exists.");
        Ok(())
    }
}

fn skill(row: &Row<'_>) -> rusqlite::Result<Skill> {
    let files: String = row.get(5)?;
    Ok(Skill {
        id: SkillId(Uuid::from_bytes(row.get(0)?)),
        version: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        body: row.get(4)?,
        files: serde_json::from_str(&files).unwrap_or_default(),
        saved_at: row.get(6)?,
    })
}
