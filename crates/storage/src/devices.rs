//! Paired devices and the device journal: every admitted learner command, in admission
//! order, with a Lamport device clock. Sync replays these commands on the peer; it never
//! copies projections.
use crate::{
    KnowledgeImport, ProfileStore, StorageError,
    exchange::{ReceivedOrigin, SentOrigin},
    material_validation::bounded,
    review::Received,
    review_answers,
};
use mlearn_core::{
    ClaimChange, DeviceConflict, DeviceConflictKind, DeviceConflictReason, DevicePeer,
    MaterialContent, MaterialId, ReviewAdmission, ReviewCommand, ReviewSchedule, ReviewStart,
    ValidationOutput,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The latest accepted clock, in microseconds (the year 2223). It leaves room below the largest
/// integer both ends represent exactly, so a wrong clock elsewhere never uses up this device's.
const LAST_CLOCK: i64 = 8_000_000_000_000_000;
const DAY: i64 = 86_400_000_000;
const BATCH_ENTRIES: usize = 16;
const BATCH_BYTES: usize = 160 * 1024;
/// Below the 256 KiB transport message, with room for the envelope and the seal.
const MESSAGE_BYTES: usize = 240 * 1024;
/// Quoting text inside a piece at most doubles it.
const PIECE_BYTES: usize = 100 * 1024;
/// Above the largest entry: 1,024 admissions of 128 KiB.
const PIECES: u32 = 2048;
const PIECE: &str = "piece";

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

/// Received changes this device cannot apply. The tables are added without a schema step, so the
/// previous application still opens the profile, and never hold entries in `device_journal`,
/// which that application could not send.
pub(crate) fn prepare(tx: &Connection) -> Result<(), StorageError> {
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS review_receipts_session ON review_receipts(session_id, revision);",
    )?;
    let known: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='device_held')",
        [],
        |r| r.get(0),
    )?;
    if known {
        return journal_imports(tx);
    }
    // Earlier versions forgot which session a refused command belonged to. With a paired device,
    // every session that can still change therefore counts as parted.
    tx.execute_batch("
        CREATE TABLE device_held(
            sequence INTEGER PRIMARY KEY, peer TEXT NOT NULL, kind TEXT NOT NULL, command_id TEXT NOT NULL,
            entry TEXT NOT NULL, session_id TEXT, reason TEXT NOT NULL, at INTEGER NOT NULL,
            UNIQUE(kind, command_id));
        CREATE INDEX device_held_session ON device_held(session_id, sequence) WHERE session_id IS NOT NULL;
        CREATE TABLE device_parted(session_id TEXT PRIMARY KEY);
        CREATE TABLE device_pieces(
            peer TEXT NOT NULL, id TEXT NOT NULL, position INTEGER NOT NULL, data TEXT NOT NULL,
            PRIMARY KEY(peer, id, position));
        CREATE TABLE device_current(peer TEXT PRIMARY KEY);
        CREATE TABLE device_withheld(
            peer TEXT NOT NULL, relay INTEGER NOT NULL, sequence INTEGER NOT NULL, subject TEXT,
            PRIMARY KEY(peer, relay, sequence));
        CREATE TABLE device_imports(
            peer TEXT NOT NULL, relay INTEGER NOT NULL, source TEXT NOT NULL, sequence INTEGER NOT NULL,
            PRIMARY KEY(peer, relay, source));
        INSERT INTO device_parted SELECT id FROM review_sessions
            WHERE EXISTS(SELECT 1 FROM device_peers)
              AND (json_extract(projection,'$.state') NOT IN ('complete','stopped')
                OR json_extract(projection,'$.canUndo')=1);
    ")?;
    journal_imports(tx)
}

/// The previous version imports items without telling the journal. Runs at every start, because
/// the learner may have gone back to that version in between.
fn journal_imports(tx: &Connection) -> Result<(), StorageError> {
    let missing = tx
        .prepare(
            "SELECT id,content,excluded,(SELECT o.origin FROM exchange_origins o
                WHERE o.material_id=materials.id AND o.imported_revision=materials.revision ORDER BY o.origin LIMIT 1)
             FROM materials
             WHERE NOT EXISTS(SELECT 1 FROM device_journal WHERE target='material:'||materials.id) ORDER BY id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<Vec<(String, String, bool, Option<String>)>, _>>()?;
    for (id, content, excluded, origin) in missing {
        let content: MaterialContent = serde_json::from_str(&content)?;
        match origin {
            Some(origin) => {
                ReceivedOrigin::read(tx, &origin)?.journal(tx, &id, &content, excluded)?;
            }
            None => append_import(
                tx,
                &format!("snapshot:{id}"),
                &json!({"id": id, "content": content, "excluded": excluded}),
                &format!("material:{id}"),
            )?,
        }
    }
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
    /// Sent from the imports themselves; never in the journal, which the previous application
    /// could then not send.
    KnowledgeImport,
    /// Where an imported item came from, sent the same way.
    ExchangeOrigin,
}

/// How far a peer has received this device's changes.
#[derive(Clone, Copy, Debug)]
pub enum DeviceCursor {
    Journal(i64),
    Words(i64),
    Origins(i64),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportedWord {
    record: KnowledgeImport,
    imported_at: i64,
}

fn import_command(origin: &str) -> String {
    format!("{:x}", Sha256::digest(origin))
}

impl EntryKind {
    fn name(self) -> Result<String, StorageError> {
        label(self)
    }
    fn conflict(self) -> DeviceConflictKind {
        match self {
            Self::Claim | Self::KnowledgeImport => DeviceConflictKind::Knowledge,
            Self::MaterialPut | Self::MaterialRemove | Self::ExchangeOrigin => {
                DeviceConflictKind::Material
            }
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
            return Err(StorageError::Invalid(
                "Claim entry does not match its command".into(),
            ));
        }
        Ok(change)
    }

    fn session(&self) -> Option<String> {
        match self.kind {
            EntryKind::ReviewStart => serde_json::from_value::<ReviewStarted>(self.payload.clone())
                .ok()
                .map(|started| started.start.session_id.0),
            EntryKind::Review => serde_json::from_value::<ReviewApplied>(self.payload.clone())
                .ok()
                .map(|applied| {
                    crate::review_receipts::identity(&applied.command)
                        .1
                        .0
                        .clone()
                }),
            EntryKind::Claim
            | EntryKind::MaterialPut
            | EntryKind::MaterialRemove
            | EntryKind::KnowledgeImport
            | EntryKind::ExchangeOrigin => None,
        }
    }

    /// Whether the previous application would refuse this entry: a checked answer carries its
    /// result, a message above the transport limit travels in pieces, and an item whose media
    /// file is missing there stops its sync.
    fn needs_current(&self) -> Result<bool, StorageError> {
        Ok(device_messages(std::slice::from_ref(self))?.len() > 1
            || self.payload.get("output").is_some()
            || self.payload["content"]["attachments"]
                .as_array()
                .is_some_and(|attachments| !attachments.is_empty()))
    }

    /// The command a Review entry followed; entries of the previous version do not say.
    fn after(&self) -> Option<&str> {
        self.payload.get("after")?.as_str()
    }

    /// What this entry is about, and what must have arrived before it.
    fn subjects(&self) -> (Option<String>, Vec<String>) {
        let session = self.session().map(|id| format!("session:{id}"));
        let mut needs: Vec<String> = session.iter().cloned().collect();
        match self.kind {
            EntryKind::MaterialPut => {
                let id = self.payload["id"].as_str().unwrap_or_default();
                return (Some(format!("material:{id}")), needs);
            }
            EntryKind::ReviewStart => {
                if let Ok(started) = serde_json::from_value::<ReviewStarted>(self.payload.clone()) {
                    needs.extend(started.admissions.iter().filter_map(|admission| {
                        Some(format!("material:{}", admission.subject.material()?.0.0))
                    }));
                }
            }
            _ => {}
        }
        (session, needs)
    }
}

/// Part of one entry too large for a message. `command_id` is the digest of the whole entry.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Piece {
    kind: String,
    command_id: String,
    position: u32,
    count: u32,
    data: String,
}

/// The transport messages of one batch. The trailing space tells the peer that this version
/// reads pieces and checked answers; the previous one ignores it.
pub fn device_messages(batch: &[JournalEntry]) -> Result<Vec<Vec<u8>>, StorageError> {
    let whole = serde_json::to_string(batch)? + " ";
    if whole.len() <= MESSAGE_BYTES {
        return Ok(vec![whole.into_bytes()]);
    }
    let mut messages = Vec::new();
    for entry in batch {
        let text = serde_json::to_string(entry)?;
        let command_id = format!("{:x}", Sha256::digest(&text));
        let mut parts = Vec::new();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let mut end = rest.len().min(PIECE_BYTES);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            let (part, after) = rest.split_at(end);
            parts.push(part);
            rest = after;
        }
        let count = u32::try_from(parts.len()).unwrap_or(u32::MAX);
        for (position, data) in (0..).zip(parts) {
            let piece = Piece {
                kind: PIECE.into(),
                command_id: command_id.clone(),
                position,
                count,
                data: data.into(),
            };
            messages.push((serde_json::to_string(&[piece])? + " ").into_bytes());
        }
    }
    Ok(messages)
}

/// Whether the peer that sent this message reads pieces and checked answers.
pub fn device_message_current(message: &[u8]) -> bool {
    message.ends_with(b" ")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterialPut {
    id: MaterialId,
    content: MaterialContent,
    excluded: bool,
    /// Where an imported item came from, so that importing it here too finds it.
    exchange: Option<ReceivedOrigin>,
}
#[derive(Deserialize)]
struct ReviewStarted {
    start: ReviewStart,
    admissions: Vec<ReviewAdmission>,
    now: i64,
    exhausted: Option<bool>,
}
#[derive(Deserialize)]
struct ReviewApplied {
    command: ReviewCommand,
    admissions: Vec<ReviewAdmission>,
    now: i64,
    /// The package result of a checked answer; the receiving device never checks it again.
    output: Option<ValidationOutput>,
    schedule: Option<ReviewSchedule>,
    conditions: Option<Value>,
    exhausted: Option<bool>,
}

/// The latest command of a session on this device.
pub(crate) fn latest(db: &Connection, session: &str) -> Result<Option<String>, StorageError> {
    Ok(db
        .query_row(
            "SELECT command_id FROM review_receipts WHERE session_id=?1 ORDER BY revision DESC LIMIT 1",
            [session],
            |r| r.get(0),
        )
        .optional()?)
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
        None => local_clock(tx, kind, target)?,
    };
    tx.execute(
        "INSERT INTO device_journal(kind,command_id,payload,clock,target,origin) VALUES(?1,?2,?3,?4,?5,?6)",
        params![kind.name()?, command_id, payload.to_string(), clock, target, origin.map(|(_, peer)| peer)],
    )?;
    Ok(())
}

/// The time, so that the later of two changes wins. It is always later than what was seen here,
/// including changes that still wait, so that a clock set back changes no order. A clock far ahead
/// is a wrong one: only a change to the same thing, or an answer after such an answer, follows it.
fn local_clock(
    tx: &Connection,
    kind: EntryKind,
    target: Option<&str>,
) -> Result<i64, StorageError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| i64::try_from(time.as_micros()).unwrap_or(0))
        .min(LAST_CLOCK);
    let plausible = now.saturating_add(DAY).min(LAST_CLOCK);
    let seen: i64 = tx.query_row(
        "SELECT max(coalesce((SELECT max(clock) FROM device_journal WHERE clock<=?1),0),
            coalesce((SELECT max(json_extract(entry,'$.clock')) FROM device_held
                WHERE json_extract(entry,'$.clock') BETWEEN 1 AND ?1),0))",
        [plausible],
        |r| r.get(0),
    )?;
    let same: i64 = match (target, kind) {
        (Some(target), _) => last_clock(tx, target)?,
        // The plus keeps SQLite on the clock index; by kind it would read every answer ever given.
        (None, EntryKind::Review) => tx.query_row(
            "SELECT coalesce(max(clock),0) FROM device_journal WHERE clock>?1 AND +kind='review'",
            [plausible],
            |r| r.get(0),
        )?,
        _ => 0,
    };
    Ok(now.max(seen + 1).max(same + 1).min(LAST_CLOCK))
}

fn last_clock(tx: &Connection, target: &str) -> Result<i64, StorageError> {
    Ok(tx.query_row(
        "SELECT coalesce(max(clock),0) FROM device_journal WHERE target=?1",
        [target],
        |r| r.get(0),
    )?)
}

/// Journals a content that was imported. It counts directly after what the item was before, so
/// what the learner changed meanwhile on any device is later and stays.
pub(crate) fn append_import(
    tx: &Connection,
    command_id: &str,
    payload: &Value,
    target: &str,
) -> Result<(), StorageError> {
    tx.execute(
        "INSERT OR IGNORE INTO device_journal(kind,command_id,payload,clock,target) VALUES('material_put',?1,?2,?3,?4)",
        params![
            command_id,
            payload.to_string(),
            (last_clock(tx, target)? + 1).min(LAST_CLOCK),
            target
        ],
    )?;
    Ok(())
}

/// Last writer wins per target: a later clock, ties broken by command identity.
pub(crate) fn newest(
    tx: &Connection,
    target: &str,
    origin: Origin<'_>,
    command_id: &str,
) -> Result<bool, StorageError> {
    let Some((clock, _)) = origin else {
        return Ok(true);
    };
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

fn hold(
    db: &Connection,
    peer: &str,
    kind: &str,
    command_id: &str,
    entry: &str,
    session: Option<&str>,
    reason: DeviceConflictReason,
) -> Result<bool, StorageError> {
    let held = db.execute(
        "INSERT OR IGNORE INTO device_held(peer,kind,command_id,entry,session_id,reason,at)
         VALUES(?1,?2,?3,?4,?5,?6,unixepoch())",
        params![peer, kind, command_id, entry, session, label(reason)?],
    )?;
    Ok(held == 1)
}

fn held(
    db: &Connection,
    filter: &str,
    value: &str,
) -> Result<Vec<(i64, String, JournalEntry)>, StorageError> {
    let mut statement = db.prepare(&format!(
        "SELECT sequence,peer,entry FROM device_held WHERE {filter} ORDER BY sequence"
    ))?;
    let rows = statement
        .query_map([value], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
        })?
        .collect::<Result<Vec<(i64, String, String)>, _>>()?;
    // An entry this version still cannot read stays where it is.
    Ok(rows
        .into_iter()
        .filter_map(|(sequence, peer, entry)| {
            Some((sequence, peer, serde_json::from_str(&entry).ok()?))
        })
        .collect())
}

const HELD_FOLLOWERS: &str = "kind='review' AND json_extract(entry,'$.payload.after')=?1";

/// The first kept command of the branch this one belongs to.
fn branch(db: &Connection, command_id: &str) -> Result<String, StorageError> {
    let mut first = command_id.to_owned();
    loop {
        let before: Option<String> = db
            .query_row(
                "SELECT json_extract(h.entry,'$.payload.after') FROM device_held h
                 WHERE h.kind='review' AND h.command_id=?1 AND EXISTS(SELECT 1 FROM device_held b
                    WHERE b.kind='review' AND b.command_id=json_extract(h.entry,'$.payload.after'))",
                [&first],
                |r| r.get(0),
            )
            .optional()?;
        match before {
            Some(before) => first = before,
            None => return Ok(first),
        }
    }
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
        // The entry names an item, picture or session this device does not have.
        StorageError::Sql(rusqlite::Error::QueryReturnedNoRows) => {
            Some(DeviceConflictReason::Unavailable)
        }
        StorageError::Sql(_) | StorageError::Newer => None,
    }
}

impl ProfileStore {
    pub fn device_peers(&self) -> Result<Vec<DevicePeer>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT id,datetime(last_sync,'unixepoch') FROM device_peers ORDER BY rowid DESC LIMIT 128",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(DevicePeer {
                    id: r.get(0)?,
                    last_sync: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn device_conflicts(&self) -> Result<Vec<DeviceConflict>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT kind,reason,datetime(at,'unixepoch') FROM (
                SELECT kind,reason,at,rowid AS position FROM device_conflicts
                UNION ALL
                SELECT CASE WHEN kind='claim' THEN 'knowledge' WHEN kind IN ('material_put','material_remove') THEN 'material'
                    WHEN kind IN ('review_start','review') THEN 'review' ELSE 'other' END,
                    CASE WHEN sum(reason='diverged')>0 THEN 'diverged' ELSE max(reason) END,
                    max(at),max(sequence) FROM device_held WHERE kind<>'exchange_origin' GROUP BY coalesce(session_id,sequence))
             ORDER BY at DESC,position DESC LIMIT 20",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?))
            })?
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
            .query_row("SELECT address FROM device_relay WHERE id=1", [], |r| {
                r.get(0)
            })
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
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("DELETE FROM device_peers WHERE id=?1", [id])?;
        for table in [
            "device_pieces",
            "device_current",
            "device_withheld",
            "device_imports",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE peer=?1"), [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Each route keeps its own cursor: a relay that drops a mailbox never hides
    /// commands from the next direct sync, and admission is idempotent. While the peer runs the
    /// previous application (`current` is false), entries it cannot read are withheld with the
    /// rest of their session; its first current sync starts again from the earliest of them.
    pub fn device_batch(
        &self,
        peer: &str,
        relay: bool,
        current: bool,
    ) -> Result<(DeviceCursor, Vec<JournalEntry>), StorageError> {
        let cursor = if relay { "relayed" } else { "sent" };
        if current {
            let tx = self.connection.unchecked_transaction()?;
            tx.execute(
                &format!(
                    "UPDATE device_peers SET {cursor}=min({cursor},
                        (SELECT min(sequence)-1 FROM device_withheld WHERE peer=?1 AND relay=?2))
                     WHERE id=?1 AND EXISTS(SELECT 1 FROM device_withheld WHERE peer=?1 AND relay=?2)"
                ),
                params![peer, relay],
            )?;
            tx.execute(
                "DELETE FROM device_withheld WHERE peer=?1 AND relay=?2",
                params![peer, relay],
            )?;
            tx.commit()?;
        }
        let mut stmt = self.connection.prepare(&format!(
            "SELECT sequence,kind,command_id,payload,clock FROM device_journal
             WHERE sequence>(SELECT {cursor} FROM device_peers WHERE id=?1) AND (origin IS NULL OR origin<>?1)
             ORDER BY sequence"
        ))?;
        let mut rows = stmt.query([peer])?;
        let (mut end, mut bytes, mut batch) = (0, 0, Vec::new());
        while batch.len() < BATCH_ENTRIES
            && let Some(row) = rows.next()?
        {
            let payload: String = row.get(3)?;
            let sequence: i64 = row.get(0)?;
            let mut entry = JournalEntry {
                kind: serde_json::from_value(Value::String(row.get(1)?))?,
                command_id: row.get(2)?,
                payload: serde_json::from_str(&payload)?,
                clock: row.get(4)?,
            };
            if entry.kind == EntryKind::Review && entry.after().is_none() {
                entry.payload["after"] = json!(self.preceding(&entry.command_id)?);
            }
            if !current && self.withhold(peer, relay, sequence, &entry)? {
                continue;
            }
            if !batch.is_empty() && bytes + payload.len() > BATCH_BYTES {
                break;
            }
            bytes += payload.len();
            end = sequence;
            batch.push(entry);
        }
        if batch.is_empty() && current {
            return self.import_batch(peer, relay);
        }
        Ok((DeviceCursor::Journal(end), batch))
    }

    /// The command before this one in its session, for one the previous version journaled.
    fn preceding(&self, command_id: &str) -> Result<Option<String>, StorageError> {
        Ok(self
            .connection
            .query_row(
                "SELECT b.command_id FROM review_receipts r JOIN review_receipts b
                    ON b.session_id=r.session_id AND b.revision<r.revision
                 WHERE r.command_id=?1 ORDER BY b.revision DESC LIMIT 1",
                [command_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn import_batch(
        &self,
        peer: &str,
        relay: bool,
    ) -> Result<(DeviceCursor, Vec<JournalEntry>), StorageError> {
        let (end, batch) = self.imports(peer, relay, "words", "knowledge_imports", |origin| {
            Ok(JournalEntry {
                kind: EntryKind::KnowledgeImport,
                command_id: import_command(origin),
                payload: serde_json::to_value(ImportedWord {
                    record: self.knowledge_import(origin)?,
                    imported_at: self.connection.query_row(
                        "SELECT imported_at FROM knowledge_imports WHERE origin=?1",
                        [origin],
                        |r| r.get(0),
                    )?,
                })?,
                clock: 1,
            })
        })?;
        if !batch.is_empty() {
            return Ok((DeviceCursor::Words(end), batch));
        }
        let (end, batch) = self.imports(peer, relay, "origins", "exchange_origins", |origin| {
            Ok(JournalEntry {
                kind: EntryKind::ExchangeOrigin,
                command_id: import_command(&format!("origin:{origin}")),
                payload: serde_json::to_value(SentOrigin::read(&self.connection, origin)?)?,
                clock: 1,
            })
        })?;
        Ok((DeviceCursor::Origins(end), batch))
    }

    fn imports(
        &self,
        peer: &str,
        relay: bool,
        source: &str,
        table: &str,
        entry: impl Fn(&str) -> Result<JournalEntry, StorageError>,
    ) -> Result<(i64, Vec<JournalEntry>), StorageError> {
        let rows = self
            .connection
            .prepare(&format!(
                "SELECT rowid,origin FROM {table}
                 WHERE rowid>coalesce((SELECT sequence FROM device_imports WHERE peer=?1 AND relay=?2 AND source=?3),0)
                 ORDER BY rowid LIMIT ?4"
            ))?
            .query_map(params![peer, relay, source, BATCH_ENTRIES as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<Vec<(i64, String)>, _>>()?;
        let (mut end, mut bytes, mut batch) = (0, 0, Vec::new());
        for (sequence, origin) in rows {
            let entry = entry(&origin)?;
            let size = entry.payload.to_string().len();
            if !batch.is_empty() && bytes + size > BATCH_BYTES {
                break;
            }
            bytes += size;
            end = sequence;
            batch.push(entry);
        }
        Ok((end, batch))
    }

    fn withhold(
        &self,
        peer: &str,
        relay: bool,
        sequence: i64,
        entry: &JournalEntry,
    ) -> Result<bool, StorageError> {
        let (subject, needs) = entry.subjects();
        let mut withheld = entry.needs_current()?;
        for need in needs {
            withheld = withheld
                || self.connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM device_withheld WHERE peer=?1 AND relay=?2 AND subject=?3)",
                    params![peer, relay, need],
                    |r| r.get(0),
                )?;
        }
        if withheld {
            self.connection.execute(
                "INSERT OR IGNORE INTO device_withheld(peer,relay,sequence,subject) VALUES(?1,?2,?3,?4)",
                params![peer, relay, sequence, subject],
            )?;
        }
        Ok(withheld)
    }

    /// Whether the peer's latest message came from a version that reads pieces and checked answers.
    pub fn device_current(&self, peer: &str) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM device_current WHERE peer=?1)",
            [peer],
            |r| r.get(0),
        )?)
    }

    pub fn set_device_current(&self, peer: &str, current: bool) -> Result<(), StorageError> {
        if current {
            self.connection.execute(
                "INSERT OR IGNORE INTO device_current(peer) VALUES(?1)",
                [peer],
            )?;
            return Ok(());
        }
        let tx = self.connection.unchecked_transaction()?;
        if tx.execute("DELETE FROM device_current WHERE peer=?1", [peer])? == 1 {
            // The peer went back to the previous version, which cannot read what already waits in
            // its mailbox and stops there. A position before the first change marks the mailbox.
            tx.execute("UPDATE device_peers SET relayed=-1 WHERE id=?1", [peer])?;
            tx.execute(
                "DELETE FROM device_imports WHERE peer=?1 AND relay=1",
                [peer],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether the peer's mailbox holds messages it can no longer read.
    pub fn relay_restarts(&self, peer: &str) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT relayed<0 FROM device_peers WHERE id=?1",
            [peer],
            |r| r.get(0),
        )?)
    }

    /// The mailbox is empty: everything is posted again, in a form the peer reads.
    pub fn restart_relay(&self, peer: &str) -> Result<(), StorageError> {
        self.connection.execute(
            "UPDATE device_peers SET relayed=0 WHERE id=?1 AND relayed<0",
            [peer],
        )?;
        Ok(())
    }

    /// Joins the pieces of one entry; None until the last one is here. The pieces stay until
    /// `forget_pieces`, so an interrupted admission starts again from them.
    pub fn receive_piece(
        &self,
        peer: &str,
        value: &Value,
    ) -> Result<Option<(String, Value)>, StorageError> {
        let piece: Piece = serde_json::from_value(value.clone())?;
        if piece.kind != PIECE
            || !(1..=PIECES).contains(&piece.count)
            || piece.position >= piece.count
        {
            return Err(StorageError::Invalid(
                "Invalid piece of a device change".into(),
            ));
        }
        bounded(&piece.command_id, 128)?;
        self.connection.execute(
            "INSERT OR REPLACE INTO device_pieces(peer,id,position,data) VALUES(?1,?2,?3,?4)",
            params![peer, piece.command_id, piece.position, piece.data],
        )?;
        let here: u32 = self.connection.query_row(
            "SELECT count(*) FROM device_pieces WHERE peer=?1 AND id=?2",
            [peer, &piece.command_id],
            |r| r.get(0),
        )?;
        if here < piece.count {
            return Ok(None);
        }
        let mut statement = self
            .connection
            .prepare("SELECT data FROM device_pieces WHERE peer=?1 AND id=?2 ORDER BY position")?;
        let text: String = statement
            .query_map([peer, &piece.command_id], |r| r.get::<_, String>(0))?
            .collect::<Result<_, _>>()?;
        if format!("{:x}", Sha256::digest(&text)) != piece.command_id {
            self.forget_pieces(peer, &piece.command_id)?;
            return Err(StorageError::Invalid(
                "The pieces of a device change do not fit together".into(),
            ));
        }
        Ok(Some((piece.command_id, serde_json::from_str(&text)?)))
    }

    pub fn forget_pieces(&self, peer: &str, id: &str) -> Result<(), StorageError> {
        self.connection.execute(
            "DELETE FROM device_pieces WHERE peer=?1 AND id=?2",
            [peer, id],
        )?;
        Ok(())
    }

    pub fn acknowledge_device(
        &self,
        peer: &str,
        end: DeviceCursor,
        relay: bool,
    ) -> Result<(), StorageError> {
        let imports = |source: &str, end: i64| {
            self.connection.execute(
                "INSERT INTO device_imports(peer,relay,source,sequence) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(peer,relay,source) DO UPDATE SET sequence=max(sequence,excluded.sequence)",
                params![peer, relay, source, end],
            )
        };
        match end {
            DeviceCursor::Journal(end) => self.connection.execute(
                if relay {
                    "UPDATE device_peers SET relayed=max(relayed,?2) WHERE id=?1"
                } else {
                    "UPDATE device_peers SET sent=max(sent,?2) WHERE id=?1"
                },
                params![peer, end],
            )?,
            DeviceCursor::Words(end) => imports("words", end)?,
            DeviceCursor::Origins(end) => imports("origins", end)?,
        };
        Ok(())
    }

    pub fn device_synced(&mut self, peer: &str) -> Result<(), StorageError> {
        self.apply_held()?;
        self.connection.execute(
            "UPDATE device_peers SET last_sync=unixepoch() WHERE id=?1",
            [peer],
        )?;
        Ok(())
    }

    pub fn device_known(&self, entry: &JournalEntry) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM device_journal WHERE kind=?1 AND command_id=?2)
                OR EXISTS(SELECT 1 FROM device_held WHERE kind=?1 AND command_id=?2)",
            params![entry.kind.name()?, entry.command_id],
            |r| r.get(0),
        )?)
    }

    /// Keeps a received entry whole. A refused Review command parts its session: later commands
    /// belong to the other device's branch and must not act on this one's answers.
    pub fn hold_entry(
        &mut self,
        peer: &str,
        entry: &JournalEntry,
        reason: DeviceConflictReason,
    ) -> Result<(), StorageError> {
        let session = entry.session();
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let new = hold(
            &tx,
            peer,
            &entry.kind.name()?,
            &entry.command_id,
            &serde_json::to_string(entry)?,
            session.as_deref(),
            reason,
        )?;
        // The answers of another branch count, though its commands never act on this one.
        let mut apart = Vec::new();
        if new && entry.kind == EntryKind::Review && reason == DeviceConflictReason::Diverged {
            apart.push(entry.clone());
        }
        while let Some(entry) = apart.pop() {
            review_answers::elsewhere(&tx, &entry, &branch(&tx, &entry.command_id)?)?;
            for (sequence, _, follower) in held(
                &tx,
                &format!("{HELD_FOLLOWERS} AND reason='unavailable'"),
                &entry.command_id,
            )? {
                tx.execute(
                    "UPDATE device_held SET reason='diverged' WHERE sequence=?1",
                    [sequence],
                )?;
                apart.push(follower);
            }
        }
        if let Some(session) = session
            && entry.after().is_none()
        {
            tx.execute(
                "INSERT OR IGNORE INTO device_parted(session_id) VALUES(?1)",
                [session],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Keeps an entry this version does not understand until a later one does.
    pub fn hold_unknown(&mut self, peer: &str, entry: &Value) -> Result<(), StorageError> {
        let text = entry.to_string();
        let named = |field: &str| {
            entry[field]
                .as_str()
                .filter(|name| (1..=128).contains(&name.len()))
        };
        let digest = format!("{:x}", Sha256::digest(&text));
        hold(
            &self.connection,
            peer,
            named("kind").unwrap_or("unknown"),
            named("commandId").unwrap_or(&digest),
            &text,
            None,
            DeviceConflictReason::Newer,
        )
        .map(drop)
    }

    /// Applies kept entries whose missing item, picture, language or application version has arrived.
    pub fn apply_held(&mut self) -> Result<(), StorageError> {
        self.connection.execute(
            "DELETE FROM device_held WHERE EXISTS(SELECT 1 FROM device_journal j
                WHERE j.kind=device_held.kind AND j.command_id=device_held.command_id)",
            [],
        )?;
        loop {
            let mut progress = false;
            for (sequence, peer, entry) in self.held(
                "reason IN ('unavailable','newer') AND kind NOT IN ('claim','review') AND ?1=''",
                "",
            )? {
                if entry.kind == EntryKind::Claim || self.apply_entry(&peer, &entry).is_err() {
                    continue;
                }
                self.connection
                    .execute("DELETE FROM device_held WHERE sequence=?1", [sequence])?;
                progress = true;
                if let Some(session) = entry.session() {
                    self.rejoin(&session)?;
                }
            }
            if !progress {
                break;
            }
        }
        // Commands a newer version sent may be readable since an update.
        let sessions = self
            .connection
            .prepare("SELECT DISTINCT session_id FROM device_held WHERE kind='review' AND session_id IS NOT NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        for session in sessions {
            self.follow(&session)?;
        }
        Ok(())
    }

    /// Kept claims whose language package may have arrived since; only the runtime can check them.
    pub fn held_claims(&self) -> Result<Vec<(i64, String, JournalEntry)>, StorageError> {
        self.held("kind=?1", "claim")
    }

    pub fn release_held(&self, sequence: i64) -> Result<(), StorageError> {
        self.connection
            .execute("DELETE FROM device_held WHERE sequence=?1", [sequence])?;
        Ok(())
    }

    /// Applies the kept commands that follow the session's latest one, one after another.
    fn follow(&mut self, session: &str) -> Result<(), StorageError> {
        while let Some(last) = latest(&self.connection, session)? {
            let mut next = self.held("json_extract(entry,'$.payload.after')=?1", &last)?;
            next.retain(|(_, _, entry)| entry.session().as_deref() == Some(session));
            let mut applied = false;
            for (sequence, peer, entry) in next {
                match self.apply_entry(&peer, &entry) {
                    Ok(()) => {
                        self.release_held(sequence)?;
                        applied = true;
                        break;
                    }
                    Err(error) => reason(&error).ok_or(error).map(drop)?,
                }
            }
            if !applied {
                return Ok(());
            }
        }
        Ok(())
    }

    /// The start of a kept session was admitted: its commands follow in their own order.
    fn rejoin(&mut self, session: &str) -> Result<(), StorageError> {
        self.connection
            .execute("DELETE FROM device_parted WHERE session_id=?1", [session])?;
        self.follow(session)?;
        for (sequence, peer, entry) in self.held(
            "session_id=?1 AND json_extract(entry,'$.payload.after') IS NULL",
            session,
        )? {
            if let Err(error) = self.apply_entry(&peer, &entry) {
                reason(&error).ok_or(error)?;
                self.connection.execute(
                    "INSERT OR IGNORE INTO device_parted(session_id) VALUES(?1)",
                    [session],
                )?;
                return Ok(());
            }
            self.connection
                .execute("DELETE FROM device_held WHERE sequence=?1", [sequence])?;
        }
        Ok(())
    }

    fn held(
        &self,
        filter: &str,
        value: &str,
    ) -> Result<Vec<(i64, String, JournalEntry)>, StorageError> {
        held(&self.connection, filter, value)
    }

    /// Admits one received entry, or keeps it whole and lists it. Only a failure of this device's
    /// own storage is an error, so no entry can stop the ones behind it.
    pub fn receive_entry(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        if self.device_known(entry)? {
            return Ok(());
        }
        match self.apply_entry(peer, entry) {
            Ok(()) => match entry.session() {
                Some(session) => self.follow(&session),
                None => Ok(()),
            },
            Err(error) => match reason(&error) {
                Some(reason) => self.hold_entry(peer, entry, reason),
                None => Err(error),
            },
        }
    }

    /// Whether a Review command follows the latest one here. Another device's branch, or a change
    /// still missing in between, never acts on this device's answers.
    fn in_order(&self, session: &str, after: &str) -> Result<(), StorageError> {
        if latest(&self.connection, session)?.as_deref() == Some(after) {
            return Ok(());
        }
        let elsewhere: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM review_receipts WHERE command_id=?1)
                OR EXISTS(SELECT 1 FROM device_held WHERE kind='review' AND command_id=?1 AND reason='diverged')",
            [after],
            |r| r.get(0),
        )?;
        Err(if elsewhere {
            StorageError::Conflict
        } else {
            StorageError::Invalid("An earlier change of this session is still missing".into())
        })
    }

    fn apply_entry(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        bounded(&entry.command_id, 128)?;
        if !(1..=LAST_CLOCK).contains(&entry.clock) {
            return Err(StorageError::Invalid("Invalid device clock".into()));
        }
        if entry.kind == EntryKind::Review
            && let Some(session) = entry.session()
        {
            if let Some(after) = entry.after() {
                self.in_order(&session, after)?;
            } else if self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM device_parted WHERE session_id=?1)",
                [session],
                |r| r.get(0),
            )? {
                return Err(StorageError::Conflict);
            }
        }
        let origin = Some((entry.clock, peer));
        match entry.kind {
            EntryKind::Claim => Err(StorageError::Invalid(
                "Claims are admitted through their language package".into(),
            )),
            EntryKind::MaterialPut | EntryKind::MaterialRemove => {
                self.receive_material(entry, peer)
            }
            EntryKind::KnowledgeImport => {
                let word: ImportedWord = serde_json::from_value(entry.payload.clone())?;
                if import_command(&word.record.origin) != entry.command_id {
                    return Err(StorageError::Invalid(
                        "Imported word does not match its command".into(),
                    ));
                }
                self.import_knowledge(&word.record, word.imported_at)
                    .map(drop)
            }
            EntryKind::ExchangeOrigin => {
                serde_json::from_value::<SentOrigin>(entry.payload.clone())?
                    .receive(&self.connection)
            }
            EntryKind::ReviewStart => {
                serde_json::from_value::<ReviewStarted>(entry.payload.clone())
                    .map_err(StorageError::from)
                    .and_then(|started| {
                        if started.start.command_id != entry.command_id
                            || started.admissions.len() > 1024
                        {
                            return Err(StorageError::Invalid(
                                "Review start does not match its command".into(),
                            ));
                        }
                        self.review_start_from(
                            &started.start,
                            &started.admissions,
                            started.now,
                            origin,
                            started.exhausted.unwrap_or(false),
                        )
                        .map(drop)
                    })
            }
            EntryKind::Review => serde_json::from_value::<ReviewApplied>(entry.payload.clone())
                .map_err(StorageError::from)
                .and_then(|applied| {
                    if crate::review_receipts::identity(&applied.command).0 != entry.command_id
                        || applied.admissions.len() > 1024
                    {
                        return Err(StorageError::Invalid(
                            "Review entry does not match its command".into(),
                        ));
                    }
                    let received = Received {
                        schedule: applied.schedule,
                        conditions: applied.conditions,
                        exhausted: applied.exhausted,
                    };
                    match &applied.output {
                        Some(output) => self.review_capture_from(
                            &applied.command,
                            output,
                            origin,
                            Some(&received),
                        ),
                        None => self.review_mutate(
                            &applied.command,
                            &applied.admissions,
                            applied.now,
                            origin,
                            Some(&received),
                        ),
                    }
                    .map(drop)
                }),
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
            .query_row("SELECT revision FROM materials WHERE id=?1", [&id.0], |r| {
                r.get(0)
            })
            .optional()?;
        let next = |revision: u32| {
            revision
                .checked_add(1)
                .ok_or_else(|| StorageError::Invalid("Material revision exhausted".into()))
        };
        match entry.kind {
            EntryKind::MaterialRemove => match current {
                Some(revision) => {
                    // Edits made here that the remover had not seen yet are lost to the tombstone;
                    // list each so the learner learns their change is gone. The remover names the
                    // last change it saw; the previous version did not, and numbered by count.
                    let seen: Option<i64> = tx
                        .query_row(
                            "SELECT sequence FROM device_journal WHERE target=?1 AND command_id=?2",
                            params![target, entry.after()],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let mut lost = tx.prepare(
                        "SELECT command_id FROM device_journal WHERE target=?1 AND kind=?2 AND origin IS NOT ?3
                            AND CASE WHEN ?4 IS NULL THEN clock>=?5 ELSE sequence>?4 END",
                    )?;
                    let lost: Vec<String> = lost
                        .query_map(
                            params![
                                target,
                                EntryKind::MaterialPut.name()?,
                                peer,
                                seen,
                                entry.clock
                            ],
                            |r| r.get(0),
                        )?
                        .collect::<Result<_, _>>()?;
                    for command_id in &lost {
                        record_conflict(
                            &tx,
                            EntryKind::MaterialPut,
                            command_id,
                            DeviceConflictReason::Superseded,
                        )?;
                    }
                    crate::material_removal::tombstone(&tx, &id.0, next(revision)?)?
                }
                None if !removed => {
                    tx.execute(
                        "INSERT INTO material_removals(id,revision) VALUES(?1,1)",
                        [&id.0],
                    )?;
                }
                None => {}
            },
            EntryKind::MaterialPut => {
                let put: MaterialPut = serde_json::from_value(entry.payload.clone())?;
                if put.id != id {
                    return Err(StorageError::Invalid(
                        "Material entry does not match its item".into(),
                    ));
                }
                if removed {
                    // The tombstone already won; the edit is kept as journal history and listed as lost.
                    record_conflict(
                        &tx,
                        entry.kind,
                        &entry.command_id,
                        DeviceConflictReason::Superseded,
                    )?;
                } else if !newest(&tx, &target, origin, &entry.command_id)? {
                    record_conflict(
                        &tx,
                        entry.kind,
                        &entry.command_id,
                        DeviceConflictReason::Superseded,
                    )?;
                } else {
                    if let Some(revision) = current {
                        crate::material::write_revision(
                            &tx,
                            &id.0,
                            next(revision)?,
                            put.excluded,
                            &put.content,
                        )?;
                    } else {
                        crate::material::insert_material(&tx, &id.0, &put.content, &[])?;
                        if put.excluded {
                            tx.execute("UPDATE materials SET excluded=1 WHERE id=?1", [&id.0])?;
                        }
                    }
                    if let Some(origin) = &put.exchange {
                        origin.applied(&tx, &id.0)?;
                    }
                }
            }
            EntryKind::Claim
            | EntryKind::ReviewStart
            | EntryKind::Review
            | EntryKind::KnowledgeImport
            | EntryKind::ExchangeOrigin => {
                return Err(StorageError::Invalid("Not a Material entry".into()));
            }
        }
        append(
            &tx,
            entry.kind,
            &entry.command_id,
            &entry.payload,
            Some(target.as_str()),
            origin,
        )?;
        tx.commit()?;
        Ok(())
    }
}
