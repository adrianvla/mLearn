//! A complete copy of the profile database, and its replacement by such a copy. The runtime adds
//! the media files and owns the backup file around both.
use crate::{check_version, ProfileStore, StorageError};
use mlearn_core::{AuthoredMedia, BackupCounts};
use rusqlite::{
    backup::{Backup, StepResult},
    params, params_from_iter,
    types::Value,
    Connection, OpenFlags, OptionalExtension,
};
use std::{collections::BTreeSet, path::Path};

fn columns(db: &Connection) -> Result<BTreeSet<(String, String)>, StorageError> {
    let mut statement = db.prepare(
        "SELECT m.name,c.name FROM sqlite_schema m,pragma_table_info(m.name) c
         WHERE m.type='table' AND m.name NOT LIKE 'sqlite_%'",
    )?;
    Ok(statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?)
}

fn programs(db: &Connection) -> Result<BTreeSet<(String, String)>, StorageError> {
    Ok(db
        .prepare("SELECT name,sql FROM sqlite_schema WHERE type IN ('trigger','view')")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?)
}

/// Brings an unpacked copy up to date and checks that it is a whole profile. Only for a copy in a
/// staging folder: it changes the file.
pub fn complete_copy(path: &Path) -> Result<(), StorageError> {
    let copy = columns(&ProfileStore::open(path)?.connection)?;
    let whole = columns(&ProfileStore::open(Path::new(":memory:"))?.connection)?;
    if !whole.is_subset(&copy) {
        return Err(StorageError::Invalid("The profile copy is damaged".into()));
    }
    Ok(())
}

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
             DELETE FROM device_peers; DELETE FROM device_pieces; DELETE FROM device_positions;
             UPDATE event SET came=NULL; DELETE FROM packages;
             DELETE FROM profile_restores;
             UPDATE managed_accounts SET token='';
             COMMIT; VACUUM;",
        )?;
        counts(&target)
    }

    /// Replaces everything in this profile by a checked copy, or changes nothing. Installed
    /// languages and the school accounts with their sign-in belong to this device and stay. `previous` names the copy
    /// of the replaced profile.
    pub fn replace_from(
        &mut self,
        path: &Path,
        previous: &str,
    ) -> Result<BackupCounts, StorageError> {
        // Opening checks its version before it replaces anything.
        let mut staged = ProfileStore::open(path)?;
        let packages = self.package_manifests()?;
        let mut statement = self.connection.prepare(
            "SELECT id,issuer,subject,token,policy,detail FROM managed_accounts ORDER BY rowid",
        )?;
        let accounts = statement
            .query_map([], |r| (0..6).map(|column| r.get(column)).collect())?
            .collect::<Result<Vec<Vec<Value>>, _>>()?;
        drop(statement);
        let tx = staged.connection.transaction()?;
        tx.execute("DELETE FROM packages", [])?;
        for (id, manifest) in packages {
            tx.execute(
                "INSERT INTO packages(id,manifest) VALUES(?1,?2)",
                params![id, manifest],
            )?;
        }
        for account in accounts {
            // A row that is there is not replaced: its assignments would go with it.
            tx.execute(
                "INSERT INTO managed_accounts(id,issuer,subject,token,policy,detail) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(id) DO UPDATE SET token=excluded.token,policy=excluded.policy,detail=excluded.detail",
                params_from_iter(account),
            )?;
        }
        // This device goes back in time. What it does from here on is another history than the one
        // it already gave to other devices, so it takes another name.
        tx.execute("UPDATE here SET name=lower(hex(randomblob(8))),next=1", [])?;
        tx.execute("DELETE FROM profile_restores", [])?;
        tx.execute("INSERT INTO profile_restores(copy) VALUES(?1)", [previous])?;
        tx.commit()?;
        copy(&staged.connection, &mut self.connection)?;
        self.names = crate::events::open(&self.connection)?;
        counts(&self.connection)
    }

    /// The copy of the profile that the last restore replaced.
    pub fn replaced_copy(&self) -> Result<Option<String>, StorageError> {
        Ok(self
            .connection
            .query_row("SELECT copy FROM profile_restores", [], |r| r.get(0))
            .optional()?)
    }
}

/// Checks a copy without changing it: made by this version, undamaged, and a profile at all.
pub fn check_copy(path: &Path) -> Result<BackupCounts, StorageError> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    check_version(&db, version)?;
    // A trigger or view that mLearn does not make could change what is read or written later.
    if !programs(&db)?.is_subset(&programs(
        &ProfileStore::open(Path::new(":memory:"))?.connection,
    )?) {
        return Err(StorageError::Invalid("The profile copy is damaged".into()));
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
        answers: count("answered")?,
        links: count("state WHERE now<>'untracked'")?,
        documents: count("documents")?,
        media: count("authored_media")?,
    })
}
