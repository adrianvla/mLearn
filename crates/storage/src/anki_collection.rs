//! Writes Anki collection files in the schema 11 layout, the layout every Anki version imports.
use crate::StorageError;
use mlearn_core::ImportedReview;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::path::Path;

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

/// The note type of everything mLearn writes for Anki.
pub const OWN_TYPE: &str = "mLearn";
pub const OWN_FIELDS: [&str; 7] = [
    "Phrase", "Reading", "Meaning", "Context", "Notes", "Examples", "Media",
];

fn kind_id(name: &str, fields: &[impl AsRef<str>]) -> i64 {
    let fields: Vec<_> = fields.iter().map(AsRef::as_ref).collect();
    stable_id(&format!("note-type:{name}:{}", fields.join("\u{1f}")))
}

/// The number of that note type. Anki keeps it, whatever the type is called there.
#[must_use]
pub fn own_kind() -> i64 {
    kind_id(OWN_TYPE, &OWN_FIELDS)
}

fn stable_id(text: &str) -> i64 {
    let digest = Sha1::digest(text.as_bytes());
    i64::from_be_bytes(digest[..8].try_into().unwrap_or_default()).rem_euclid(1 << 52) + 1
}

fn checksum(first: &str) -> i64 {
    let plain = crate::anki_text::plain(first);
    let digest = Sha1::digest(plain.as_bytes());
    i64::from(u32::from_be_bytes(
        digest[..4].try_into().unwrap_or_default(),
    ))
}

fn schema(deck: &AnkiDeckExport, now_ms: i64, deck_id: i64, model_id: i64) -> [String; 4] {
    let now = now_ms / 1000;
    let fields: Vec<Value> = deck.field_names.iter().enumerate().map(|(ord, name)| json!({
        "name": name, "ord": ord, "sticky": false, "rtl": false, "font": "Arial", "size": 20, "media": []
    })).collect();
    let first = deck.field_names.first().cloned().unwrap_or_default();
    let answer: String = deck
        .field_names
        .iter()
        .skip(1)
        .map(|name| format!("{{{{{name}}}}}<br>"))
        .collect();
    let models = json!({ model_id.to_string(): {
        "id": model_id, "name": deck.note_type, "type": 0, "mod": now, "usn": -1, "sortf": 0, "did": deck_id,
        "tmpls": [{ "name": "Card 1", "ord": 0, "qfmt": format!("{{{{{first}}}}}"),
            "afmt": format!("{{{{FrontSide}}}}<hr id=answer>{answer}"), "bqfmt": "", "bafmt": "", "did": null, "bfont": "", "bsize": 0 }],
        "flds": fields, "css": ".card { font-family: arial; font-size: 20px; text-align: center; }",
        "latexPre": "\\documentclass[12pt]{article}\n\\begin{document}\n", "latexPost": "\\end{document}", "latexsvg": false,
        "req": [[0, "any", [0]]], "tags": [], "vers": []
    }});
    let deck_entry = |id: i64, name: &str| {
        json!({
            "id": id, "name": name, "mod": now, "usn": -1, "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0],
            "timeToday": [0, 0], "collapsed": false, "browserCollapsed": false, "desc": "", "dyn": 0, "conf": 1,
            "extendNew": 0, "extendRev": 0
        })
    };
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
    [
        conf.to_string(),
        models.to_string(),
        decks.to_string(),
        dconf.to_string(),
    ]
}

/// Writes a new schema 11 collection holding one deck and one note type.
pub fn write_anki_collection(
    path: &Path,
    deck: &AnkiDeckExport,
    now_ms: i64,
) -> Result<(), StorageError> {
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
    let model_id = kind_id(&deck.note_type, &deck.field_names);
    let created = now_ms / 1000 - (now_ms / 1000).rem_euclid(86_400);
    let [conf, models, decks, dconf] = schema(deck, now_ms, deck_id, model_id);
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO col VALUES(1,?1,?2,?2,11,0,0,0,?3,?4,?5,?6,'{}')",
        params![created, now_ms, conf, models, decks, dconf],
    )?;
    let mut revlog_ids = std::collections::BTreeSet::new();
    for (position, note) in deck.notes.iter().enumerate() {
        let values: Vec<&str> = note
            .fields
            .iter()
            .map(|(_, value)| value.as_str())
            .collect();
        let first = values.first().copied().unwrap_or_default();
        tx.execute(
            "INSERT INTO notes VALUES(?1,?2,?3,?4,-1,?5,?6,?7,?8,0,'')",
            params![
                note.id,
                note.guid,
                model_id,
                note.modified,
                format!(" {} ", note.tags.join(" ")),
                values.join("\u{1f}"),
                crate::anki_text::plain(first),
                checksum(first)
            ],
        )?;
        let last = note.reviews.last().map(|(_, review)| review);
        let (kind, due, interval) = match last {
            Some(review) => (
                2,
                (review.answered_at_ms / 1000 - created) / 86_400 + review.interval_days,
                review.interval_days,
            ),
            None => (0, position as i64 + 1, 0),
        };
        let lapses = note
            .reviews
            .iter()
            .filter(|(_, review)| review.rating == 1)
            .count() as i64;
        tx.execute(
            "INSERT INTO cards VALUES(?1,?1,?2,0,?3,-1,?4,?4,?5,?6,2500,?7,?8,0,0,0,0,'')",
            params![
                note.id,
                deck_id,
                note.modified,
                kind,
                due,
                interval,
                note.reviews.len() as i64,
                lapses
            ],
        )?;
        for (id, review) in &note.reviews {
            let mut id = *id;
            while !revlog_ids.insert(id) {
                id += 1;
            }
            tx.execute(
                "INSERT INTO revlog VALUES(?1,?2,-1,?3,?4,0,2500,?5,1)",
                params![
                    id,
                    note.id,
                    review.rating,
                    review.interval_days,
                    review.duration_ms
                ],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}
