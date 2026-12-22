//! Paired devices and the device journal: every admitted learner command, in admission
//! order, with a Lamport device clock. Sync replays these commands on the peer; it never
//! copies projections.
use crate::{ProfileStore, StorageError, material_validation::bounded};
use mlearn_core::{
    ClaimChange, DeviceConflict, DeviceConflictKind, DeviceConflictReason, DevicePeer, MaterialContent,
    MaterialId, ReviewAdmission, ReviewCommand, ReviewStart,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Largest clock both ends represent exactly (JavaScript-safe integer).
const LAST_CLOCK: i64 = 9_007_199_254_740_991;
const BATCH_ENTRIES: usize = 16;
const BATCH_BYTES: usize = 160 * 1024;

pub(crate) fn migrate(tx: &Connection) -> Result<(), StorageError> {
    // Existing Material, removals and claims enter the journal so a first pairing carries
    // them. Review history recorded before this step has no replayable commands and stays local.
    tx.execute_batch("
        CREATE TABLE IF NOT EXISTS device_peers(
            id TEXT PRIMARY KEY, secret BLOB NOT NULL CHECK(length(secret)=32),
            joined INTEGER NOT NULL CHECK(joined IN (0,1)), last_sync INTEGER,
            sent INTEGER NOT NULL DEFAULT 0, relayed INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS device_relay(id INTEGER PRIMARY KEY CHECK(id=1), address TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS device_journal(
            sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL, command_id TEXT NOT NULL,
            payload TEXT NOT NULL, clock INTEGER NOT NULL, target TEXT, origin TEXT,
            UNIQUE(kind, command_id));
        CREATE INDEX IF NOT EXISTS device_journal_target ON device_journal(target, clock, command_id) WHERE target IS NOT NULL;
        CREATE INDEX IF NOT EXISTS device_journal_clock ON device_journal(clock);
        CREATE TABLE IF NOT EXISTS device_conflicts(
            command_id TEXT PRIMARY KEY, kind TEXT NOT NULL, reason TEXT NOT NULL, at INTEGER NOT NULL);
        INSERT OR IGNORE INTO device_journal(kind,command_id,payload,clock,target)
            SELECT 'material_put','snapshot:'||id,
                json_object('id',id,'content',json(content),'excluded',json(CASE excluded WHEN 0 THEN 'false' ELSE 'true' END)),
                1,'material:'||id FROM materials ORDER BY id;
        INSERT OR IGNORE INTO device_journal(kind,command_id,payload,clock,target)
            SELECT 'material_remove','snapshot:'||id,json_object('id',id),1,'material:'||id
            FROM material_removals ORDER BY id;
        INSERT OR IGNORE INTO device_journal(kind,command_id,payload,clock,target)
            SELECT 'claim',command_id,
                json_object('key',json(json_extract(projection,'$.key')),
                    'claim',json(CASE json_type(projection,'$.claim') WHEN 'true' THEN 'true' WHEN 'false' THEN 'false' ELSE 'null' END),
                    'commandId',command_id),
                1+rowid,json(json_extract(projection,'$.key')) FROM claim_receipts ORDER BY rowid;
    ")?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Claim,
    MaterialPut,
    MaterialRemove,
    ReviewStart,
    Review,
}

impl EntryKind {
    fn name(self) -> Result<String, StorageError> {
        label(self)
    }
    fn conflict(self) -> DeviceConflictKind {
        match self {
            Self::Claim => DeviceConflictKind::Knowledge,
            Self::MaterialPut | Self::MaterialRemove => DeviceConflictKind::Material,
            Self::ReviewStart | Self::Review => DeviceConflictKind::Review,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub kind: EntryKind,
    pub command_id: String,
    pub payload: Value,
    pub clock: i64,
}

impl JournalEntry {
    /// A received claim; its package still validates the target before admission.
    pub fn claim(&self) -> Result<ClaimChange, StorageError> {
        let change: ClaimChange = serde_json::from_value(self.payload.clone())?;
        if self.kind != EntryKind::Claim || change.command_id != self.command_id {
            return Err(StorageError::Invalid("Claim entry does not match its command".into()));
        }
        Ok(change)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterialPut {
    id: MaterialId,
    content: MaterialContent,
    excluded: bool,
}
#[derive(Deserialize)]
struct ReviewStarted {
    start: ReviewStart,
    admissions: Vec<ReviewAdmission>,
    now: i64,
}
#[derive(Deserialize)]
struct ReviewApplied {
    command: ReviewCommand,
    admissions: Vec<ReviewAdmission>,
    now: i64,
}

/// Origin of a command being admitted: None for this device, Some((clock, peer)) when received.
pub type Origin<'a> = Option<(i64, &'a str)>;

pub(crate) fn append(
    tx: &Connection,
    kind: EntryKind,
    command_id: &str,
    payload: &Value,
    target: Option<&str>,
    origin: Origin<'_>,
) -> Result<(), StorageError> {
    let clock = match origin {
        Some((clock, _)) => clock,
        None => tx.query_row("SELECT coalesce(max(clock),0)+1 FROM device_journal", [], |r| r.get(0))?,
    };
    tx.execute(
        "INSERT INTO device_journal(kind,command_id,payload,clock,target,origin) VALUES(?1,?2,?3,?4,?5,?6)",
        params![kind.name()?, command_id, payload.to_string(), clock, target, origin.map(|(_, peer)| peer)],
    )?;
    Ok(())
}

/// Last writer wins per target: a later clock, ties broken by command identity.
pub(crate) fn newest(tx: &Connection, target: &str, origin: Origin<'_>, command_id: &str) -> Result<bool, StorageError> {
    let Some((clock, _)) = origin else { return Ok(true) };
    if !(1..=LAST_CLOCK).contains(&clock) {
        return Err(StorageError::Invalid("Invalid device clock".into()));
    }
    Ok(tx.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM device_journal WHERE target=?1 AND (clock,command_id)>(?2,?3))",
        params![target, clock, command_id],
        |r| r.get(0),
    )?)
}

pub(crate) fn record_conflict(
    db: &Connection,
    kind: EntryKind,
    command_id: &str,
    reason: DeviceConflictReason,
) -> Result<(), StorageError> {
    db.execute(
        "INSERT OR REPLACE INTO device_conflicts(command_id,kind,reason,at) VALUES(?1,?2,?3,unixepoch())",
        params![command_id, label(kind.conflict())?, label(reason)?],
    )?;
    db.execute(
        "DELETE FROM device_conflicts WHERE rowid NOT IN (SELECT rowid FROM device_conflicts ORDER BY at DESC,rowid DESC LIMIT 100)",
        [],
    )?;
    Ok(())
}

fn label(value: impl Serialize) -> Result<String, StorageError> {
    match serde_json::to_value(value)? {
        Value::String(text) => Ok(text),
        _ => Err(StorageError::Invalid("Unnamed device label".into())),
    }
}

fn reason(error: &StorageError) -> Option<DeviceConflictReason> {
    match error {
        StorageError::Conflict => Some(DeviceConflictReason::Diverged),
        StorageError::Invalid(_) | StorageError::Json(_) => Some(DeviceConflictReason::Unavailable),
        StorageError::Sql(rusqlite::Error::SqliteFailure(failure, _))
            if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Some(DeviceConflictReason::Unavailable)
        }
        StorageError::Sql(_) => None,
    }
}

impl ProfileStore {
    pub fn device_peers(&self) -> Result<Vec<DevicePeer>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT id,datetime(last_sync,'unixepoch') FROM device_peers ORDER BY rowid DESC LIMIT 128",
        )?;
        Ok(stmt
            .query_map([], |r| Ok(DevicePeer { id: r.get(0)?, last_sync: r.get(1)? }))?
            .collect::<Result<_, _>>()?)
    }

    pub fn device_conflicts(&self) -> Result<Vec<DeviceConflict>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT kind,reason,datetime(at,'unixepoch') FROM device_conflicts ORDER BY at DESC,rowid DESC LIMIT 20",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?)))?
            .collect::<Result<Vec<(String, String, String)>, _>>()?;
        rows.into_iter()
            .map(|(kind, reason, at)| {
                Ok(DeviceConflict {
                    kind: serde_json::from_value(Value::String(kind))?,
                    reason: serde_json::from_value(Value::String(reason))?,
                    at,
                })
            })
            .collect()
    }

    /// The pairing key's digest is the peer identity both devices derive independently.
    /// `joined` is the side that entered the PIN; the two sides use opposite relay mailboxes.
    pub fn pair_device(&self, id: &str, key: &[u8], joined: bool) -> Result<(), StorageError> {
        if id != format!("{:x}", Sha256::digest(key))
            || self.connection.execute(
                "INSERT INTO device_peers(id,secret,joined) SELECT ?1,?2,?3 WHERE (SELECT count(*) FROM device_peers)<128",
                params![id, key, joined],
            )? != 1
        {
            return Err(StorageError::Invalid("Cannot add device".into()));
        }
        Ok(())
    }

    pub fn device_key(&self, id: &str) -> Result<(Vec<u8>, bool), StorageError> {
        Ok(self.connection.query_row(
            "SELECT secret,joined FROM device_peers WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    pub fn device_relay(&self) -> Result<Option<String>, StorageError> {
        Ok(self
            .connection
            .query_row("SELECT address FROM device_relay WHERE id=1", [], |r| r.get(0))
            .optional()?)
    }

    pub fn set_device_relay(&self, address: Option<&str>) -> Result<(), StorageError> {
        match address {
            Some(address) => {
                bounded(address, 256)?;
                self.connection.execute(
                    "INSERT INTO device_relay(id,address) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET address=excluded.address",
                    [address],
                )?;
            }
            None => {
                self.connection.execute("DELETE FROM device_relay", [])?;
            }
        }
        Ok(())
    }

    pub fn unpair_device(&self, id: &str) -> Result<(), StorageError> {
        self.connection.execute("DELETE FROM device_peers WHERE id=?1", [id])?;
        Ok(())
    }

    /// Each route keeps its own cursor: a relay that drops a mailbox never hides
    /// commands from the next direct sync, and admission is idempotent.
    pub fn device_batch(&self, peer: &str, relay: bool) -> Result<(i64, Vec<JournalEntry>), StorageError> {
        let mut stmt = self.connection.prepare(if relay {
            "SELECT sequence,kind,command_id,payload,clock FROM device_journal
             WHERE sequence>(SELECT relayed FROM device_peers WHERE id=?1) AND (origin IS NULL OR origin<>?1)
             ORDER BY sequence LIMIT ?2"
        } else {
            "SELECT sequence,kind,command_id,payload,clock FROM device_journal
             WHERE sequence>(SELECT sent FROM device_peers WHERE id=?1) AND (origin IS NULL OR origin<>?1)
             ORDER BY sequence LIMIT ?2"
        })?;
        let mut rows = stmt.query(params![peer, BATCH_ENTRIES as i64])?;
        let (mut end, mut bytes, mut batch) = (0, 0, Vec::new());
        while let Some(row) = rows.next()? {
            let payload: String = row.get(3)?;
            if !batch.is_empty() && bytes + payload.len() > BATCH_BYTES {
                break;
            }
            bytes += payload.len();
            end = row.get(0)?;
            batch.push(JournalEntry {
                kind: serde_json::from_value(Value::String(row.get(1)?))?,
                command_id: row.get(2)?,
                payload: serde_json::from_str(&payload)?,
                clock: row.get(4)?,
            });
        }
        Ok((end, batch))
    }

    pub fn acknowledge_device(&self, peer: &str, end: i64, relay: bool) -> Result<(), StorageError> {
        self.connection.execute(
            if relay {
                "UPDATE device_peers SET relayed=max(relayed,?2) WHERE id=?1"
            } else {
                "UPDATE device_peers SET sent=max(sent,?2) WHERE id=?1"
            },
            params![peer, end],
        )?;
        Ok(())
    }

    pub fn device_synced(&self, peer: &str) -> Result<(), StorageError> {
        self.connection
            .execute("UPDATE device_peers SET last_sync=unixepoch() WHERE id=?1", [peer])?;
        Ok(())
    }

    pub fn device_known(&self, entry: &JournalEntry) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM device_journal WHERE kind=?1 AND command_id=?2)",
            params![entry.kind.name()?, entry.command_id],
            |r| r.get(0),
        )?)
    }

    pub fn device_unavailable(&self, entry: &JournalEntry) -> Result<(), StorageError> {
        record_conflict(&self.connection, entry.kind, &entry.command_id, DeviceConflictReason::Unavailable)
    }

    pub fn receive_entry(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        bounded(&entry.command_id, 128)?;
        if !(1..=LAST_CLOCK).contains(&entry.clock) {
            return Err(StorageError::Invalid("Invalid device clock".into()));
        }
        if self.device_known(entry)? {
            return Ok(());
        }
        let origin = Some((entry.clock, peer));
        let outcome = match entry.kind {
            EntryKind::Claim => Err(StorageError::Invalid(
                "Claims are admitted through their language package".into(),
            )),
            EntryKind::MaterialPut | EntryKind::MaterialRemove => self.receive_material(entry, peer),
            EntryKind::ReviewStart => serde_json::from_value::<ReviewStarted>(entry.payload.clone())
                .map_err(StorageError::from)
                .and_then(|started| {
                    if started.start.command_id != entry.command_id || started.admissions.len() > 1024 {
                        return Err(StorageError::Invalid("Review start does not match its command".into()));
                    }
                    self.review_start_from(&started.start, &started.admissions, started.now, origin)
                        .map(drop)
                }),
            EntryKind::Review => serde_json::from_value::<ReviewApplied>(entry.payload.clone())
                .map_err(StorageError::from)
                .and_then(|applied| {
                    if crate::review_receipts::identity(&applied.command).0 != entry.command_id
                        || applied.admissions.len() > 1024
                    {
                        return Err(StorageError::Invalid("Review entry does not match its command".into()));
                    }
                    self.review_mutate(&applied.command, &applied.admissions, applied.now, origin)
                        .map(drop)
                }),
        };
        match outcome {
            Ok(()) => Ok(()),
            Err(error) => match reason(&error) {
                Some(reason) => record_conflict(&self.connection, entry.kind, &entry.command_id, reason),
                None => Err(error),
            },
        }
    }

    /// Removal is a tombstone: it wins over any edit, and an edit never resurrects it.
    /// Concurrent edits keep the newest by device clock.
    fn receive_material(&mut self, entry: &JournalEntry, peer: &str) -> Result<(), StorageError> {
        let origin = Some((entry.clock, peer));
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let id: MaterialId = serde_json::from_value(entry.payload["id"].clone())?;
        bounded(&id.0, 512)?;
        let target = format!("material:{}", id.0);
        let removed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM material_removals WHERE id=?1)",
            [&id.0],
            |r| r.get(0),
        )?;
        let current: Option<u32> = tx
            .query_row("SELECT revision FROM materials WHERE id=?1", [&id.0], |r| r.get(0))
            .optional()?;
        let next = |revision: u32| {
            revision
                .checked_add(1)
                .ok_or_else(|| StorageError::Invalid("Material revision exhausted".into()))
        };
        match entry.kind {
            EntryKind::MaterialRemove => match current {
                Some(revision) => {
                    // Edits made here that the remover had not seen yet (clock not before its own) are lost to the
                    // tombstone; list each so the learner learns their change is gone.
                    let mut lost = tx.prepare(
                        "SELECT command_id FROM device_journal
                         WHERE target=?1 AND kind=?2 AND origin IS NOT ?3 AND clock>=?4",
                    )?;
                    let lost: Vec<String> = lost
                        .query_map(params![target, EntryKind::MaterialPut.name()?, peer, entry.clock], |r| r.get(0))?
                        .collect::<Result<_, _>>()?;
                    for command_id in &lost {
                        record_conflict(&tx, EntryKind::MaterialPut, command_id, DeviceConflictReason::Superseded)?;
                    }
                    crate::material_removal::tombstone(&tx, &id.0, next(revision)?)?
                }
                None if !removed => {
                    tx.execute("INSERT INTO material_removals(id,revision) VALUES(?1,1)", [&id.0])?;
                }
                None => {}
            },
            EntryKind::MaterialPut => {
                let put: MaterialPut = serde_json::from_value(entry.payload.clone())?;
                if put.id != id {
                    return Err(StorageError::Invalid("Material entry does not match its item".into()));
                }
                if removed {
                    // The tombstone already won; the edit is kept as journal history and listed as lost.
                    record_conflict(&tx, entry.kind, &entry.command_id, DeviceConflictReason::Superseded)?;
                } else if !newest(&tx, &target, origin, &entry.command_id)? {
                    record_conflict(&tx, entry.kind, &entry.command_id, DeviceConflictReason::Superseded)?;
                } else if let Some(revision) = current {
                    crate::material::write_revision(&tx, &id.0, next(revision)?, put.excluded, &put.content)?;
                } else {
                    crate::material::insert_material(&tx, &id.0, &put.content, &[])?;
                    if put.excluded {
                        tx.execute("UPDATE materials SET excluded=1 WHERE id=?1", [&id.0])?;
                    }
                }
            }
            EntryKind::Claim | EntryKind::ReviewStart | EntryKind::Review => {
                return Err(StorageError::Invalid("Not a Material entry".into()));
            }
        }
        append(&tx, entry.kind, &entry.command_id, &entry.payload, Some(target.as_str()), origin)?;
        tx.commit()?;
        Ok(())
    }
}
