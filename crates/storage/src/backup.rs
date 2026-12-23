//! A complete copy of the profile database, and its replacement by such a copy. The runtime adds
//! the media files and owns the backup file around both.
use crate::{MANAGED_SCHEMA, ProfileStore, StorageError};
use mlearn_core::{AuthoredMedia, BackupCounts};
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
    params,
};
use std::path::Path;

/// Copies one database over another as a single transaction of the destination.
fn copy(from: &Connection, to: &mut Connection) -> Result<(), StorageError> {
    let backup = Backup::new(from, to)?;
    match backup.step(-1)? {
        StepResult::Done => Ok(()),
        _ => Err(StorageError::Conflict),
    }
}

impl ProfileStore {
    pub fn all_authored_media(&self) -> Result<Vec<AuthoredMedia>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT document FROM authored_media ORDER BY id")?;
        statement
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|row| Ok(serde_json::from_str(&row?)?))
            .collect()
    }

    /// Writes the whole database to a new file. Device pairings and the school sign-in are left
    /// out: both are secrets, and an old copy that went on with old sync positions would miss
    /// changes for good. The device journal stays, so pairing again exchanges everything.
    /// Installed languages are left out because only a catalog may authenticate them.
    pub fn copy_to(&self, path: &Path) -> Result<BackupCounts, StorageError> {
        let mut target = Connection::open(path)?;
        copy(&self.connection, &mut target)?;
        target.pragma_update(None, "journal_mode", "DELETE")?;
        target.execute_batch(
            "BEGIN;
             DELETE FROM device_peers; DELETE FROM device_pieces; DELETE FROM device_current;
             DELETE FROM device_withheld; DELETE FROM device_imports; DELETE FROM plugins;
             UPDATE managed_accounts SET token='';
             COMMIT; VACUUM;",
        )?;
        counts(&target)
    }

    /// Replaces everything in this profile by a checked copy, or changes nothing. Installed
    /// languages and the school sign-in belong to this device and stay.
    pub fn replace_from(&mut self, path: &Path) -> Result<BackupCounts, StorageError> {
        // Opening brings a copy from an earlier version up to date before it replaces anything.
        let mut staged = ProfileStore::open(path)?;
        let plugins = self.plugin_manifests()?;
        let mut statement = self
            .connection
            .prepare("SELECT id,token FROM managed_accounts")?;
        let accounts = statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?;
        drop(statement);
        let tx = staged.connection.transaction()?;
        tx.execute("DELETE FROM plugins", [])?;
        for (id, manifest) in plugins {
            tx.execute(
                "INSERT INTO plugins(id,manifest) VALUES(?1,?2)",
                params![id, manifest],
            )?;
        }
        for (id, token) in accounts {
            tx.execute(
                "UPDATE managed_accounts SET token=?2 WHERE id=?1",
                params![id, token],
            )?;
        }
        tx.commit()?;
        copy(&staged.connection, &mut self.connection)?;
        counts(&self.connection)
    }
}

/// Checks a copy without changing it: made by this version or an earlier one, undamaged, and a
/// profile at all.
pub fn check_copy(path: &Path) -> Result<BackupCounts, StorageError> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version > MANAGED_SCHEMA {
        return Err(StorageError::Newer);
    }
    let sound: String = db.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    let dangling: i64 = db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
        r.get(0)
    })?;
    if version == 0 || sound != "ok" || dangling > 0 {
        return Err(StorageError::Invalid("The profile copy is damaged".into()));
    }
    counts(&db)
}

fn counts(db: &Connection) -> Result<BackupCounts, StorageError> {
    let count = |table: &str| {
        db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, u32>(0)
        })
    };
    Ok(BackupCounts {
        items: count("materials")?,
        answers: count("review_attempts")?,
        words: count("claims")?,
        documents: count("documents")?,
        media: count("authored_media")?,
    })
}
