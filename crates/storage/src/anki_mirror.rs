//! Keeps what Anki gave, as it gave it, and how each note type is read. Cards and copied answers are
//! worked out from here, so a new setup or a new package needs no second import.
use crate::{
    ANKI_NOTE, ProfileStore, StorageError,
    anki_collection::own_kind,
    anki_source::{AnkiCard, AnkiLook, AnkiReview, AnkiSource, SourceNote},
    anki_storage,
    devices::{self, EntryKind, JournalEntry},
};
use mlearn_core::{ColumnFinding, ImportSetup, MaterialId, history::Understood};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const LEVEL: char = '\u{1f}';

/// The notes of a type in one deck.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct LayoutKey {
    pub kind: i64,
    pub deck: i64,
}

/// How the notes of a type in a deck are read, as it is kept and given to other devices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptLayout {
    pub setup: ImportSetup,
    pub findings: Vec<ColumnFinding>,
    /// The packages it was read with. Others may read the same notes differently.
    pub packages: Vec<String>,
    /// It is shown by itself, also if other decks are read in the same way.
    pub alone: bool,
}

/// A mark begins with the name of the setup. Behind it stands which package read the notes.
pub const SETUP_CHARS: usize = 16;

const LAYOUT_BYTES: usize = 65_536;

/// The number of a look. The same content has the same one, whenever it comes.
fn look_id(db: &Connection, kind: i64, look: &AnkiLook) -> Result<i64, StorageError> {
    let document = serde_json::to_string(look)?;
    let known = params![kind, document];
    db.prepare_cached("INSERT OR IGNORE INTO anki_looks(kind,document) VALUES(?1,?2)")?
        .execute(known)?;
    let sql = "SELECT id FROM anki_looks WHERE kind=?1 AND document=?2";
    Ok(db.prepare_cached(sql)?.query_row(known, |row| row.get(0))?)
}

/// `look`: what the cards of its type look like where the note comes from. Only the reviews that are new
/// here are read with it.
fn write_note(db: &Connection, note: &SourceNote, look: i64) -> Result<bool, StorageError> {
    let known: Option<(i64, i64)> = db
        .prepare_cached("SELECT kind,modified FROM anki_notes WHERE id=?1")?
        .query_row([note.id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    // A copy that went through mLearn has lost what its cards showed, so what came first stays.
    if known.is_some_and(|(kind, _)| kind != note.kind) && note.kind == own_kind() {
        return Ok(false);
    }
    if known.is_none_or(|(_, modified)| note.modified >= modified) {
        db.prepare_cached(
            "INSERT INTO anki_notes(id,kind,deck,guid,modified,tags,fields) VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,deck=excluded.deck,modified=excluded.modified,
                tags=excluded.tags,fields=excluded.fields,worked=CASE WHEN anki_notes.fields=excluded.fields
                AND anki_notes.modified=excluded.modified THEN worked ELSE '' END",
        )?
        .execute(params![
            note.id,
            note.kind,
            note.deck(),
            note.guid,
            note.modified,
            note.tags.join(" "),
            note.values.join("\u{1f}"),
        ])?;
    }
    let mut new = 0;
    for card in &note.cards {
        db.prepare_cached(
            "INSERT INTO anki_cards VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET deck=excluded.deck",
        )?
        .execute(params![card.id, note.id, card.ord, card.deck])?;
        let mut save =
            db.prepare_cached("INSERT OR IGNORE INTO anki_reviews VALUES(?1,?2,?3,?4,?5,?6)")?;
        for review in &card.reviews {
            new += save.execute(params![
                card.id,
                review.id,
                review.ease,
                review.interval_days,
                review.duration_ms,
                look
            ])?;
        }
    }
    if new > 0 {
        db.prepare_cached("UPDATE anki_notes SET worked='' WHERE id=?1")?
            .execute([note.id])?;
    }
    Ok(true)
}

fn read_note(db: &Connection, id: i64) -> Result<Option<SourceNote>, StorageError> {
    let note = db
        .prepare_cached("SELECT kind,guid,modified,tags,fields FROM anki_notes WHERE id=?1")?
        .query_row([id], |row| {
            Ok(SourceNote {
                id,
                kind: row.get(0)?,
                guid: row.get(1)?,
                modified: row.get(2)?,
                tags: row
                    .get::<_, String>(3)?
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
                values: row
                    .get::<_, String>(4)?
                    .split(LEVEL)
                    .map(str::to_owned)
                    .collect(),
                cards: Vec::new(),
            })
        })
        .optional()?;
    let Some(mut note) = note else {
        return Ok(None);
    };
    let mut cards =
        db.prepare_cached("SELECT id,ord,deck FROM anki_cards WHERE note=?1 ORDER BY ord,id")?;
    let cards = cards.query_map([id], |row| {
        Ok(AnkiCard {
            id: row.get(0)?,
            ord: row.get(1)?,
            deck: row.get(2)?,
            reviews: Vec::new(),
        })
    })?;
    note.cards = cards.collect::<Result<_, _>>()?;
    let mut reviews = db.prepare_cached(
        "SELECT id,ease,days,ms,look FROM anki_reviews WHERE card=?1 ORDER BY id",
    )?;
    for card in &mut note.cards {
        let found = reviews.query_map([card.id], |row| {
            Ok(AnkiReview {
                id: row.get(0)?,
                ease: row.get(1)?,
                interval_days: row.get(2)?,
                duration_ms: row.get(3)?,
                look: Some(row.get(4)?),
            })
        })?;
        card.reviews = found.collect::<Result<_, _>>()?;
    }
    Ok(Some(note))
}

fn save_layout(db: &Connection, key: LayoutKey, layout: &KeptLayout) -> Result<(), StorageError> {
    let document = serde_json::to_string(layout)?;
    db.execute(
        "INSERT INTO anki_layouts VALUES(?1,?2,?3)
            ON CONFLICT(kind,deck) DO UPDATE SET document=excluded.document",
        params![key.kind, key.deck, document],
    )?;
    Ok(())
}

/// Two devices decide about the same thing if type and deck are the same.
fn target(key: LayoutKey) -> String {
    format!("anki:{}:{}", key.kind, key.deck)
}

/// An answer that another device read arrived. If a different setup made it, this note is worked out
/// again here, so that in the end one setup counts for all notes alike.
pub(crate) fn read_elsewhere(
    db: &Connection,
    review: &str,
    read: &Understood,
) -> Result<(), StorageError> {
    let note = review
        .strip_prefix(ANKI_NOTE)
        .and_then(|rest| rest.split_once('/')?.0.parse::<i64>().ok());
    let Some(note) = note else { return Ok(()) };
    db.prepare_cached(
        "UPDATE anki_notes SET worked='' WHERE id=?1 AND substr(worked,1,?3)<>substr(?2,1,?3)",
    )?
    .execute(params![note, read.by, SETUP_CHARS as i64])?;
    Ok(())
}

impl ProfileStore {
    /// Takes in notes with their types and decks. Says which of them are now here as they came.
    pub fn keep_anki(
        &mut self,
        source: &AnkiSource,
        notes: &[SourceNote],
    ) -> Result<BTreeSet<i64>, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut looks = BTreeMap::new();
        for id in notes.iter().map(|note| note.kind) {
            if looks.contains_key(&id) {
                continue;
            }
            let kind = source.kinds.get(&id).cloned().unwrap_or_default();
            let look = look_id(&tx, id, &kind.look)?;
            let sql = "INSERT INTO anki_kinds VALUES(?1,?2,?3)
                ON CONFLICT(id) DO UPDATE SET name=excluded.name,look=excluded.look";
            tx.execute(sql, params![id, kind.name, look])?;
            looks.insert(id, look);
        }
        let decks = notes
            .iter()
            .flat_map(|note| &note.cards)
            .map(|card| card.deck);
        for id in decks.collect::<BTreeSet<_>>() {
            let name = source.decks.get(&id).map_or("", String::as_str);
            let sql = "INSERT INTO anki_decks VALUES(?1,?2)
                ON CONFLICT(id) DO UPDATE SET name=excluded.name";
            tx.execute(sql, params![id, name])?;
        }
        let mut kept = BTreeSet::new();
        for note in notes {
            if write_note(&tx, note, looks[&note.kind])? {
                kept.insert(note.id);
            }
        }
        tx.commit()?;
        Ok(kept)
    }

    /// Every note type and deck that is here, without the notes.
    pub fn anki_names(&self) -> Result<AnkiSource, StorageError> {
        let mut source = AnkiSource::default();
        let mut statement = self
            .connection
            .prepare("SELECT k.id,k.name,k.look,l.id,l.document FROM anki_kinds k JOIN anki_looks l ON l.kind=k.id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let kind = source.kinds.entry(row.get(0)?).or_default();
            let (now, id): (i64, i64) = (row.get(2)?, row.get(3)?);
            let look: AnkiLook = serde_json::from_str(&row.get::<_, String>(4)?)?;
            if id == now {
                (kind.name, kind.look) = (row.get(1)?, look.clone());
            }
            kind.looks.insert(id, look);
        }
        let mut statement = self.connection.prepare("SELECT id,name FROM anki_decks")?;
        let decks = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        source.decks = decks.collect::<Result<_, _>>()?;
        Ok(source)
    }

    /// How many notes there are of each type in each deck.
    pub fn anki_counts(&self) -> Result<BTreeMap<(i64, i64), u32>, StorageError> {
        let sql = "SELECT kind,deck,count(*) FROM anki_notes GROUP BY kind,deck";
        let mut statement = self.connection.prepare(sql)?;
        let counts =
            statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
        Ok(counts.collect::<Result<_, _>>()?)
    }

    /// The package of the items that these notes are, if each of them is here and they agree. With
    /// each note comes the item it was written from, if that is known. One that was sent to a running
    /// Anki is known by the number it got there.
    pub fn anki_package<'a>(
        &self,
        notes: impl IntoIterator<Item = (i64, Option<&'a MaterialId>)>,
    ) -> Result<Option<String>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT package_id FROM materials
             WHERE id=coalesce((SELECT material_id FROM exchange_origins WHERE origin=?1),?2,
                (SELECT material_id FROM external_memberships WHERE provider_id=?3 AND remote_id=?4))",
        )?;
        let anki = anki_storage().provider_id;
        let mut one: Option<String> = None;
        for (note, item) in notes {
            let item = item.map(|item| item.0.as_str());
            let known = params![format!("{ANKI_NOTE}{note}"), item, anki, note.to_string()];
            let found = statement.query_row(known, |row| row.get(0));
            let found: Option<String> = found.optional()?;
            if found.is_none() || one.is_some() && one != found {
                return Ok(None);
            }
            one = found;
        }
        Ok(one)
    }

    pub fn anki_notes(&self, ids: &[i64]) -> Result<Vec<SourceNote>, StorageError> {
        let notes = ids.iter().map(|id| read_note(&self.connection, *id));
        notes.filter_map(Result::transpose).collect()
    }

    /// Some notes of a type in a deck, spread over all of them.
    pub fn anki_sample(
        &self,
        kind: i64,
        deck: i64,
        most: u32,
    ) -> Result<Vec<SourceNote>, StorageError> {
        let sql = "SELECT id FROM (SELECT id,row_number() OVER (ORDER BY id)-1 AS place,
                count(*) OVER () AS every FROM anki_notes WHERE kind=?1 AND deck=?2)
            WHERE place % max(1,(every+?3-1)/?3)=0 ORDER BY id";
        let mut statement = self.connection.prepare_cached(sql)?;
        let ids = statement.query_map(params![kind, deck, most], |row| row.get(0))?;
        self.anki_notes(&ids.collect::<Result<Vec<_>, _>>()?)
    }

    /// Shows the fields of every note of a type in a deck, one note after the other.
    pub fn anki_fields(
        &self,
        kind: i64,
        deck: i64,
        mut look: impl FnMut(&[String]),
    ) -> Result<(), StorageError> {
        let sql = "SELECT fields FROM anki_notes WHERE kind=?1 AND deck=?2";
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut rows = statement.query([kind, deck])?;
        while let Some(row) = rows.next()? {
            let fields = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            let fields: Vec<_> = fields.split(LEVEL).map(str::to_owned).collect();
            look(&fields);
        }
        Ok(())
    }

    pub fn anki_layouts(&self) -> Result<BTreeMap<LayoutKey, KeptLayout>, StorageError> {
        let sql = "SELECT kind,deck,document FROM anki_layouts";
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut rows = statement.query([])?;
        let mut layouts = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let key = LayoutKey {
                kind: row.get(0)?,
                deck: row.get(1)?,
            };
            layouts.insert(key, serde_json::from_str(&row.get::<_, String>(2)?)?);
        }
        Ok(layouts)
    }

    /// Saves how notes are read. What the learner `decided` just now also goes to the other devices,
    /// where the later decision counts.
    pub fn save_anki_layouts(
        &mut self,
        layouts: &BTreeMap<LayoutKey, KeptLayout>,
        decided: &BTreeSet<LayoutKey>,
    ) -> Result<(), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (key, layout) in layouts {
            save_layout(&tx, *key, layout)?;
            if decided.contains(key) {
                let id: String =
                    tx.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
                let payload = json!({"key": key, "layout": layout});
                let target = target(*key);
                devices::append(
                    &tx,
                    EntryKind::AnkiLayout,
                    &id,
                    &payload,
                    Some(&target),
                    None,
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Takes over what the learner decided on another device, unless they decided later here.
    pub(crate) fn receive_layout(
        &mut self,
        entry: &JournalEntry,
        peer: &str,
    ) -> Result<(), StorageError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Received {
            key: LayoutKey,
            layout: KeptLayout,
        }
        let size = |value: &Value| value.to_string().len();
        if size(&entry.payload) > LAYOUT_BYTES {
            return Err(StorageError::Invalid("A setup is too large".into()));
        }
        let Received { key, layout } = serde_json::from_value(entry.payload.clone())?;
        let origin = Some((entry.clock, peer));
        let target = target(key);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if devices::newest(&tx, &target, origin, &entry.command_id)? {
            save_layout(&tx, key, &layout)?;
        }
        let (id, payload) = (&entry.command_id, &entry.payload);
        devices::append(&tx, entry.kind, id, payload, Some(&target), origin)?;
        tx.commit()?;
        Ok(())
    }

    /// The next notes of a layout that were not worked out in this way yet.
    pub fn anki_pending(
        &self,
        key: LayoutKey,
        mark: &str,
        most: u32,
    ) -> Result<Vec<i64>, StorageError> {
        let sql = "SELECT id FROM anki_notes WHERE kind=?1 AND deck=?2 AND worked<>?3
            ORDER BY id LIMIT ?4";
        let mut statement = self.connection.prepare_cached(sql)?;
        let ids = statement.query_map(params![key.kind, key.deck, mark, most], |row| row.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    pub fn anki_left(&self, key: LayoutKey, mark: &str) -> Result<u32, StorageError> {
        let sql = "SELECT count(*) FROM anki_notes WHERE kind=?1 AND deck=?2 AND worked<>?3";
        let mut statement = self.connection.prepare_cached(sql)?;
        Ok(statement.query_row(params![key.kind, key.deck, mark], |row| row.get(0))?)
    }

    /// How a note was worked out last. Empty: not yet, or something about it is new.
    pub fn anki_mark(&self, id: i64) -> Result<String, StorageError> {
        let sql = "SELECT worked FROM anki_notes WHERE id=?1";
        let mut statement = self.connection.prepare_cached(sql)?;
        let mark = statement.query_row([id], |row| row.get(0)).optional()?;
        Ok(mark.unwrap_or_default())
    }

    /// Notes that these were worked out in this way.
    pub fn anki_worked(&mut self, ids: &[i64], mark: &str) -> Result<(), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for id in ids {
            tx.prepare_cached("UPDATE anki_notes SET worked=?2 WHERE id=?1")?
                .execute(params![id, mark])?;
        }
        tx.commit()?;
        Ok(())
    }
}
