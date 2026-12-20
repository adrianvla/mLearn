//! Archive v1: UTF-8 JSON arrays, one month per bounded zstd frame. Nested
//! documents stay strings so even unknown extension fields survive byte-for-byte.
use crate::{ProfileStore, StorageError};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

const MAX_RAW: usize = 4 * 1024 * 1024;
const SOURCE: &str = "
 SELECT strftime('%Y-%m',a.created_at,'unixepoch'),a.sequence,
 json_object('sequence',a.sequence,'id',a.id,'session_id',a.session_id,
   'encounter_id',a.encounter_id,'active',a.active,'response',a.response,
   'conditions',a.conditions,'previous_schedule',a.previous_schedule,
   'restored',a.restored,'created_at',a.created_at,
   'revision',l.revision,'direction',l.direction,'contract',l.contract,
   'material',l.material,'probe',l.probe,'purpose',l.purpose,
   'capture',(SELECT json_object('id',c.id,'command_id',c.command_id,'response',c.response,
      'outcome',c.outcome,'conditions',c.conditions) FROM review_captures c WHERE c.encounter_id=a.encounter_id),
   'observations',(SELECT json_group_array(json_object('attempt_id',o.attempt_id,
      'row_id',o.row_id,'package_id',o.package_id,'target_id',o.target_id,
      'capability',o.capability,'grade',o.grade,'assessed',o.assessed) ORDER BY o.row_id)
      FROM review_observations o WHERE o.attempt_id=a.id))
 FROM review_attempts a JOIN history_live l ON l.sequence=a.sequence
 WHERE a.session_id IN history_batch ORDER BY a.sequence";

fn codec(error: std::io::Error) -> StorageError {
    StorageError::Invalid(format!("Review archive codec: {error}"))
}

fn decode(db: &Connection, id: i64) -> Result<Vec<u8>, StorageError> {
    let (hash, data): (Vec<u8>, Vec<u8>) = db.query_row(
        "SELECT digest,payload FROM history_blocks WHERE id=?1 AND length(payload)<=8388608",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let raw = zstd::bulk::decompress(&data, MAX_RAW).map_err(codec)?;
    if Sha256::digest(&raw).as_slice() != hash {
        return Err(StorageError::Invalid(
            "Review archive checksum mismatch".into(),
        ));
    }
    Ok(raw)
}

impl ProfileStore {
    /// Stream verified lossless blocks to a native exporter without paging
    /// unbounded history through the renderer. Cursor starts at zero.
    pub fn review_archive_after(&self, after: i64) -> Result<Option<(i64, Vec<u8>)>, StorageError> {
        let next = self
            .connection
            .query_row(
                "SELECT id FROM history_blocks WHERE id>?1 ORDER BY id LIMIT 1",
                [after],
                |r| r.get(0),
            )
            .optional()?;
        next.map(|id| Ok((id, decode(&self.connection, id)?)))
            .transpose()
    }
}

fn flush(db: &Connection, month: &str, first: i64, raw: &mut Vec<u8>) -> Result<(), StorageError> {
    raw.push(b']');
    let payload = zstd::bulk::compress(raw, 5).map_err(codec)?;
    db.execute(
        "INSERT INTO history_blocks(month,first_sequence,digest,payload) VALUES(?1,?2,?3,?4)",
        params![month, first, Sha256::digest(&raw).to_vec(), payload],
    )?;
    let block = db.last_insert_rowid();
    let decoded = decode(db, block)?;
    if decoded != *raw {
        return Err(StorageError::Invalid(
            "Review archive changed during write".into(),
        ));
    }
    // The searchable projection is built from the persisted frame, not the
    // source table. Corrections and captures are interpreted exactly as in M13.
    let json = std::str::from_utf8(&decoded).map_err(|e| StorageError::Invalid(e.to_string()))?;
    db.execute(
        "INSERT INTO history_replay
         SELECT o.value->>'package_id',o.value->>'target_id',o.value->>'capability',
           a.value->>'revision',a.value->>'direction',a.value->>'contract',
           a.value->>'sequence',o.value->>'row_id',a.value->>'created_at',o.value->>'assessed',
           coalesce(json_type(a.value->>'response','$.captureId')='text',0),?2
         FROM json_each(?1) a JOIN json_each(a.value,'$.observations') o
         WHERE a.value->>'active'=1 AND o.value->>'assessed' IS NOT NULL",
        (json, block),
    )?;
    raw.clear();
    Ok(())
}

pub(crate) fn stage(db: &Connection) -> Result<(), StorageError> {
    let mut stmt = db.prepare(SOURCE)?;
    let mut rows = stmt.query([])?;
    let mut raw = Vec::new();
    let mut first = 0;
    let mut month = String::new();
    let mut count = 0_i64;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let record: String = row.get(2)?;
        if record.len() + 2 > MAX_RAW {
            return Err(StorageError::Invalid(
                "Review record exceeds block bound".into(),
            ));
        }
        if !raw.is_empty() && (month != key || raw.len() + record.len() + 2 > MAX_RAW) {
            flush(db, &month, first, &mut raw)?;
        }
        if raw.is_empty() {
            first = row.get(1)?;
            month = key;
            raw.push(b'[');
        } else {
            raw.push(b',');
        }
        raw.extend_from_slice(record.as_bytes());
        count += 1;
    }
    if !raw.is_empty() {
        flush(db, &month, first, &mut raw)?;
    }
    let expected: i64 = db.query_row(
        "SELECT count(*) FROM review_attempts WHERE session_id IN history_batch",
        [],
        |r| r.get(0),
    )?;
    if count != expected {
        return Err(StorageError::Invalid(
            "Incomplete Review admission history".into(),
        ));
    }
    Ok(())
}
