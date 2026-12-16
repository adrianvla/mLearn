//! The mLearn 2 knowledge journal (`knowledge-history.sqlite3`, mlearn-ts 39c83e89
//! `knowledgeHistoryStore.ts`): append-only rows of one JSON event each, keyed by
//! `<language>:<sha256 of the word>`. A staged copy is opened read-only.
use crate::StorageError;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

const EVENT_BYTES: usize = 65_536;

/// Journal rows in journal order (time, then sequence). A journal with more than `limit` rows is
/// rejected, not truncated; an oversized row is skipped and counted.
pub struct JournalRows {
    pub events: Vec<(String, String)>,
    pub oversized: u32,
    pub compacted: bool,
}

pub fn read_v2_journal(path: &Path, limit: usize) -> Result<JournalRows, StorageError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.pragma_update(None, "query_only", true)?;
    db.pragma_update(None, "trusted_schema", false)?;
    let mut compacted = false;
    for (table, query) in [
        ("archives", "SELECT EXISTS(SELECT 1 FROM archives)"),
        ("attempt_index", "SELECT EXISTS(SELECT 1 FROM attempt_index)"),
        ("bucket_recs", "SELECT EXISTS(SELECT 1 FROM bucket_recs)"),
    ] {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
            [table],
            |r| r.get(0),
        )?;
        if exists && db.query_row(query, [], |r| r.get(0))? {
            compacted = true;
            break;
        }
    }
    let mut statement = db
        .prepare(
            "SELECT CASE WHEN length(CAST(key AS BLOB))<=512 THEN key END,
                    CASE WHEN length(CAST(json AS BLOB))<=?2 THEN json END
             FROM rows ORDER BY t,seq LIMIT ?1",
        )
        .map_err(|_| StorageError::Invalid("This is not an mLearn 2 knowledge history".into()))?;
    let mut rows = statement.query([limit.saturating_add(1) as i64, EVENT_BYTES as i64])?;
    let (mut events, mut oversized) = (Vec::new(), 0);
    let mut count = 0;
    while let Some(row) = rows.next()? {
        if count == limit {
            return Err(StorageError::Invalid("The knowledge history holds more events than one import accepts".into()));
        }
        count += 1;
        let (Some(key), Some(json)) = (row.get(0)?, row.get(1)?) else {
            oversized += 1;
            continue;
        };
        events.push((key, json));
    }
    Ok(JournalRows { events, oversized, compacted })
}
