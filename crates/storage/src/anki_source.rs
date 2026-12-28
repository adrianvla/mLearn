//! What Anki holds, as it holds it: note types, decks, notes, cards and reviews. A collection file of
//! either layout and a running Anki both become this, so everything after it is the same for both.
use crate::StorageError;
use rusqlite::{Connection, OpenFlags, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const KINDS: usize = 10_000;
const DECKS: usize = 100_000;
/// Fields or cards of one note type.
const PARTS: usize = 256;
const CARDS: usize = 1_000_000;
const REVIEWS: usize = 2_000_000;
pub const FIELD_BYTES: usize = 256 * 1024;
const JSON_BYTES: usize = 16 * 1024 * 1024;
const CONFIG_BYTES: usize = 1024 * 1024;
const NAME_CHARS: usize = 512;
/// What separates the levels of a deck's name in newer collections. People see `::`.
const LEVEL: char = '\u{1f}';

/// What the cards of a note type show at some time, and how its fields are called then.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct AnkiLook {
    pub fields: Vec<String>,
    /// What each card shows first, by the number of the card.
    pub fronts: BTreeMap<i64, String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AnkiKind {
    pub name: String,
    /// As it came last.
    pub look: AnkiLook,
    /// Every look that a review here came with, by its number.
    pub looks: BTreeMap<i64, AnkiLook>,
}

impl AnkiKind {
    /// Every front that its cards are known to have had.
    pub fn fronts(&self) -> impl Iterator<Item = &String> + Clone {
        let looks = [&self.look].into_iter().chain(self.looks.values());
        looks.flat_map(|look| look.fronts.values())
    }
}

impl AnkiLook {
    /// The values of a note under the names that its fields had then. A field that has another name
    /// now is found by its place.
    #[must_use]
    pub fn named(&self, names: &[String], values: &[String]) -> Vec<(String, String)> {
        let place = |at: usize, name: &String| {
            let same = names.iter().position(|now| now == name);
            let is_renamed = |now: &&String| !self.fields.contains(now);
            same.or_else(|| names.get(at).filter(is_renamed).map(|_| at))
        };
        let fields = self.fields.iter().enumerate();
        fields
            .filter_map(|(at, name)| Some((name.clone(), values.get(place(at, name)?)?.clone())))
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnkiReview {
    pub id: i64,
    /// 1 again, 2 hard, 3 good, 4 easy.
    pub ease: u8,
    pub interval_days: i64,
    pub duration_ms: u32,
    /// The look of its note type that it was first read with. Missing: it was not kept yet.
    pub look: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnkiCard {
    pub id: i64,
    pub ord: i64,
    /// The deck it lives in, also while a filtered deck holds it.
    pub deck: i64,
    pub reviews: Vec<AnkiReview>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceNote {
    pub id: i64,
    pub guid: String,
    pub kind: i64,
    /// Seconds since the epoch, as Anki records note changes.
    pub modified: i64,
    pub tags: Vec<String>,
    /// In the order of the fields of its note type.
    pub values: Vec<String>,
    /// By number. A note without a card belongs to no deck.
    pub cards: Vec<AnkiCard>,
}

impl SourceNote {
    /// The deck of its first card decides how the note is read.
    #[must_use]
    pub fn deck(&self) -> i64 {
        self.cards.first().map_or(0, |card| card.deck)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AnkiSource {
    pub kinds: BTreeMap<i64, AnkiKind>,
    pub decks: BTreeMap<i64, String>,
    pub notes: Vec<SourceNote>,
}

fn invalid(message: &str) -> StorageError {
    StorageError::Invalid(message.into())
}

#[must_use]
pub fn anki_name(name: &str) -> String {
    let name = name.replace(LEVEL, "::");
    name.chars().take(NAME_CHARS).collect()
}

/// One field of a protobuf message that holds bytes. Nothing if the message does not have it.
fn bytes_of(message: &[u8], wanted: u64) -> Result<Option<&[u8]>, StorageError> {
    let mut found = None;
    let mut rest = message;
    let damaged = || invalid("The collection is damaged");
    let number = |rest: &mut &[u8]| -> Result<u64, StorageError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (byte, after) = rest.split_first().ok_or_else(damaged)?;
            *rest = after;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(damaged())
    };
    while !rest.is_empty() {
        let tag = number(&mut rest)?;
        let length = match tag & 7 {
            0 => {
                number(&mut rest)?;
                continue;
            }
            1 => 8,
            2 => usize::try_from(number(&mut rest)?).map_err(|_| damaged())?,
            5 => 4,
            _ => return Err(damaged()),
        };
        let (value, after) = rest.split_at_checked(length).ok_or_else(damaged)?;
        rest = after;
        if tag == wanted << 3 | 2 {
            found = Some(value);
        }
    }
    Ok(found)
}

/// The names in the media list of a newer package. The place of each is the name of its file.
pub fn media_list(list: &[u8], most: usize) -> Result<Vec<String>, StorageError> {
    let mut names = Vec::new();
    let mut rest = list;
    let damaged = || invalid("The package's media list can't be read");
    while !rest.is_empty() {
        // Each entry is field 1 of the list, written as its length and its bytes.
        let (tag, after) = rest.split_first().ok_or_else(damaged)?;
        if *tag != 1 << 3 | 2 || names.len() == most {
            return Err(damaged());
        }
        let mut length = 0usize;
        let mut at = 0;
        loop {
            let byte = *after.get(at).filter(|_| at < 4).ok_or_else(damaged)?;
            length |= usize::from(byte & 0x7f) << (7 * at);
            at += 1;
            if byte & 0x80 == 0 {
                break;
            }
        }
        let (entry, after) = after[at..].split_at_checked(length).ok_or_else(damaged)?;
        rest = after;
        let name = bytes_of(entry, 1).map_err(|_| damaged())?;
        let name = std::str::from_utf8(name.unwrap_or_default()).map_err(|_| damaged())?;
        names.push(name.to_owned());
    }
    Ok(names)
}

/// Which collection file a package means, or nothing if its note about that is damaged.
#[must_use]
pub fn package_version(meta: &[u8]) -> Option<u8> {
    let [8, version] = meta else { return None };
    Some(*version)
}

fn json_kinds(models: &str) -> Result<BTreeMap<i64, AnkiKind>, StorageError> {
    let models: BTreeMap<String, Value> = serde_json::from_str(models)?;
    if models.len() > KINDS {
        return Err(invalid("Anki note types exceed bounds"));
    }
    let mut kinds = BTreeMap::new();
    for (id, model) in models {
        let id = id
            .parse()
            .map_err(|_| invalid("Malformed Anki note type"))?;
        let list = |key: &str| model[key].as_array().into_iter().flatten().take(PARTS);
        let mut fields: Vec<_> = list("flds")
            .map(|field| {
                let ord = field["ord"].as_i64().unwrap_or(0);
                (ord, anki_name(field["name"].as_str().unwrap_or_default()))
            })
            .collect();
        fields.sort();
        let fronts = list("tmpls")
            .filter_map(|card| Some((card["ord"].as_i64()?, card["qfmt"].as_str()?.to_owned())))
            .collect();
        let kind = AnkiKind {
            name: anki_name(model["name"].as_str().unwrap_or_default()),
            look: AnkiLook {
                fields: fields.into_iter().map(|(_, name)| name).collect(),
                fronts,
            },
            ..AnkiKind::default()
        };
        kinds.insert(id, kind);
    }
    Ok(kinds)
}

fn json_decks(decks: &str) -> Result<BTreeMap<i64, String>, StorageError> {
    let decks: BTreeMap<String, Value> = serde_json::from_str(decks)?;
    if decks.len() > DECKS {
        return Err(invalid("Anki decks exceed bounds"));
    }
    let decks = decks.into_iter().map(|(id, deck)| {
        let id = id.parse().map_err(|_| invalid("Malformed Anki deck"))?;
        Ok((id, anki_name(deck["name"].as_str().unwrap_or_default())))
    });
    decks.collect()
}

/// The rows of a query, each made into something by `read`. More than `most` is refused.
fn all<T>(
    db: &Connection,
    sql: &str,
    most: usize,
    mut read: impl FnMut(&Row<'_>) -> Result<T, StorageError>,
) -> Result<Vec<T>, StorageError> {
    let mut statement = db.prepare(sql)?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        if found.len() == most {
            return Err(invalid("The collection holds more than one import accepts"));
        }
        found.push(read(row)?);
    }
    Ok(found)
}

/// Names are read in the order of numbers only: they sort by an order that SQLite does not have.
fn table_kinds(db: &Connection) -> Result<BTreeMap<i64, AnkiKind>, StorageError> {
    let named = "SELECT id,name FROM notetypes ORDER BY id";
    let named = all(db, named, KINDS, |row| {
        Ok((row.get::<_, i64>(0)?, anki_name(&row.get::<_, String>(1)?)))
    })?;
    let mut kinds: BTreeMap<_, _> = named
        .into_iter()
        .map(|(id, name)| {
            let kind = AnkiKind {
                name,
                ..AnkiKind::default()
            };
            (id, kind)
        })
        .collect();
    let fields = "SELECT ntid,name FROM fields ORDER BY ntid,ord";
    all(db, fields, KINDS * PARTS, |row| {
        if let Some(kind) = kinds.get_mut(&row.get(0)?)
            && kind.look.fields.len() < PARTS
        {
            kind.look.fields.push(anki_name(&row.get::<_, String>(1)?));
        }
        Ok(())
    })?;
    let cards = "SELECT ntid,ord,config FROM templates ORDER BY ntid,ord";
    all(db, cards, KINDS * PARTS, |row| {
        let config = row.get_ref(2)?.as_blob().map_err(rusqlite::Error::from)?;
        if config.len() > CONFIG_BYTES {
            return Err(invalid("An Anki card layout exceeds bounds"));
        }
        let front = bytes_of(config, 1)?.unwrap_or_default();
        let front = std::str::from_utf8(front).map_err(|_| invalid("Malformed card layout"))?;
        if let Some(kind) = kinds.get_mut(&row.get(0)?)
            && kind.look.fronts.len() < PARTS
        {
            kind.look.fronts.insert(row.get(1)?, front.to_owned());
        }
        Ok(())
    })?;
    Ok(kinds)
}

/// The tables have to be tables. A view under their name could run for ever.
fn is_collection(db: &Connection, wanted: &[&str]) -> Result<bool, StorageError> {
    let tables = "SELECT name FROM sqlite_schema WHERE type='table'";
    let tables: BTreeSet<_> = all(db, tables, 1_000, |row| Ok(row.get::<_, String>(0)?))?
        .into_iter()
        .collect();
    Ok(wanted.iter().all(|name| tables.contains(*name)))
}

/// Reads a collection file of either layout. More than `limit` notes are refused, not cut off.
/// The file is a staged copy, opened only for reading.
pub fn read_anki_source(path: &Path, limit: usize) -> Result<AnkiSource, StorageError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags)?;
    db.pragma_update(None, "query_only", true)?;
    db.pragma_update(None, "trusted_schema", false)?;
    let no_collection = || invalid("This file is not an Anki collection");
    let is_known = is_collection(&db, &["col", "notes", "cards", "revlog"]);
    if !is_known.map_err(|_| no_collection())? {
        return Err(no_collection());
    }
    let has_tables = is_collection(&db, &["notetypes", "fields", "templates", "decks"])?;
    let (kinds, decks) = if has_tables {
        let decks = all(&db, "SELECT id,name FROM decks ORDER BY id", DECKS, |row| {
            Ok((row.get(0)?, anki_name(&row.get::<_, String>(1)?)))
        })?;
        (table_kinds(&db)?, decks.into_iter().collect())
    } else {
        let sql = "SELECT models,decks FROM col LIMIT 1";
        let (models, decks): (String, String) = db
            .query_row(sql, [], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|_| no_collection())?;
        if models.len() > JSON_BYTES || decks.len() > JSON_BYTES {
            return Err(invalid("Anki note types exceed bounds"));
        }
        (json_kinds(&models)?, json_decks(&decks)?)
    };
    let mut notes = all(
        &db,
        "SELECT id,guid,mid,mod,tags,flds FROM notes ORDER BY id",
        limit,
        |row| {
            let values: Vec<_> = row
                .get::<_, String>(5)?
                .split('\u{1f}')
                .take(PARTS)
                .map(str::to_owned)
                .collect();
            if values.iter().any(|value| value.len() > FIELD_BYTES) {
                return Err(invalid("An Anki field exceeds 256 KiB"));
            }
            let tags: String = row.get(4)?;
            let tags = tags.split_whitespace().take(64);
            Ok(SourceNote {
                id: row.get(0)?,
                guid: row.get::<_, String>(1)?.chars().take(64).collect(),
                kind: row.get(2)?,
                modified: row.get(3)?,
                tags: tags.map(str::to_owned).collect(),
                values,
                cards: Vec::new(),
            })
        },
    )?;
    let index: BTreeMap<_, _> = notes
        .iter()
        .zip(0..)
        .map(|(note, at)| (note.id, at))
        .collect();
    let mut places: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let cards =
        "SELECT id,nid,ord,CASE WHEN odid<>0 THEN odid ELSE did END FROM cards ORDER BY nid,ord,id";
    all(&db, cards, CARDS, |row| {
        let note: usize = match index.get(&row.get(1)?) {
            Some(note) => *note,
            None => return Ok(()),
        };
        let cards = &mut notes[note].cards;
        places.insert(row.get(0)?, (note, cards.len()));
        cards.push(AnkiCard {
            id: row.get(0)?,
            ord: row.get(2)?,
            deck: row.get(3)?,
            reviews: Vec::new(),
        });
        Ok(())
    })?;
    let reviews = "SELECT id,cid,ease,ivl,time FROM revlog ORDER BY id";
    all(&db, reviews, REVIEWS, |row| {
        // Other numbers are changes made by hand, not answers.
        let ease = u8::try_from(row.get::<_, i64>(2)?).unwrap_or(0);
        if let (Some(&(note, card)), 1..=4) = (places.get(&row.get(1)?), ease) {
            notes[note].cards[card].reviews.push(AnkiReview {
                id: row.get(0)?,
                ease,
                // Negative intervals are learning steps in seconds, not days.
                interval_days: row.get::<_, i64>(3)?.max(0),
                duration_ms: row.get::<_, i64>(4)?.clamp(0, i64::from(u32::MAX)) as u32,
                look: None,
            });
        }
        Ok(())
    })?;
    Ok(AnkiSource {
        kinds,
        decks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_read_by_the_number_of_its_field_and_never_past_its_end() {
        let message = [
            0x20, 0x96, 0x01, 0x0a, 0x03, b'o', b'n', b'e', 0x12, 0x01, b'x', 0x2d, 0, 0, 0, 0,
        ];
        assert_eq!(bytes_of(&message, 1).unwrap(), Some(&b"one"[..]));
        assert_eq!(bytes_of(&message, 2).unwrap(), Some(&b"x"[..]));
        assert_eq!(bytes_of(&message, 3).unwrap(), None);
        for cut in [1, 2, 4, 6, 9, 13] {
            assert!(bytes_of(&message[..cut], 1).is_err(), "{cut}");
        }
        assert!(bytes_of(&[0x0a, 0xff, 0xff, 0xff, 0xff, 0x7f], 1).is_err());
        assert!(bytes_of(&[0x0b], 1).is_err());
        assert!(bytes_of(&[0xff; 12], 1).is_err());
    }

    #[test]
    fn a_field_is_found_under_the_name_it_had_then() {
        let texts =
            |list: &[&str]| -> Vec<String> { list.iter().map(ToString::to_string).collect() };
        let look = AnkiLook {
            fields: texts(&["Word", "Meaning", "Notes"]),
            ..AnkiLook::default()
        };
        let named = |names: &[&str], values: &[&str]| {
            let named = look.named(&texts(names), &texts(values)).into_iter();
            named.map(|(_, value)| value).collect::<Vec<_>>()
        };
        assert_eq!(
            named(&["Word", "Meaning", "Notes"], &["a", "b", "c"]),
            ["a", "b", "c"]
        );
        assert_eq!(
            named(&["Meaning", "Word", "Notes"], &["b", "a", "c"]),
            ["a", "b", "c"]
        );
        assert_eq!(
            named(&["Expression", "Meaning", "Notes"], &["a", "b", "c"]),
            ["a", "b", "c"]
        );
        // One that was taken out has no value any more, and no other field takes its place.
        assert_eq!(named(&["Word", "Notes"], &["a", "c"]), ["a", "c"]);
    }

    #[test]
    fn a_media_list_keeps_the_place_of_every_name() {
        let list = [
            0x0a, 0x07, 0x0a, 0x03, b'a', b'.', b'b', 0x10, 0x05, 0x0a, 0x02, 0x10, 0x01,
        ];
        assert_eq!(media_list(&list, 2).unwrap(), ["a.b", ""]);
        assert!(media_list(&list, 1).is_err());
        assert!(media_list(&list[..6], 2).is_err());
        assert!(media_list(b"{\"0\":\"a.b\"}", 2).is_err());
    }
}
