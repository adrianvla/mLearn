use crate::{ProfileStore, StorageError};
use mlearn_core::{Environment, StarCollapse, ViewPreferences, WordMark, WordMarks};
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

fn validate_scale(scale: Option<&str>) -> Result<(), StorageError> {
    if scale.is_some_and(|id| {
        id.len() > 512
            || !id.contains(':')
            || id.chars().any(char::is_control)
            || id.split(':').any(str::is_empty)
    }) {
        return Err(StorageError::Invalid(
            "Invalid inline level scale identity".into(),
        ));
    }
    Ok(())
}

/// An enum without fields, as its contract writes it.
fn name(value: &impl serde::Serialize) -> Result<String, StorageError> {
    let name = serde_json::from_value(serde_json::to_value(value)?);
    Ok(name?)
}

impl ProfileStore {
    pub fn view_preferences(&self) -> Result<ViewPreferences, StorageError> {
        let (collapse, mut value) = self.connection.query_row(
            "SELECT revision,inline_level_scale,inline_level_scale_chosen,learning_language,page_rail,star_collapse,interface_language FROM view_preferences WHERE id=1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(5)?,
                    ViewPreferences {
                        revision: row.get(0)?,
                        inline_level_scale: row.get(1)?,
                        inline_level_scale_chosen: row.get(2)?,
                        star_collapse: StarCollapse::default(),
                        learning_language: row.get(3)?,
                        page_rail: row.get(4)?,
                        interface_language: row.get(6)?,
                        marks: Vec::new(),
                    },
                ))
            },
        )?;
        value.star_collapse = serde_json::from_value(serde_json::Value::String(collapse))?;
        validate_scale(value.inline_level_scale.as_deref())?;
        value.marks = Environment::every()
            .filter_map(Environment::marks)
            .map(|marks| self.chosen(marks))
            .collect::<Result<_, _>>()?;
        Ok(value)
    }

    /// What the learner chose, over what the environment draws by itself.
    fn chosen(&self, mut marks: WordMarks) -> Result<WordMarks, StorageError> {
        let mut chosen = self
            .connection
            .prepare_cached("SELECT mark,shown FROM word_marks WHERE environment=?1")?;
        let mut rows = chosen.query([name(&marks.environment)?])?;
        while let Some(row) = rows.next()? {
            let shown = row.get(1)?;
            match serde_json::from_value(serde_json::Value::String(row.get(0)?))? {
                WordMark::Level => marks.level = shown,
                WordMark::Reading => marks.reading = shown,
            }
        }
        Ok(marks)
    }

    pub fn save_word_mark(
        &mut self,
        environment: Environment,
        mark: WordMark,
        shown: bool,
    ) -> Result<(), StorageError> {
        let can_be_chosen = |marks: WordMarks| marks.choices.contains(&mark);
        if !environment.marks().is_some_and(can_be_chosen) {
            return Err(StorageError::Invalid("There is no such choice".into()));
        }
        self.connection.execute(
            "INSERT INTO word_marks VALUES(?1,?2,?3)
             ON CONFLICT(environment,mark) DO UPDATE SET shown=excluded.shown",
            params![name(&environment)?, name(&mark)?, shown],
        )?;
        Ok(())
    }

    /// Setting the same value again changes nothing, so neither this nor the page rail needs a
    /// receipt or the revision that guards the level marks.
    pub fn save_learning_language(&mut self, package_id: &str) -> Result<(), StorageError> {
        self.connection.execute(
            "UPDATE view_preferences SET learning_language=?1 WHERE id=1",
            [package_id],
        )?;
        Ok(())
    }

    /// `None` follows the system.
    pub fn save_interface_language(&mut self, tag: Option<&str>) -> Result<(), StorageError> {
        if tag.is_some_and(|tag| {
            !(2..=35).contains(&tag.len())
                || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }) {
            return Err(StorageError::Invalid("Invalid language tag".into()));
        }
        self.connection.execute(
            "UPDATE view_preferences SET interface_language=?1 WHERE id=1",
            [tag],
        )?;
        Ok(())
    }

    pub fn save_page_rail(&mut self, shown: bool) -> Result<(), StorageError> {
        self.connection.execute(
            "UPDATE view_preferences SET page_rail=?1 WHERE id=1",
            [shown],
        )?;
        Ok(())
    }

    /// No language execution, Knowledge mutation or question for Review happens here.
    pub fn save_inline_level_scale(
        &mut self,
        scale: Option<&str>,
        expected: u32,
        command_id: &str,
    ) -> Result<u32, StorageError> {
        validate_scale(scale)?;
        let digest = Sha256::digest(serde_json::to_vec(&(expected, scale))?).to_vec();
        self.commit_view_preference(expected, command_id, digest, |tx, next| {
            tx.execute(
                "UPDATE view_preferences SET revision=?1,inline_level_scale=?2,inline_level_scale_chosen=1 WHERE id=1",
                params![next, scale],
            )
        })
    }

    /// Returns level marks to the active language's own scale.
    pub fn reset_inline_level_scale(
        &mut self,
        expected: u32,
        command_id: &str,
    ) -> Result<u32, StorageError> {
        let digest = Sha256::digest(serde_json::to_vec(&("language_default", expected))?).to_vec();
        self.commit_view_preference(expected, command_id, digest, |tx, next| {
            tx.execute(
                "UPDATE view_preferences SET revision=?1,inline_level_scale=NULL,inline_level_scale_chosen=0 WHERE id=1",
                params![next],
            )
        })
    }

    pub fn save_star_collapse(
        &mut self,
        collapse: StarCollapse,
        expected: u32,
        command_id: &str,
    ) -> Result<u32, StorageError> {
        let value = match collapse {
            StarCollapse::Auto => "auto",
            StarCollapse::Always => "always",
            StarCollapse::Never => "never",
        };
        let digest =
            Sha256::digest(serde_json::to_vec(&("star_collapse", expected, collapse))?).to_vec();
        self.commit_view_preference(expected, command_id, digest, |tx, next| {
            tx.execute(
                "UPDATE view_preferences SET revision=?1,star_collapse=?2 WHERE id=1",
                params![next, value],
            )
        })
    }

    fn commit_view_preference(
        &mut self,
        expected: u32,
        command_id: &str,
        digest: Vec<u8>,
        update: impl FnOnce(&rusqlite::Transaction<'_>, u32) -> rusqlite::Result<usize>,
    ) -> Result<u32, StorageError> {
        if command_id.is_empty() || command_id.len() > 128 {
            return Err(StorageError::Invalid("Invalid command identity".into()));
        }
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<(Vec<u8>, u32)> = tx
            .query_row(
                "SELECT digest,revision FROM view_preference_receipts WHERE command_id=?1",
                [command_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((old, revision)) = previous {
            if old != digest {
                return Err(StorageError::Invalid(
                    "Command identity reused for different contents".into(),
                ));
            }
            return Ok(revision);
        }
        let revision: u32 = tx.query_row(
            "SELECT revision FROM view_preferences WHERE id=1",
            [],
            |row| row.get(0),
        )?;
        if revision != expected {
            return Err(StorageError::Conflict);
        }
        let next = revision
            .checked_add(1)
            .ok_or_else(|| StorageError::Invalid("Settings revision exhausted".into()))?;
        update(&tx, next)?;
        tx.execute(
            "INSERT INTO view_preference_receipts(command_id,digest,revision) VALUES(?1,?2,?3)",
            params![command_id, digest, next],
        )?;
        tx.execute("DELETE FROM view_preference_receipts WHERE sequence <= (SELECT COALESCE(MAX(sequence),0)-256 FROM view_preference_receipts)", [])?;
        tx.commit()?;
        Ok(next)
    }
}
