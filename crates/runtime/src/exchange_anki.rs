//! Anki notes as Material: legacy-layout packages (.apkg/.colpkg) and notes from a live peer
//! share one field mapping. Review log entries stay external history of their note.
use crate::{
    exchange_source::{Issues, Source, StagedContent, StagedItem, StagedMedia, io, media_kind, rejected},
    execution::Failure,
};
use mlearn_core::{EXCHANGE_ITEMS, ExchangeIssueReason};
use mlearn_storage::{anki_collection::AnkiNote, anki_text};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, path::Path};

const COLLECTION_BYTES: u64 = 256 * 1024 * 1024;
const MEDIA_BYTES: u64 = 128 * 1024 * 1024;

/// Which note fields hold the phrase, reading and meaning. An explicit mapping must match;
/// otherwise conventional names are tried and the first field is the phrase, as Anki sorts by it.
pub(crate) struct FieldMapping {
    pub phrase: Vec<String>,
    pub reading: Vec<String>,
    pub meaning: Vec<String>,
    pub explicit: bool,
}

impl FieldMapping {
    pub fn conventional() -> Self {
        let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect();
        Self {
            phrase: names(&["Phrase", "Expression", "Front", "Word"]),
            reading: names(&["Reading", "Pronunciation"]),
            meaning: names(&["Meaning", "Back", "Definition", "Translation"]),
            explicit: false,
        }
    }
}

fn take(fields: &mut Vec<(String, String)>, names: &[String]) -> Option<String> {
    let index = names
        .iter()
        .find_map(|name| fields.iter().position(|(field, _)| field.eq_ignore_ascii_case(name)))?;
    Some(fields.remove(index).1)
}

/// Maps one note. `media` turns a referenced file name into a staged file, or None when absent.
pub(crate) fn map_note(
    note: AnkiNote,
    mapping: &FieldMapping,
    issues: &mut Issues,
    media: &mut dyn FnMut(&str) -> Result<Option<StagedMedia>, Failure>,
) -> Result<Option<StagedItem>, Failure> {
    let mut fields = note.fields;
    let referenced: Vec<String> = fields.iter().flat_map(|(_, value)| anki_text::media(value)).collect();
    let phrase = match take(&mut fields, &mapping.phrase) {
        Some(phrase) => phrase,
        None if mapping.explicit => {
            issues.add(ExchangeIssueReason::MissingField, &note.note_type);
            return Ok(None);
        }
        None if fields.is_empty() => String::new(),
        None => fields.remove(0).1,
    };
    let phrase = anki_text::plain(&phrase);
    if phrase.is_empty() {
        issues.add(ExchangeIssueReason::Invalid, "note without a phrase");
        return Ok(None);
    }
    let reading = take(&mut fields, &mapping.reading).map(|value| anki_text::plain(&value)).unwrap_or_default();
    let meaning = take(&mut fields, &mapping.meaning).map(|value| anki_text::plain(&value)).unwrap_or_default();
    let context = take(&mut fields, &["Context".into()]).map(|value| anki_text::plain(&value)).unwrap_or_default();
    let notes = take(&mut fields, &["Notes".into()]).map(|value| anki_text::plain(&value)).unwrap_or_default();
    let examples: Vec<String> = take(&mut fields, &["Examples".into(), "Example".into(), "Sentence".into()])
        .map(|value| anki_text::plain(&value).lines().map(str::to_owned).collect())
        .unwrap_or_default();
    let mut unmapped = Map::new();
    for (name, value) in fields {
        if name.eq_ignore_ascii_case("Media") || value.trim().is_empty() {
            continue;
        }
        issues.add(ExchangeIssueReason::Unmapped, &name);
        unmapped.insert(name, Value::String(value.chars().take(4096).collect()));
    }
    let mut staged = Vec::new();
    for name in referenced {
        if staged.len() == 8 {
            issues.add(ExchangeIssueReason::Invalid, "more than eight media files");
            break;
        }
        match media(&name)? {
            Some(file) => staged.push(file),
            None => issues.add(ExchangeIssueReason::MissingMedia, &name),
        }
    }
    let origin = format!("anki:note:{}", note.id);
    Ok(Some(StagedItem {
        reviews: note
            .reviews
            .into_iter()
            .map(|(id, review)| (origin.clone(), format!("anki:revlog:{id}"), review))
            .collect(),
        origin,
        language: None,
        package_id: None,
        material_id: None,
        content: StagedContent { phrase, reading, meaning, context, notes, examples },
        full: None,
        media: staged,
        payload: serde_json::json!({
            "guid": note.guid, "noteType": note.note_type, "tags": note.tags, "unmapped": unmapped,
        }),
        linked: Vec::new(),
        peer_modified: Some(note.modified),
    }))
}

pub(crate) fn is_anki(source: &mut Source) -> bool {
    ["collection.anki2", "collection.anki21", "collection.anki21b"]
        .iter()
        .any(|name| source.contains(name))
}

pub(crate) fn read(source: &mut Source, staging: &Path, issues: &mut Issues) -> Result<Vec<StagedItem>, Failure> {
    if source.contains("collection.anki21b") {
        return Err(Failure::Protocol(
            "exchange_newer_anki",
            "This package uses a newer Anki format. In Anki, export it again with \"Support older Anki versions\" selected.".into(),
        ));
    }
    let collection = staging.join("collection.sqlite");
    if !source.extract("collection.anki21", &collection, COLLECTION_BYTES)?
        && !source.extract("collection.anki2", &collection, COLLECTION_BYTES)?
    {
        return Err(rejected("This file is not a supported export"));
    }
    let notes = mlearn_storage::anki_collection::read_anki_collection(&collection, EXCHANGE_ITEMS)
        .map_err(|error| rejected(&error.to_string()))?;
    std::fs::remove_file(&collection).map_err(io)?;
    let names: BTreeMap<String, String> = match source.text("media", staging, 64 * 1024 * 1024)? {
        Some(map) => serde_json::from_str::<BTreeMap<String, String>>(&map)
            .map_err(|_| rejected("The package's media list can't be read"))?
            .into_iter()
            .map(|(entry, name)| (name, entry))
            .collect(),
        None => BTreeMap::new(),
    };
    let directory = staging.join("media");
    std::fs::create_dir_all(&directory).map_err(io)?;
    let mapping = FieldMapping::conventional();
    let mut items = Vec::new();
    let mut counter = 0usize;
    for note in notes {
        let mut resolve = |name: &str| -> Result<Option<StagedMedia>, Failure> {
            let (Some(entry), Some(kind)) = (names.get(name), media_kind(name)) else {
                return Ok(None);
            };
            counter += 1;
            let path = directory.join(counter.to_string());
            Ok(source
                .extract(entry, &path, MEDIA_BYTES)?
                .then(|| StagedMedia { path, kind, name: name.to_owned() }))
        };
        if let Some(item) = map_note(note, &mapping, issues, &mut resolve)? {
            items.push(item);
        }
    }
    Ok(items)
}
