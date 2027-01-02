//! The layer of a school: its own words and its own meanings, as an ordinary dictionary pack.
use crate::{
    Result,
    curriculum::{Curriculum, Entry},
    pack::{Pack, SCHEMA, SCHEMA_VERSION, split},
    text::fold,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};
use unicode_normalization::UnicodeNormalization;

const MAX_TEXT: usize = 200;
const MAX_KEY: usize = 256;

/// 3 to 64 small letters, digits, dots and hyphens, as for every pack.
pub fn check_id(id: &str) -> Result<()> {
    let inside = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = id.as_bytes();
    let good = (3..=64).contains(&bytes.len())
        && bytes.iter().all(|b| inside(b) || matches!(b, b'.' | b'-'))
        && bytes.first().is_some_and(inside)
        && bytes.last().is_some_and(inside);
    good.then_some(()).ok_or_else(|| {
        "The name of a school has 3 to 64 small letters, digits, dots and hyphens.".into()
    })
}

pub struct About<'a> {
    pub name: &'a str,
    pub license: &'a str,
}

/// As a pack holds it: in one line, whatever a cell of a table had.
fn short(text: &str, limit: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    line.nfc().take(limit).collect::<String>().trim().to_owned()
}

fn meaning(entry: &Entry, pack: &Pack) -> Option<(String, Value)> {
    let own = if entry.own_meanings.is_empty() {
        entry.meaning.clone()
    } else {
        entry.own_meanings.join("; ")
    };
    let each = split(&own)
        .into_iter()
        .map(|text| match pack.with_article(text) {
            (Some(article), text) => json!({"text": short(&text, MAX_TEXT), "article": article}),
            (None, text) => json!({"text": short(&text, MAX_TEXT)}),
        });
    let mut texts = Vec::<Value>::new();
    for text in each {
        if texts.len() < 12 && !texts.contains(&text) {
            texts.push(text);
        }
    }
    if texts.is_empty() {
        return None;
    }
    let digest = format!("{:x}", Sha256::digest(fold(&own)));
    let name = format!("list-{}", &digest[..12]);
    Some((
        name.clone(),
        json!({"name": name, "texts": texts, "source": "list"}),
    ))
}

/// Writes the pack to a new file and says how many words it has.
pub fn write(path: &Path, list: &Curriculum, pack: &Pack, about: &About) -> Result<usize> {
    let id = list
        .school
        .as_deref()
        .ok_or("A pack of a school needs --school.")?;
    let mut items = BTreeMap::<String, (Vec<(String, Value)>, Option<Value>)>::new();
    let mut forms = BTreeMap::<String, Vec<String>>::new();
    for entry in list.entries().filter(|entry| entry.has_own_meaning()) {
        let (Some(name), Some((key, meaning))) = (
            entry.item.as_ref().or(entry.own.as_ref()),
            meaning(entry, pack),
        ) else {
            continue;
        };
        if "item/".len() + name.len() > MAX_KEY {
            return Err(format!(
                "A word of the list is too long for a pack: {}",
                entry.word
            ));
        }
        let (meanings, word) = items.entry(name.clone()).or_default();
        if !meanings.iter().any(|(known, _)| *known == key) && meanings.len() < 24 {
            meanings.push((key, meaning));
        }
        if entry.item.is_none() && word.is_none() {
            let title = short(&entry.title, 100);
            let fact =
                json!({"label": short(about.name, 60), "value": short(&entry.word, MAX_TEXT)});
            forms
                .entry(format!("form/{}", fold(&title)))
                .or_default()
                .push(name.clone());
            *word = Some(json!({"title": title, "facts": [fact]}));
        }
    }
    let count = items.len();
    let mut entries: BTreeMap<String, Value> = forms
        .into_iter()
        .map(|(form, names)| (form, json!(names)))
        .collect();
    for (name, (meanings, word)) in items {
        let meanings: Vec<Value> = meanings.into_iter().map(|(_, meaning)| meaning).collect();
        let mut record = json!({"meanings": meanings});
        if let Some(word) = word {
            record["word"] = word;
        }
        entries.insert(format!("item/{name}"), record);
    }
    let digest = format!("{:x}", Sha256::digest(json!(entries).to_string()));
    let source = json!({"id": "list", "name": about.name, "license": about.license, "attribution": about.name});
    let mut metadata = json!({
        "schema": SCHEMA, "schemaVersion": SCHEMA_VERSION,
        "id": id, "version": format!("1-{}", &digest[..12]), "name": about.name,
        "language": pack.language, "meaningLanguage": pack.meaning_language,
        "meaningLanguageName": pack.meaning_language_name,
        "words": {"package": pack.words.package, "release": pack.words.release},
        "license": about.license, "attribution": about.name, "sources": [source], "items": count,
    });
    if !pack.leading_words.is_empty() {
        metadata["leadingWords"] = json!(pack.leading_words);
    }
    entries.insert("metadata".into(), metadata);
    save(path, &entries).map_err(|error| format!("The pack cannot be written: {error}"))?;
    Ok(count)
}

fn save(
    path: &Path,
    entries: &BTreeMap<String, Value>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;",
    )?;
    let all = db.transaction()?;
    for (key, value) in entries {
        let plain = value.to_string().into_bytes();
        all.execute("INSERT INTO resource_entries VALUES(?1, ?2)", (key, plain))?;
    }
    all.commit()?;
    Ok(())
}
