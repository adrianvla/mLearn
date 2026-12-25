//! What language packages said about cards and items, so that opening the app does not ask them
//! all again. A file of its own beside the profile: it is in no backup and no sync, and it can
//! be deleted at any time.
use crate::StorageError;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::{path::Path, time::Duration};

pub struct BrainCache {
    connection: Connection,
}

fn prepared(path: &Path, version: &str) -> Result<Connection, StorageError> {
    let connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    // Losing the last writes only means asking a package again.
    connection.pragma_update(None, "synchronous", "OFF")?;
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS version(name TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS said(
            kind TEXT NOT NULL,subject TEXT NOT NULL,stamp TEXT NOT NULL,answer TEXT NOT NULL,
            PRIMARY KEY(kind,subject)) WITHOUT ROWID;",
    )?;
    let sql = "SELECT name FROM version";
    let made_by: Option<String> = connection.query_row(sql, [], |row| row.get(0)).optional()?;
    if made_by.as_deref() != Some(version) {
        connection.execute_batch("DELETE FROM version; DELETE FROM said;")?;
        connection.execute("INSERT INTO version VALUES(?1)", [version])?;
    }
    Ok(connection)
}

impl BrainCache {
    /// `version` names everything outside the packages that the answers depend on. What another
    /// version left, or a damaged file, is thrown away.
    pub fn open(path: &Path, version: &str) -> Result<Self, StorageError> {
        let connection = match prepared(path, version) {
            Ok(connection) => connection,
            Err(_) => {
                for end in ["", "-wal", "-shm"] {
                    let mut file = path.as_os_str().to_owned();
                    file.push(end);
                    // A file that cannot be removed fails again right below.
                    let _ = std::fs::remove_file(file);
                }
                prepared(path, version)?
            }
        };
        Ok(Self { connection })
    }

    /// Nothing if it was never asked, or if the subject or its package changed since.
    pub fn get<T: DeserializeOwned>(
        &self,
        kind: &str,
        subject: &str,
        stamp: &str,
    ) -> Result<Option<T>, StorageError> {
        let answer: Option<String> = self
            .connection
            .prepare_cached("SELECT answer FROM said WHERE kind=?1 AND subject=?2 AND stamp=?3")?
            .query_row([kind, subject, stamp], |row| row.get(0))
            .optional()?;
        Ok(answer.and_then(|answer| serde_json::from_str(&answer).ok()))
    }

    pub fn forget(&self, kind: &str, subject: &str) -> Result<(), StorageError> {
        self.connection.execute(
            "DELETE FROM said WHERE kind=?1 AND subject=?2",
            [kind, subject],
        )?;
        Ok(())
    }

    pub fn put(
        &self,
        kind: &str,
        subject: &str,
        stamp: &str,
        answer: &impl Serialize,
    ) -> Result<(), StorageError> {
        self.connection
            .prepare_cached("INSERT OR REPLACE INTO said VALUES(?1,?2,?3,?4)")?
            .execute(params![
                kind,
                subject,
                stamp,
                serde_json::to_string(answer)?
            ])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_answers_for_the_same_versions_and_survives_damage() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("cache");
        let ask = |version: &str, stamp: &str| -> Option<String> {
            let cache = BrainCache::open(&path, version).unwrap();
            cache.get("question", "card", stamp).unwrap()
        };
        let save = || {
            let cache = BrainCache::open(&path, "rule-1").unwrap();
            cache
                .put("question", "card", "release-1", &"asked")
                .unwrap();
        };
        save();
        assert_eq!(ask("rule-1", "release-1").as_deref(), Some("asked"));
        assert_eq!(ask("rule-1", "release-2"), None);
        assert_eq!(ask("rule-2", "release-1"), None);
        assert_eq!(ask("rule-1", "release-1"), None);
        save();
        std::fs::write(&path, "not a database, and long enough to be read as one").unwrap();
        assert_eq!(ask("rule-1", "release-1"), None);
        save();
        assert_eq!(ask("rule-1", "release-1").as_deref(), Some("asked"));
    }
}
