pub mod anki_collection;
pub mod anki_front;
mod anki_mirror;
pub mod anki_source;
pub mod anki_text;
mod assessment;
mod assessment_result;
mod backup;
mod brain_cache;
mod candidates;
mod collection;
mod collection_selection;
mod conversation;
mod conversation_generation;
mod conversation_read;
mod devices;
mod document;
mod document_read;
mod document_search;
mod document_validation;
mod events;
mod exchange;
mod exchange_read;
mod exchange_settings;
mod imported;
mod item_list;
pub mod managed;
mod material;
mod material_bulk;
mod material_generation;
mod material_identity;
mod material_media;
mod material_proposal;
mod material_read;
mod material_receipts;
mod material_removal;
mod material_validation;
mod ocr;
mod ocr_validation;
mod plan;
mod plan_goals;
mod progress;
mod review;
mod review_admission;
mod review_attempt;
mod review_capture;
mod review_choice;
mod review_collection_practice;
mod review_event;
mod review_item_practice;
mod review_read;
mod review_receipts;
mod review_state;
mod review_word_sync;
mod room_scene;
mod speech;
mod storage_usage;
mod view_preferences;
mod watch;
pub use anki_mirror::{KeptLayout, LayoutKey, SETUP_CHARS};
pub use backup::{check_copy, complete_copy};
pub use brain_cache::BrainCache;
pub use candidates::{Candidate, Planned};
pub use devices::{DeviceCursor, EntryKind, JournalEntry, device_messages};
pub use events::{Clock, HistoryMark, OwnHistory};
pub use exchange::{
    ANKI_NOTE, ExchangeEntry, ExchangeLink, ExchangeOutcome, ExchangeRecord, ExchangeText,
    PAYLOAD_BYTES, anki_storage,
};
pub use imported::{Reading, review_key};
pub use material_media::PreparedAuthoredMedia;
use mlearn_core::{PackageInstallCommand, PackageSummary, Response, ThemeDocument, Topic};
pub use review_admission::SOLUTION_HELPS;
pub use review_choice::{Chosen, Left};
pub use review_word_sync::{SyncWord, Worth};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};
pub use watch::SourceReader;

/// The only schema there is. A profile with another number is not opened and nothing upgrades it.
const SCHEMA: u32 = 98;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Database operation failed: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("Stored data is invalid: {0}")]
    Json(#[from] serde_json::Error),
    /// What somebody can act on.
    #[error("{0:?}")]
    Told(mlearn_core::Failure),
    #[error("{0}")]
    Invalid(String),
    #[error("Settings changed elsewhere; reload before saving")]
    Conflict,
    #[error("This profile was made by a newer version of mLearn")]
    Newer,
    #[error("This profile was made by an earlier version of mLearn. A new profile is needed")]
    Older,
}

impl StorageError {
    /// Nothing was written, because the disk is full.
    pub fn is_disk_full(&self) -> bool {
        matches!(self, Self::Sql(error) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull))
    }
}

/// A file without a number is a new profile only if it is empty.
fn check_version(db: &Connection, version: u32) -> Result<(), StorageError> {
    let used: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
        row.get(0)
    })?;
    match version.cmp(&SCHEMA) {
        std::cmp::Ordering::Greater => Err(StorageError::Newer),
        std::cmp::Ordering::Less if version > 0 || used => Err(StorageError::Older),
        std::cmp::Ordering::Less | std::cmp::Ordering::Equal => Ok(()),
    }
}

/// One native owner. Call on a blocking worker, never on a renderer/UI thread.
pub struct ProfileStore {
    connection: Connection,
    names: events::Names,
}

impl ProfileStore {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        // Before anything is set: a refused profile stays exactly as its own version left it.
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        check_version(&connection, version)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: u32 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            events::create(&transaction)?;
            transaction.execute_batch(include_str!("schema.sql"))?;
            transaction.execute(
                "INSERT INTO preferences VALUES (1, 0, ?1)",
                [serde_json::to_string(&ThemeDocument::default())?],
            )?;
            transaction.pragma_update(None, "user_version", SCHEMA)?;
        }
        let names = events::open(&transaction)?;
        material_removal::forget_old(&transaction)?;
        // Schema version and initial row become durable together, including first startup.
        transaction.commit()?;
        let mut store = Self { connection, names };
        store.apply_held()?;
        store.preferences()?;
        store.view_preferences()?;
        Ok(store)
    }

    /// Tells at once when something is written that a screen may wait for. Whoever then reads through
    /// the same owner waits for the writer, so it finds what was kept.
    pub fn on_change(&self, tell: impl Fn(Topic) + Send + 'static) {
        self.connection
            .update_hook(Some(move |_, _: &str, table: &str, _| match table {
                "conversation_generations" | "conversation_messages" => tell(Topic::Answers),
                "awaited_media" => tell(Topic::Files),
                _ => {}
            }));
    }

    /// A second connection that only reads, so that it never keeps a save waiting. The profile
    /// must have been opened before.
    pub fn open_to_read(path: &Path) -> Result<Self, StorageError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(path, flags)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        check_version(&connection, version)?;
        let names = events::Names::read(&connection)?;
        Ok(Self { connection, names })
    }

    pub fn preferences(&self) -> Result<(u32, ThemeDocument), StorageError> {
        let (revision, json): (u32, String) = self.connection.query_row(
            "SELECT revision, theme FROM preferences WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let theme: ThemeDocument = serde_json::from_str(&json)?;
        theme.validate().map_err(StorageError::Invalid)?;
        Ok((revision, theme))
    }

    pub fn save_theme(
        &mut self,
        theme: &ThemeDocument,
        expected: u32,
        command_id: &str,
    ) -> Result<u32, StorageError> {
        theme.validate().map_err(StorageError::Invalid)?;
        if command_id.is_empty() || command_id.len() > 128 {
            return Err(StorageError::Invalid("Invalid command identity".into()));
        }
        let encoded = serde_json::to_string(theme)?;
        let digest = Sha256::digest(format!("{expected}:{encoded}").as_bytes()).to_vec();
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<(Vec<u8>, u32)> = transaction
            .query_row(
                "SELECT digest, revision FROM receipts WHERE command_id=?1",
                [command_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((old_digest, revision)) = previous {
            if old_digest != digest {
                return Err(StorageError::Invalid(
                    "Command identity reused for different contents".into(),
                ));
            }
            return Ok(revision);
        }
        let revision: u32 =
            transaction.query_row("SELECT revision FROM preferences WHERE id=1", [], |row| {
                row.get(0)
            })?;
        if revision != expected {
            return Err(StorageError::Conflict);
        }
        let next = revision
            .checked_add(1)
            .ok_or_else(|| StorageError::Invalid("Settings revision exhausted".into()))?;
        transaction.execute(
            "UPDATE preferences SET revision=?1, theme=?2 WHERE id=1",
            params![next, encoded],
        )?;
        transaction.execute(
            "INSERT INTO receipts(command_id,digest,revision) VALUES (?1,?2,?3)",
            params![command_id, digest, next],
        )?;
        transaction.execute("DELETE FROM receipts WHERE sequence <= (SELECT COALESCE(MAX(sequence),0)-256 FROM receipts)", [])?;
        transaction.commit()?;
        Ok(next)
    }

    pub fn package_manifests(&self) -> Result<Vec<(String, String)>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT id,manifest FROM packages ORDER BY id")?;
        Ok(statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?)
    }
    /// Deactivates an installed package. Learner records keyed by the package are kept.
    pub fn remove_package(&mut self, id: &str) -> Result<bool, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let removed = tx.execute("DELETE FROM packages WHERE id=?1", [id])? > 0;
        if removed {
            tx.execute("DELETE FROM item_lists WHERE package_id=?1", [id])?;
        }
        tx.commit()?;
        Ok(removed)
    }
    pub fn activate_package(&mut self, id: &str, manifest: &str) -> Result<(), StorageError> {
        self.connection.execute("INSERT INTO packages(id,manifest) VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET manifest=excluded.manifest", params![id, manifest])?;
        Ok(())
    }
    pub fn install_receipt(
        &self,
        command: &PackageInstallCommand,
    ) -> Result<Option<Response>, StorageError> {
        let previous: Option<(Vec<u8>, String)> = self
            .connection
            .query_row(
                "SELECT digest,outcome FROM install_receipts WHERE command_id=?1",
                [&command.command_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        previous
            .map(|(digest, json)| {
                if digest != Sha256::digest(serde_json::to_vec(command)?).to_vec() {
                    return Err(StorageError::Invalid(
                        "Command identity reused for different contents".into(),
                    ));
                }
                let outcome: Response = serde_json::from_str(&json)?;
                if !matches!(outcome, Response::Installed { .. } | Response::Error { .. }) {
                    return Err(StorageError::Invalid(
                        "Invalid package installation receipt".into(),
                    ));
                }
                Ok(outcome)
            })
            .transpose()
    }
    pub fn activate_package_command(
        &mut self,
        command: &PackageInstallCommand,
        manifest: &str,
        package: PackageSummary,
    ) -> Result<(), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO packages(id,manifest) VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET manifest=excluded.manifest", params![command.package_id, manifest])?;
        write_install_receipt(&tx, command, &Response::Installed { package })?;
        tx.commit()?;
        Ok(())
    }
    pub fn record_install_failure(
        &mut self,
        command: &PackageInstallCommand,
        outcome: &Response,
    ) -> Result<(), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        write_install_receipt(&tx, command, outcome)?;
        tx.commit()?;
        Ok(())
    }
}
fn write_install_receipt(
    tx: &rusqlite::Transaction<'_>,
    command: &PackageInstallCommand,
    outcome: &Response,
) -> Result<(), StorageError> {
    let digest = Sha256::digest(serde_json::to_vec(command)?).to_vec();
    tx.execute(
        "INSERT INTO install_receipts(command_id,digest,outcome) VALUES (?1,?2,?3)",
        params![command.command_id, digest, serde_json::to_string(outcome)?],
    )?;
    // Installation commands have the same bounded retry horizon as settings.
    tx.execute("DELETE FROM install_receipts WHERE sequence <= (SELECT COALESCE(MAX(sequence),0)-256 FROM install_receipts)", [])?;
    Ok(())
}
