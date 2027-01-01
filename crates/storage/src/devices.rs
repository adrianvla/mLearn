//! What paired devices give each other: the learner history, event by event, and the journal of
//! changes to items. Every device works its views out from what it has; none is ever copied.
use crate::{
    ProfileStore, StorageError, events,
    exchange::{ReceivedOrigin, SentOrigin},
    material_media::{attached_media, await_media},
    material_validation::bounded,
};
use mlearn_core::{
    AuthoredMedia, DeviceConflict, DeviceConflictKind, DeviceConflictReason, DevicePeer,
    MaterialContent, MaterialId,
    history::{EventId, MAX_EVENT_BYTES},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
/// Above the largest entry, an event of 1 MiB.
const PIECES: u32 = 2048;
const PIECE: &str = "piece";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// Something that happened. It is never in the journal, but sent from the history itself.
    Event,
    MaterialPut,
    MaterialRemove,
    /// The learner took a removal back. It brings the whole item, which may be gone elsewhere.
    MaterialRestore,
    /// Where an imported item came from, sent from the imports themselves.
    ExchangeOrigin,
    /// How the learner wants the notes of a type in a deck to be read.
    AnkiLayout,
}

/// How far a peer has received one kind of change over one route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceCursor {
    Journal(i64),
    Events(i64),
    Origins(i64),
}

impl DeviceCursor {
    fn parts(self) -> (&'static str, i64) {
        match self {
            Self::Journal(end) => ("journal", end),
            Self::Events(end) => ("events", end),
            Self::Origins(end) => ("origins", end),
        }
    }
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
            Self::Event => DeviceConflictKind::Knowledge,
            Self::MaterialPut
            | Self::MaterialRemove
            | Self::MaterialRestore
            | Self::ExchangeOrigin
            | Self::AnkiLayout => DeviceConflictKind::Material,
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
    /// The last change to the item that the device which removed it had seen.
    fn after(&self) -> Option<&str> {
        self.payload.get("after")?.as_str()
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

/// The transport messages of one batch.
pub fn device_messages(batch: &[JournalEntry]) -> Result<Vec<Vec<u8>>, StorageError> {
    let whole = serde_json::to_string(batch)?;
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
            messages.push(serde_json::to_vec(&[piece])?);
        }
    }
    Ok(messages)
}

/// An item as it goes to other devices.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterialPut {
    id: MaterialId,
    content: MaterialContent,
    excluded: bool,
    /// What its files are. The files themselves follow over the direct connection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    media: Vec<AuthoredMedia>,
    /// Where an imported item came from, so that importing it here too finds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    exchange: Option<ReceivedOrigin>,
}

pub(crate) fn put_payload(
    db: &Connection,
    id: &str,
    content: &MaterialContent,
    excluded: bool,
    exchange: Option<&ReceivedOrigin>,
) -> Result<Value, StorageError> {
    let media = content.attachments.iter();
    let media = media.map(|one| Ok(attached_media(db, &one.media_id)?.0));
    Ok(serde_json::to_value(MaterialPut {
        id: MaterialId(id.into()),
        content: content.clone(),
        excluded,
        media: media.collect::<Result<_, StorageError>>()?,
        exchange: exchange.cloned(),
    })?)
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
        None => local_clock(tx, target)?,
    };
    tx.execute(
        "INSERT INTO device_journal(kind,command_id,payload,clock,target,origin) VALUES(?1,?2,?3,?4,?5,?6)",
        params![kind.name()?, command_id, payload.to_string(), clock, target, origin.map(|(_, peer)| peer)],
    )?;
    Ok(())
}

/// The time, so that the later of two changes wins. It is always later than what was seen here,
/// including changes that still wait, so that a clock set back changes no order. A clock far ahead
/// is a wrong one: only a change to the same thing follows it.
fn local_clock(tx: &Connection, target: Option<&str>) -> Result<i64, StorageError> {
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
    let same = target.map_or(Ok(0), |target| last_clock(tx, target))?;
    Ok(now.max(seen + 1).max(same + 1).min(LAST_CLOCK))
}

fn last_clock(tx: &Connection, target: &str) -> Result<i64, StorageError> {
    Ok(tx.query_row(
        "SELECT coalesce(max(clock),0) FROM device_journal WHERE target=?1",
        [target],
        |r| r.get(0),
    )?)
}

/// Journals a content that was imported. It counts directly after the last change the learner made
/// to the item here, so what they changed meanwhile on any device is later and stays. Between two
/// imports the name decides, which starts with the age of the file.
pub(crate) fn append_import(
    tx: &Connection,
    command_id: &str,
    payload: &Value,
    target: &str,
) -> Result<(), StorageError> {
    tx.execute(
        "INSERT OR IGNORE INTO device_journal(kind,command_id,payload,clock,target)
         SELECT 'material_put',?1,?2,min(coalesce(max(clock),0)+1,?4),?3 FROM device_journal
         WHERE target=?3 AND json_extract(payload,'$.exchange') IS NULL",
        params![command_id, payload.to_string(), target, LAST_CLOCK],
    )?;
    Ok(())
}

fn advance(
    tx: &Connection,
    peer: &str,
    relay: bool,
    source: &str,
    end: i64,
) -> Result<(), StorageError> {
    tx.execute(
        "INSERT INTO device_positions(peer,relay,source,sequence) VALUES(?1,?2,?3,?4)
         ON CONFLICT(peer,relay,source) DO UPDATE SET sequence=max(sequence,excluded.sequence)",
        params![peer, relay, source, end],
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
    reason: DeviceConflictReason,
) -> Result<(), StorageError> {
    db.execute(
        "INSERT OR IGNORE INTO device_held(peer,kind,command_id,entry,reason,at)
         VALUES(?1,?2,?3,?4,?5,unixepoch())",
        params![peer, kind, command_id, entry, label(reason)?],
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
        StorageError::Told(_) | StorageError::Invalid(_) | StorageError::Json(_) => {
            Some(DeviceConflictReason::Unavailable)
        }
        StorageError::Sql(rusqlite::Error::SqliteFailure(failure, _))
            if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Some(DeviceConflictReason::Unavailable)
        }
        // The entry names something this device does not have.
        StorageError::Sql(rusqlite::Error::QueryReturnedNoRows) => {
            Some(DeviceConflictReason::Unavailable)
        }
        StorageError::Sql(_) | StorageError::Newer | StorageError::Older => None,
    }
}

impl ProfileStore {
    pub fn device_peers(&self) -> Result<Vec<DevicePeer>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT id,datetime(last_sync,'unixepoch'),EXISTS(SELECT 1 FROM device_unconfirmed u WHERE u.peer=p.id)
             FROM device_peers p ORDER BY rowid DESC LIMIT 128",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(DevicePeer {
                    id: r.get(0)?,
                    last_sync: r.get(1)?,
                    unconfirmed: r.get(2)?,
                    name: None,
                    clock_ahead: None,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn device_conflicts(&self) -> Result<Vec<DeviceConflict>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT kind,reason,datetime(at,'unixepoch'),waits FROM (
                SELECT kind,reason,at,rowid AS position,0 AS waits FROM device_conflicts
                UNION ALL
                SELECT kind,reason,at,sequence,1 FROM device_held WHERE kind<>?1)
             ORDER BY at DESC,position DESC LIMIT 20",
        )?;
        let rows = stmt
            .query_map([EntryKind::ExchangeOrigin.name()?], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<(String, String, String, bool)>, _>>()?;
        rows.into_iter()
            .map(|(kind, reason, at, waits)| {
                let kind = Value::String(kind);
                Ok(DeviceConflict {
                    kind: if waits {
                        // Only a later version knows what a kind without a name here is.
                        serde_json::from_value(kind)
                            .map_or(DeviceConflictKind::Other, EntryKind::conflict)
                    } else {
                        serde_json::from_value(kind)?
                    },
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
        for table in ["device_pieces", "device_positions"] {
            tx.execute(&format!("DELETE FROM {table} WHERE peer=?1"), [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn position(&self, peer: &str, relay: bool, source: &str) -> Result<i64, StorageError> {
        let sql = "SELECT sequence FROM device_positions WHERE peer=?1 AND relay=?2 AND source=?3";
        let position = self
            .connection
            .query_row(sql, params![peer, relay, source], |r| r.get(0));
        Ok(position.optional()?.unwrap_or(0))
    }

    /// What a peer still misses, a bounded part at a time. Each route keeps its own positions,
    /// and receiving something twice changes nothing.
    pub fn device_batch(
        &self,
        peer: &str,
        relay: bool,
    ) -> Result<(DeviceCursor, Vec<JournalEntry>), StorageError> {
        let from = self.position(peer, relay, "journal")?;
        let journal = "SELECT sequence,kind,command_id,payload,clock FROM device_journal
             WHERE sequence>?2 AND (origin IS NULL OR origin<>?1) ORDER BY sequence";
        let (end, batch) = self.part(journal, params![peer, from], |row| {
            Ok(JournalEntry {
                kind: serde_json::from_value(Value::String(row.get(1)?))?,
                command_id: row.get(2)?,
                payload: serde_json::from_str(&row.get::<_, String>(3)?)?,
                clock: row.get(4)?,
            })
        })?;
        if !batch.is_empty() {
            return Ok((DeviceCursor::Journal(end), batch));
        }
        let from = self.position(peer, relay, "events")?;
        let history = "SELECT n,id,body FROM event WHERE n>?2 AND came IS NOT ?1 ORDER BY n";
        let (end, batch) = self.part(history, params![peer, from], |row| {
            Ok(JournalEntry {
                kind: EntryKind::Event,
                command_id: row.get(1)?,
                payload: Value::String(row.get(2)?),
                clock: 1,
            })
        })?;
        if !batch.is_empty() {
            return Ok((DeviceCursor::Events(end), batch));
        }
        let from = self.position(peer, relay, "origins")?;
        let origins = "SELECT rowid,origin FROM exchange_origins
             WHERE rowid>?2 AND came IS NOT ?1 ORDER BY rowid";
        let (end, batch) = self.part(origins, params![peer, from], |row| {
            let origin: String = row.get(1)?;
            Ok(JournalEntry {
                kind: EntryKind::ExchangeOrigin,
                command_id: import_command(&format!("origin:{origin}")),
                payload: serde_json::to_value(SentOrigin::read(&self.connection, &origin)?)?,
                clock: 1,
            })
        })?;
        Ok((DeviceCursor::Origins(end), batch))
    }

    fn part(
        &self,
        sql: &str,
        values: impl rusqlite::Params,
        entry: impl Fn(&rusqlite::Row<'_>) -> Result<JournalEntry, StorageError>,
    ) -> Result<(i64, Vec<JournalEntry>), StorageError> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut rows = statement.query(values)?;
        let (mut end, mut bytes, mut batch) = (0, 0, Vec::new());
        while batch.len() < BATCH_ENTRIES
            && let Some(row) = rows.next()?
        {
            let entry = entry(row)?;
            let size = entry.payload.to_string().len();
            if !batch.is_empty() && bytes + size > BATCH_BYTES {
                break;
            }
            bytes += size;
            end = row.get(0)?;
            batch.push(entry);
        }
        Ok((end, batch))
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

    /// The other device has stored everything up to here, so the relay need not bring it either.
    pub fn acknowledge_device(&self, peer: &str, end: DeviceCursor) -> Result<(), StorageError> {
        let (source, end) = end.parts();
        let tx = self.connection.unchecked_transaction()?;
        for relay in [false, true] {
            advance(&tx, peer, relay, source, end)?;
        }
        tx.execute(
            "DELETE FROM device_unconfirmed WHERE peer=?1 AND source=?2 AND finish<=?3",
            params![peer, source, end],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The run and number of the next message for the relay.
    pub fn relay_number(&self, peer: &str) -> Result<(String, i64), StorageError> {
        Ok(self.connection.query_row(
            "UPDATE device_peers SET posted=posted+1,
                run=CASE run WHEN '' THEN lower(hex(randomblob(8))) ELSE run END
             WHERE id=?1 RETURNING run,posted",
            [peer],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// The relay had no room for the message that was numbered last.
    pub fn relay_refused(&self, peer: &str) -> Result<(), StorageError> {
        let sql = "UPDATE device_peers SET posted=posted-1 WHERE id=?1";
        self.connection.execute(sql, [peer])?;
        Ok(())
    }

    /// Everything up to here is with the relay, the end of it in the message numbered last.
    pub fn relay_posted(&self, peer: &str, end: DeviceCursor) -> Result<(), StorageError> {
        let (source, end) = end.parts();
        let start = self.position(peer, true, source)?;
        let tx = self.connection.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO device_unconfirmed(peer,number,source,start,finish)
             SELECT id,posted,?2,?3,?4 FROM device_peers WHERE id=?1",
            params![peer, source, start, end],
        )?;
        advance(&tx, peer, true, source, end)?;
        tx.commit()?;
        Ok(())
    }

    /// Nothing is left to send. Once all of it is confirmed, the devices were in step now.
    pub fn relay_posted_all(&self, peer: &str) -> Result<(), StorageError> {
        let waiting = self.connection.execute(
            "UPDATE device_unconfirmed SET all_at=unixepoch() WHERE peer=?1
             AND number=(SELECT max(number) FROM device_unconfirmed WHERE peer=?1)",
            [peer],
        )?;
        if waiting == 0 {
            self.connection.execute(
                "UPDATE device_peers SET last_sync=unixepoch() WHERE id=?1",
                [peer],
            )?;
        }
        Ok(())
    }

    /// The other device has every message of this run up to this number.
    pub fn relay_confirmed(&self, peer: &str, run: &str, through: i64) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let current = "SELECT 1 FROM device_peers WHERE id=?1 AND run=?2";
        tx.execute(
            &format!(
                "UPDATE device_peers SET last_sync=max(coalesce(last_sync,0),u.at) FROM
                    (SELECT max(all_at) AS at FROM device_unconfirmed WHERE peer=?1 AND number<=?3) u
                 WHERE id=?1 AND u.at IS NOT NULL AND EXISTS({current})"
            ),
            params![peer, run, through],
        )?;
        tx.execute(
            &format!(
                "DELETE FROM device_unconfirmed WHERE peer=?1 AND number<=?3 AND EXISTS({current})"
            ),
            params![peer, run, through],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The relay holds nothing more for the peer. What is still unconfirmed is sent again, as a
    /// new run, because the other device may have seen some numbers of the old one.
    pub fn relay_lost(&self, peer: &str) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let moved = tx.execute(
            "UPDATE device_positions SET sequence=u.start FROM
                (SELECT source,min(start) AS start FROM device_unconfirmed WHERE peer=?1 GROUP BY source) u
             WHERE peer=?1 AND relay=1 AND device_positions.source=u.source",
            [peer],
        )?;
        if moved > 0 {
            tx.execute("DELETE FROM device_unconfirmed WHERE peer=?1", [peer])?;
            tx.execute(
                "UPDATE device_peers SET run='',posted=0 WHERE id=?1",
                [peer],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Counts a message whose changes are stored. After a gap the count stands still.
    pub fn relay_received(&self, peer: &str, run: &str, number: i64) -> Result<(), StorageError> {
        bounded(run, 64)?;
        self.connection.execute(
            "UPDATE device_peers SET got_run=?2,
                got=CASE WHEN ?3=1+CASE got_run WHEN ?2 THEN got ELSE 0 END THEN ?3
                    WHEN got_run=?2 THEN got ELSE 0 END WHERE id=?1",
            params![peer, run, number],
        )?;
        Ok(())
    }

    /// How far the messages of the peer have arrived without a gap.
    pub fn relay_receipt(&self, peer: &str) -> Result<Option<(String, i64)>, StorageError> {
        let sql = "SELECT got_run,got FROM device_peers WHERE id=?1 AND got>0";
        let row = self
            .connection
            .query_row(sql, [peer], |r| Ok((r.get(0)?, r.get(1)?)));
        Ok(row.optional()?)
    }

    pub fn device_synced(&mut self, peer: &str) -> Result<(), StorageError> {
        self.apply_held()?;
        self.connection.execute(
            "UPDATE device_peers SET last_sync=unixepoch() WHERE id=?1",
            [peer],
        )?;
        Ok(())
    }

    fn device_known(&self, entry: &JournalEntry) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM device_journal WHERE kind=?1 AND command_id=?2)
                OR EXISTS(SELECT 1 FROM device_held WHERE kind=?1 AND command_id=?2)",
            params![entry.kind.name()?, entry.command_id],
            |r| r.get(0),
        )?)
    }

    /// Keeps a received entry whole.
    fn hold_entry(
        &self,
        peer: &str,
        entry: &JournalEntry,
        reason: DeviceConflictReason,
    ) -> Result<(), StorageError> {
        let (kind, text) = (entry.kind.name()?, serde_json::to_string(entry)?);
        hold(
            &self.connection,
            peer,
            &kind,
            &entry.command_id,
            &text,
            reason,
        )
    }

    /// Keeps an entry this version does not understand until a later one does.
    pub fn hold_unknown(&self, peer: &str, entry: &Value) -> Result<(), StorageError> {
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
            DeviceConflictReason::Newer,
        )
    }

    /// Applies kept entries whose missing item, language or application version has arrived.
    pub fn apply_held(&mut self) -> Result<(), StorageError> {
        self.connection.execute(
            "DELETE FROM device_held WHERE EXISTS(SELECT 1 FROM device_journal j
                WHERE j.kind=device_held.kind AND j.command_id=device_held.command_id)",
            [],
        )?;
        loop {
            let mut progress = false;
            for (sequence, peer, entry) in self.held()? {
                if self.apply_entry(&peer, &entry).is_ok() {
                    self.connection
                        .execute("DELETE FROM device_held WHERE sequence=?1", [sequence])?;
                    progress = true;
                }
            }
            if !progress {
                return Ok(());
            }
        }
    }

    /// What waits here and can be read by this version.
    fn held(&self) -> Result<Vec<(i64, String, JournalEntry)>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT sequence,peer,entry FROM device_held ORDER BY sequence")?;
        let rows =
            statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        let rows: Vec<(i64, String, String)> = rows.collect::<Result<_, _>>()?;
        let read = |(sequence, peer, entry): (_, _, String)| {
            Some((sequence, peer, serde_json::from_str(&entry).ok()?))
        };
        Ok(rows.into_iter().filter_map(read).collect())
    }

    /// Admits one received entry, or keeps it whole and lists it. Only a failure of this device's
    /// own storage is an error, so no entry can stop the ones behind it.
    pub fn receive_entry(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        // The same event can arrive with another text; the history knows which one counts.
        if entry.kind != EntryKind::Event && self.device_known(entry)? {
            return Ok(());
        }
        let Err(error) = self.apply_entry(peer, entry) else {
            return Ok(());
        };
        let reason = reason(&error).ok_or(error)?;
        self.hold_entry(peer, entry, reason)
    }

    fn apply_entry(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        bounded(&entry.command_id, 128)?;
        if !(1..=LAST_CLOCK).contains(&entry.clock) {
            return Err(StorageError::Invalid("Invalid device clock".into()));
        }
        match entry.kind {
            EntryKind::Event => self.receive_event(peer, entry),
            EntryKind::MaterialPut | EntryKind::MaterialRemove | EntryKind::MaterialRestore => {
                self.receive_material(entry, peer)
            }
            EntryKind::ExchangeOrigin => {
                serde_json::from_value::<SentOrigin>(entry.payload.clone())?
                    .receive(&self.connection, peer)
            }
            EntryKind::AnkiLayout => self.receive_layout(entry, peer),
        }
    }

    fn receive_event(&mut self, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
        let id = EventId::parse(&entry.command_id)?;
        let text = entry.payload.as_str().unwrap_or_default();
        if text.is_empty() || text.len() > MAX_EVENT_BYTES {
            return Err(StorageError::Invalid("Not an event".into()));
        }
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if events::insert(&tx, &self.names, &id, text, Some(peer))?
            && let Some((review, read)) = events::read_from(text)
        {
            crate::anki_mirror::read_elsewhere(&tx, &review, &read)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Removal is a tombstone: it wins over any edit, and an edit never resurrects it. Only the
    /// learner taking it back does; between those two the later clock counts. Concurrent edits
    /// keep the newest by device clock.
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
        let is_followed_by = |kind: EntryKind| -> Result<bool, StorageError> {
            Ok(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM device_journal
                    WHERE target=?1 AND kind=?2 AND (clock,command_id)>(?3,?4))",
                params![target, kind.name()?, entry.clock, entry.command_id],
                |r| r.get(0),
            )?)
        };
        match entry.kind {
            EntryKind::MaterialRemove if is_followed_by(EntryKind::MaterialRestore)? => {}
            EntryKind::MaterialRestore if is_followed_by(EntryKind::MaterialRemove)? => {}
            EntryKind::MaterialRemove => match current {
                Some(revision) => {
                    // Edits made here that the remover had not seen yet are lost to the tombstone;
                    // list each so the learner learns their change is gone. The remover names the
                    // last change it saw, if this device has it.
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
            EntryKind::MaterialPut | EntryKind::MaterialRestore => {
                let mut put: MaterialPut = serde_json::from_value(entry.payload.clone())?;
                if put.id != id {
                    return Err(StorageError::Invalid(
                        "Material entry does not match its item".into(),
                    ));
                }
                if removed && entry.kind == EntryKind::MaterialRestore {
                    if !newest(&tx, &target, origin, &entry.command_id)? {
                        // An edit that arrived while the item was gone is later than the restore.
                        let edit: String = tx.query_row(
                            "SELECT payload FROM device_journal WHERE target=?1 AND kind<>?2
                             ORDER BY clock DESC,command_id DESC LIMIT 1",
                            params![target, EntryKind::MaterialRemove.name()?],
                            |r| r.get(0),
                        )?;
                        put = serde_json::from_str(&edit)?;
                    }
                    await_media(&tx, &put.content, &put.media)?;
                    crate::material_removal::bring_back(&tx, &id.0, &put.content, put.excluded)?;
                    if let Some(origin) = &put.exchange {
                        origin.applied(&tx, &id.0, peer)?;
                    }
                } else if removed {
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
                    await_media(&tx, &put.content, &put.media)?;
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
                        origin.applied(&tx, &id.0, peer)?;
                    }
                }
            }
            EntryKind::Event | EntryKind::ExchangeOrigin | EntryKind::AnkiLayout => {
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
