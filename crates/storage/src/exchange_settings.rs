use crate::{ProfileStore, StorageError, conversation_read::endpoint};
use mlearn_core::{AnkiSettings, ExchangeCommand};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

fn invalid(message: &str) -> StorageError {
    StorageError::Invalid(message.into())
}

fn read(db: &Connection) -> Result<AnkiSettings, StorageError> {
    let data = db.query_row("SELECT data FROM anki_settings WHERE id=1", [], |r| {
        crate::document_validation::json(r, 0, 8192)
    })?;
    Ok(serde_json::from_str(&data)?)
}

fn field(value: &str) -> Result<(), StorageError> {
    if value.len() > 128 || value.chars().any(char::is_control) {
        return Err(invalid("Anki names are at most 128 characters"));
    }
    Ok(())
}

impl ProfileStore {
    pub fn anki_settings(&self) -> Result<AnkiSettings, StorageError> {
        read(&self.connection)
    }

    pub fn save_anki_settings(
        &mut self,
        command: &ExchangeCommand,
    ) -> Result<AnkiSettings, StorageError> {
        let ExchangeCommand::SaveAnki {
            command_id,
            expected_revision,
            endpoint: base,
            deck,
            note_type,
            phrase_field,
            reading_field,
            meaning_field,
        } = command
        else {
            return Err(invalid("Expected Anki settings"));
        };
        if command_id.is_empty() || command_id.len() > 128 {
            return Err(invalid("Invalid command identity"));
        }
        if !base.is_empty() {
            endpoint(base)?;
        }
        for value in [deck, note_type, phrase_field, reading_field, meaning_field] {
            field(value)?;
        }
        if phrase_field.is_empty() {
            return Err(invalid("Choose the field that holds the phrase"));
        }
        let digest = Sha256::digest(serde_json::to_vec(command)?).to_vec();
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<Vec<u8>> = tx
            .query_row(
                "SELECT digest FROM exchange_receipts WHERE command_id=?1",
                [command_id],
                |r| r.get(0),
            )
            .optional()?;
        match previous {
            Some(previous) if previous == digest => return read(&tx),
            Some(_) => return Err(invalid("Command identity reused for different contents")),
            None => {}
        }
        let current = read(&tx)?;
        if current.revision != *expected_revision {
            return Err(StorageError::Conflict);
        }
        let saved = AnkiSettings {
            revision: current.revision + 1,
            endpoint: base.clone(),
            deck: deck.clone(),
            note_type: note_type.clone(),
            phrase_field: phrase_field.clone(),
            reading_field: reading_field.clone(),
            meaning_field: meaning_field.clone(),
        };
        tx.execute(
            "UPDATE anki_settings SET data=?1 WHERE id=1",
            [serde_json::to_string(&saved)?],
        )?;
        tx.execute(
            "INSERT INTO exchange_receipts VALUES(?1,?2)",
            params![command_id, digest],
        )?;
        tx.commit()?;
        Ok(saved)
    }
}
