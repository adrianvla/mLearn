//! Meetings that are not over yet. They are no history: one becomes an event when it ends, or
//! when the app starts again after it was ended in the middle of one.
use crate::{ProfileStore, StorageError};
use mlearn_core::{MeetingReport, history::EventId};
use rusqlite::{Connection, params};

pub(super) fn create(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS kept_meeting(
            id TEXT PRIMARY KEY NOT NULL, body TEXT NOT NULL) WITHOUT ROWID;",
    )?;
    Ok(())
}

pub(super) fn drop(db: &Connection, id: &EventId) -> Result<(), StorageError> {
    db.prepare_cached("DELETE FROM kept_meeting WHERE id=?1")?
        .execute([id.as_str()])?;
    Ok(())
}

impl ProfileStore {
    /// Keeps a meeting as far as it went, in place of what was kept of it before. One that was
    /// already saved stays as it is.
    pub fn keep_meeting(&self, id: &EventId, meeting: &MeetingReport) -> Result<(), StorageError> {
        self.connection
            .prepare_cached(
                "INSERT INTO kept_meeting(id,body)
                 SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM event WHERE id=?1)
                 ON CONFLICT(id) DO UPDATE SET body=excluded.body",
            )?
            .execute(params![id.as_str(), serde_json::to_string(meeting)?])?;
        Ok(())
    }

    pub fn kept_meetings(&self) -> Result<Vec<MeetingReport>, StorageError> {
        let mut kept = self
            .connection
            .prepare("SELECT body FROM kept_meeting ORDER BY id")?;
        let rows = kept.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|body| Ok(serde_json::from_str(&body?)?)).collect()
    }
}
