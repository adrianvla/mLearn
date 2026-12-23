//! v2 profile copies ("Export All Data" ZIP or a copied profile folder), as written by
//! mlearn-ts 39c83e89 `dataExportImport.ts` and `flashcardStorage.ts`. Flashcards become Material
//! with their review history; word knowledge is read by `exchange_v2_knowledge`. Everything without a
//! v3 owner is reported and kept with the item's origin, never interpreted.
use crate::{
    exchange_source::{Issues, Source, StagedItem, StagedKnowledge, StagedMedia, io, media_kind, rejected},
    exchange_v2_knowledge,
    execution::Failure,
};
use mlearn_core::{EXCHANGE_ITEMS, ExchangeIssueReason, MaterialMediaKind};
use mlearn_storage::ExchangeText;
use serde_json::{Map, Value};
use std::path::Path;

const STORE_BYTES: u64 = 256 * 1024 * 1024;
const MEDIA_BYTES: u64 = 128 * 1024 * 1024;

/// Profile files with no v3 owner in this importer; reported by name when present.
const UNMAPPED_FILES: [(&str, &str); 5] = [
    ("world.json", "conversations"),
    ("settings.json", "settings"),
    ("kv-store.json", "settings"),
    ("voice-samples.json", "voice samples"),
    ("media-stats", "watch statistics"),
];

/// The learner-facing name for a v2 card field without a v3 owner.
pub(crate) fn subject(field: &str) -> &str {
    match field {
        "state" | "ease" | "interval" | "dueDate" | "reviews" | "lapses" | "learningStep" | "lastReviewed"
        | "retentionCache" | "scheduleActionOwners" | "scheduleActionGenerations" | "suspended" | "buried" => "schedule",
        "createdAt" | "lastUpdated" => "dates",
        "pos" => "part of speech",
        other => other,
    }
}

const MAPPED: [&str; 9] = ["type", "front", "word", "back", "definition", "reading", "example", "context", "imageUrl"];

fn text(content: &Map<String, Value>, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| content.get(*key).and_then(Value::as_str).filter(|value| !value.trim().is_empty()))
        .unwrap_or_default()
        .chars()
        .take(16_384)
        .collect()
}

fn media_reference(url: &str) -> Option<(&'static str, String, MaterialMediaKind)> {
    let (scheme, rest) = url.split_once("://")?;
    let (directory, kind) = match scheme {
        "flashcard-image" => ("flashcard-images", MaterialMediaKind::Image),
        "flashcard-audio" => ("flashcard-audio", MaterialMediaKind::Audio),
        "flashcard-video" => ("flashcard-videos", MaterialMediaKind::Video),
        _ => return None,
    };
    let file = rest.split(['?', '#']).next()?.replace("%20", " ");
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return None;
    }
    Some((directory, file, kind))
}

pub(crate) fn is_v2(source: &mut Source) -> bool {
    source.contains("flashcards.json")
}

pub(crate) fn read(
    source: &mut Source,
    staging: &Path,
    issues: &mut Issues,
) -> Result<(Vec<StagedItem>, Vec<StagedKnowledge>), Failure> {
    for (file, subject) in UNMAPPED_FILES {
        if source.contains(file) {
            issues.add(ExchangeIssueReason::Unmapped, subject);
        }
    }
    let store = source
        .text("flashcards.json", staging, STORE_BYTES)?
        .ok_or_else(|| rejected("This file is not a supported export"))?;
    let store: Value = serde_json::from_str(&store).map_err(|_| rejected("The profile's flashcards can't be read"))?;
    let cards = store
        .get("flashcards")
        .and_then(Value::as_object)
        .ok_or_else(|| rejected("The profile's flashcards can't be read"))?;
    if cards.len() > EXCHANGE_ITEMS {
        return Err(rejected("The profile holds more items than one import accepts"));
    }
    let mut journal = exchange_v2_knowledge::journal(source, staging, issues)?;
    let media_directory = staging.join("media");
    std::fs::create_dir_all(&media_directory).map_err(io)?;
    let mut items = Vec::new();
    for (key, card) in cards {
        let Some(card) = card.as_object() else {
            issues.add(ExchangeIssueReason::Invalid, "flashcard");
            continue;
        };
        let id = card.get("id").and_then(Value::as_str).unwrap_or(key);
        let content = card.get("content").and_then(Value::as_object).cloned().unwrap_or_default();
        let phrase = text(&content, &["front", "word"]);
        if phrase.is_empty() || id.len() > 128 {
            issues.add(ExchangeIssueReason::Invalid, "flashcard");
            continue;
        }
        let mut media = Vec::new();
        for field in ["imageUrl", "audioUrl", "videoUrl"] {
            let Some(url) = content.get(field).and_then(Value::as_str).filter(|url| !url.is_empty()) else {
                continue;
            };
            let Some((directory, file, kind)) = media_reference(url) else {
                issues.add(ExchangeIssueReason::Unmapped, field);
                continue;
            };
            let staged = media_directory.join(format!("{}-{}", items.len(), media.len()));
            let present = media_kind(&file) == Some(kind)
                && source.extract(&format!("{directory}/{file}"), &staged, MEDIA_BYTES)?;
            match if present { StagedMedia::supported(staged, kind, file.clone())? } else { None } {
                Some(supported) => media.push(supported),
                None => issues.add(ExchangeIssueReason::MissingMedia, &file),
            }
        }
        let mut unmapped = Map::new();
        for (name, value) in &content {
            if !MAPPED.contains(&name.as_str()) && !matches!(name.as_str(), "audioUrl" | "videoUrl") {
                unmapped.insert(name.clone(), value.clone());
            }
        }
        for (name, value) in card {
            if !matches!(name.as_str(), "id" | "content" | "language") {
                unmapped.insert(name.clone(), value.clone());
            }
        }
        let subjects: std::collections::BTreeSet<&str> = unmapped.keys().map(|name| subject(name)).collect();
        for name in subjects {
            issues.add(ExchangeIssueReason::Unmapped, name);
        }
        let mut payload = serde_json::json!({ "unmapped": unmapped });
        if serde_json::to_vec(&payload).map_or(true, |bytes| bytes.len() > 60_000) {
            issues.add(ExchangeIssueReason::Invalid, "oversized card details");
            payload = serde_json::json!({ "unmapped": {} });
        }
        let example = text(&content, &["example"]);
        let origin = format!("mlearn-v2:card:{id}");
        let reviews = journal
            .reviews
            .remove(id)
            .unwrap_or_default()
            .into_iter()
            .map(|(review, imported)| (origin.clone(), review, imported))
            .collect();
        items.push(StagedItem {
            origin,
            language: card.get("language").and_then(Value::as_str).map(|value| value.chars().take(32).collect()),
            package_id: None,
            material_id: None,
            text: ExchangeText {
                phrase,
                reading: Some(text(&content, &["reading"])),
                meaning: Some(text(&content, &["back", "definition"])),
                context: Some(text(&content, &["context"])),
                notes: None,
                examples: Some(if example.is_empty() { Vec::new() } else { vec![example] }),
            },
            full: None,
            media,
            reviews,
            payload,
            linked: Vec::new(),
            peer_modified: None,
        });
    }
    let knowledge = exchange_v2_knowledge::read(&store, &mut journal, issues)?;
    for _ in journal.reviews {
        issues.add(ExchangeIssueReason::Unmapped, "past reviews without an imported card");
    }
    Ok((items, knowledge))
}
