//! Anki collection files in the legacy schema 11 layout, the layout every Anki version imports.
//! Reading opens a staged copy read-only; nothing is written back to a source.
use crate::{StorageError, anki_front};
use mlearn_core::ImportedReview;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{collections::BTreeMap, path::Path};

const MODELS_BYTES: usize = 16 * 1024 * 1024;
const REVIEWS: usize = 2_000_000;
const FIELD_BYTES: usize = 256 * 1024;

pub struct AnkiNote {
    pub id: i64,
    pub guid: String,
    pub note_type: String,
    pub fields: Vec<(String, String)>,
    pub tags: Vec<String>,
    /// Seconds since the epoch, as Anki records note changes.
    pub modified: i64,
    pub reviews: Vec<(i64, ImportedReview)>,
}

pub struct AnkiDeckExport {
    pub deck: String,
    pub note_type: String,
    pub field_names: Vec<String>,
    pub notes: Vec<AnkiNote>,
}

fn invalid(message: &str) -> StorageError {
    StorageError::Invalid(message.into())
}

#[derive(Clone, Default)]
struct NoteType {
    name: String,
    fields: Vec<String>,
    /// What each card shows first, by the card's number.
    fronts: BTreeMap<i64, String>,
}

fn note_types(models: &str) -> Result<BTreeMap<i64, NoteType>, StorageError> {
    if models.len() > MODELS_BYTES {
        return Err(invalid("Anki note types exceed bounds"));
    }
    let models: BTreeMap<String, Value> = serde_json::from_str(models)?;
    let mut names = BTreeMap::new();
    for (id, model) in models.into_iter().take(10_000) {
        let id: i64 = id.parse().map_err(|_| invalid("Malformed Anki note type"))?;
        let name = model["name"].as_str().unwrap_or_default().chars().take(128).collect();
        let mut fields: Vec<(i64, String)> = model["flds"]
            .as_array()
            .map(|fields| {
                fields
                    .iter()
                    .take(256)
                    .map(|field| {
                        (field["ord"].as_i64().unwrap_or(0), field["name"].as_str().unwrap_or_default().chars().take(128).collect())
                    })
                    .collect()
            })
            .unwrap_or_default();
        fields.sort();
        let fields = fields.into_iter().map(|(_, name)| name).collect();
        let templates = model["tmpls"].as_array().into_iter().flatten().take(256);
        let fronts = templates
            .filter_map(|card| Some((card["ord"].as_i64()?, card["qfmt"].as_str()?.to_owned())))
            .collect();
        names.insert(id, NoteType { name, fields, fronts });
    }
    Ok(names)
}

/// Reads at most `limit` notes with their review log; more than that is rejected, not truncated.
pub fn read_anki_collection(path: &Path, limit: usize) -> Result<Vec<AnkiNote>, StorageError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.pragma_update(None, "query_only", true)?;
    let models: String = db
        .query_row("SELECT models FROM col LIMIT 1", [], |r| r.get(0))
        .map_err(|_| invalid("This file is not an Anki collection"))?;
    let types = note_types(&models)?;
    let mut kinds = Vec::new();
    let mut statement = db.prepare("SELECT id,guid,mid,mod,tags,flds FROM notes ORDER BY id LIMIT ?1")?;
    let mut notes = Vec::new();
    let mut rows = statement.query([limit as i64 + 1])?;
    while let Some(row) = rows.next()? {
        if notes.len() == limit {
            return Err(invalid("The package holds more notes than one import accepts"));
        }
        let mid: i64 = row.get(2)?;
        let flds: String = row.get(5)?;
        let kind = types.get(&mid).cloned().unwrap_or_default();
        let fields = flds
            .split('\u{1f}')
            .enumerate()
            .map(|(index, value)| {
                if value.len() > FIELD_BYTES {
                    return Err(invalid("An Anki field exceeds 256 KiB"));
                }
                let name = kind.fields.get(index).cloned().unwrap_or_else(|| format!("Field {}", index + 1));
                Ok((name, value.to_owned()))
            })
            .collect::<Result<_, StorageError>>()?;
        let tags: String = row.get(4)?;
        notes.push(AnkiNote {
            id: row.get(0)?,
            guid: row.get::<_, String>(1)?.chars().take(64).collect(),
            note_type: kind.name.clone(),
            fields,
            tags: tags.split_whitespace().take(64).map(str::to_owned).collect(),
            modified: row.get(3)?,
            reviews: Vec::new(),
        });
        kinds.push(kind);
    }
    let index: BTreeMap<i64, usize> = notes.iter().enumerate().map(|(i, note)| (note.id, i)).collect();
    let mut statement = db.prepare(
        "SELECT r.id,c.nid,r.ease,r.ivl,r.time,c.id,c.ord FROM revlog r JOIN cards c ON c.id=r.cid ORDER BY r.id LIMIT ?1",
    )?;
    let mut rows = statement.query([REVIEWS as i64 + 1])?;
    let mut count = 0;
    let mut fronts = BTreeMap::new();
    while let Some(row) = rows.next()? {
        count += 1;
        if count > REVIEWS {
            return Err(invalid("The package review history exceeds bounds"));
        }
        let ease: i64 = row.get(2)?;
        if let (Some(&note), 1..=4) = (index.get(&row.get::<_, i64>(1)?), ease) {
            let interval: i64 = row.get(3)?;
            let card: i64 = row.get(5)?;
            let ord: i64 = row.get(6)?;
            let front: &Option<_> = fronts.entry(card).or_insert_with(|| {
                let template = kinds[note].fronts.get(&ord)?;
                Some(anki_front::shown(&anki_front::render(template, &notes[note].fields)?))
            });
            let front = front.clone();
            notes[note].reviews.push((row.get(0)?, ImportedReview {
                answered_at_ms: row.get(0)?,
                rating: ease as u8,
                // Negative intervals are learning steps in seconds, not days.
                interval_days: interval.max(0),
                duration_ms: row.get::<_, i64>(4)?.clamp(0, i64::from(u32::MAX)) as u32,
                card: Some(card),
                front,
            }));
        }
    }
    Ok(notes)
}

fn stable_id(text: &str) -> i64 {
    let digest = Sha1::digest(text.as_bytes());
    i64::from_be_bytes(digest[..8].try_into().unwrap_or_default()).rem_euclid(1 << 52) + 1
}

fn checksum(first: &str) -> i64 {
    let plain = crate::anki_text::plain(first);
    let digest = Sha1::digest(plain.as_bytes());
    i64::from(u32::from_be_bytes(digest[..4].try_into().unwrap_or_default()))
}

fn schema(deck: &AnkiDeckExport, now_ms: i64, deck_id: i64, model_id: i64) -> [String; 4] {
    let now = now_ms / 1000;
    let fields: Vec<Value> = deck.field_names.iter().enumerate().map(|(ord, name)| json!({
        "name": name, "ord": ord, "sticky": false, "rtl": false, "font": "Arial", "size": 20, "media": []
    })).collect();
    let first = deck.field_names.first().cloned().unwrap_or_default();
    let answer: String = deck.field_names.iter().skip(1).map(|name| format!("{{{{{name}}}}}<br>")).collect();
    let models = json!({ model_id.to_string(): {
        "id": model_id, "name": deck.note_type, "type": 0, "mod": now, "usn": -1, "sortf": 0, "did": deck_id,
        "tmpls": [{ "name": "Card 1", "ord": 0, "qfmt": format!("{{{{{first}}}}}"),
            "afmt": format!("{{{{FrontSide}}}}<hr id=answer>{answer}"), "bqfmt": "", "bafmt": "", "did": null, "bfont": "", "bsize": 0 }],
        "flds": fields, "css": ".card { font-family: arial; font-size: 20px; text-align: center; }",
        "latexPre": "\\documentclass[12pt]{article}\n\\begin{document}\n", "latexPost": "\\end{document}", "latexsvg": false,
        "req": [[0, "any", [0]]], "tags": [], "vers": []
    }});
    let deck_entry = |id: i64, name: &str| json!({
        "id": id, "name": name, "mod": now, "usn": -1, "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0],
        "timeToday": [0, 0], "collapsed": false, "browserCollapsed": false, "desc": "", "dyn": 0, "conf": 1,
        "extendNew": 0, "extendRev": 0
    });
    let decks = json!({ "1": deck_entry(1, "Default"), deck_id.to_string(): deck_entry(deck_id, &deck.deck) });
    let dconf = json!({ "1": {
        "id": 1, "name": "Default", "mod": 0, "usn": 0, "maxTaken": 60, "autoplay": true, "timer": 0, "replayq": true, "dyn": false,
        "new": { "delays": [1, 10], "ints": [1, 4, 0], "initialFactor": 2500, "order": 1, "perDay": 20, "bury": false },
        "lapse": { "delays": [10], "mult": 0, "minInt": 1, "leechFails": 8, "leechAction": 1 },
        "rev": { "perDay": 200, "ease4": 1.3, "ivlFct": 1, "maxIvl": 36500, "bury": false, "hardFactor": 1.2 }
    }});
    let conf = json!({
        "nextPos": deck.notes.len() + 1, "estTimes": true, "activeDecks": [deck_id], "sortType": "noteFld", "timeLim": 0,
        "sortBackwards": false, "addToCur": true, "curDeck": deck_id, "newSpread": 0, "dueCounts": true,
        "curModel": model_id, "collapseTime": 1200
    });
    [conf.to_string(), models.to_string(), decks.to_string(), dconf.to_string()]
}

/// Writes a new schema 11 collection holding one deck and one note type.
pub fn write_anki_collection(path: &Path, deck: &AnkiDeckExport, now_ms: i64) -> Result<(), StorageError> {
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA journal_mode=DELETE;
         CREATE TABLE col(id integer primary key,crt integer not null,mod integer not null,scm integer not null,ver integer not null,dty integer not null,usn integer not null,ls integer not null,conf text not null,models text not null,decks text not null,dconf text not null,tags text not null);
         CREATE TABLE notes(id integer primary key,guid text not null,mid integer not null,mod integer not null,usn integer not null,tags text not null,flds text not null,sfld integer not null,csum integer not null,flags integer not null,data text not null);
         CREATE TABLE cards(id integer primary key,nid integer not null,did integer not null,ord integer not null,mod integer not null,usn integer not null,type integer not null,queue integer not null,due integer not null,ivl integer not null,factor integer not null,reps integer not null,lapses integer not null,left integer not null,odue integer not null,odid integer not null,flags integer not null,data text not null);
         CREATE TABLE revlog(id integer primary key,cid integer not null,usn integer not null,ease integer not null,ivl integer not null,lastIvl integer not null,factor integer not null,time integer not null,type integer not null);
         CREATE TABLE graves(usn integer not null,oid integer not null,type integer not null);
         CREATE INDEX ix_notes_usn on notes(usn); CREATE INDEX ix_cards_usn on cards(usn); CREATE INDEX ix_revlog_usn on revlog(usn);
         CREATE INDEX ix_cards_nid on cards(nid); CREATE INDEX ix_cards_sched on cards(did,queue,due);
         CREATE INDEX ix_revlog_cid on revlog(cid); CREATE INDEX ix_notes_csum on notes(csum);",
    )?;
    let deck_id = stable_id(&format!("deck:{}", deck.deck));
    let model_id = stable_id(&format!("note-type:{}:{}", deck.note_type, deck.field_names.join("\u{1f}")));
    let created = now_ms / 1000 - (now_ms / 1000).rem_euclid(86_400);
    let [conf, models, decks, dconf] = schema(deck, now_ms, deck_id, model_id);
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO col VALUES(1,?1,?2,?2,11,0,0,0,?3,?4,?5,?6,'{}')",
        params![created, now_ms, conf, models, decks, dconf],
    )?;
    let mut revlog_ids = std::collections::BTreeSet::new();
    for (position, note) in deck.notes.iter().enumerate() {
        let values: Vec<&str> = note.fields.iter().map(|(_, value)| value.as_str()).collect();
        let first = values.first().copied().unwrap_or_default();
        tx.execute(
            "INSERT INTO notes VALUES(?1,?2,?3,?4,-1,?5,?6,?7,?8,0,'')",
            params![note.id, note.guid, model_id, note.modified, format!(" {} ", note.tags.join(" ")),
                values.join("\u{1f}"), crate::anki_text::plain(first), checksum(first)],
        )?;
        let last = note.reviews.last().map(|(_, review)| review);
        let (kind, due, interval) = match last {
            Some(review) => (2, (review.answered_at_ms / 1000 - created) / 86_400 + review.interval_days, review.interval_days),
            None => (0, position as i64 + 1, 0),
        };
        let lapses = note.reviews.iter().filter(|(_, review)| review.rating == 1).count() as i64;
        tx.execute(
            "INSERT INTO cards VALUES(?1,?1,?2,0,?3,-1,?4,?4,?5,?6,2500,?7,?8,0,0,0,0,'')",
            params![note.id, deck_id, note.modified, kind, due, interval, note.reviews.len() as i64, lapses],
        )?;
        for (id, review) in &note.reviews {
            let mut id = *id;
            while !revlog_ids.insert(id) {
                id += 1;
            }
            tx.execute(
                "INSERT INTO revlog VALUES(?1,?2,-1,?3,?4,0,2500,?5,1)",
                params![id, note.id, review.rating, review.interval_days, review.duration_ms],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}
