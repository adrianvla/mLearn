//! mLearn 2 word knowledge and review history (mlearn-ts 39c83e89 `shared/types.ts`
//! `FlashcardStore`, `shared/knowledgeEvents.ts`). Word records are keyed `<language>:<sha256 of
//! the word>`; only records that carry the word text can reach a v3 target.
use crate::{
    exchange_source::{Issues, Source, StagedKnowledge, io},
    execution::Failure,
};
use mlearn_core::{EXCHANGE_ITEMS, ExchangeFormat, ExchangeIssueReason, ImportedKnowledgeStatus, ImportedReview};
use mlearn_storage::KnowledgeImportKind;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const JOURNAL_EVENTS: usize = 500_000;
const LEGACY_JOURNAL_BYTES: u64 = 256 * 1024 * 1024;
const WORD_HISTORY_BYTES: usize = 48 * 1024;
const DAY_MS: i64 = 86_400_000;

/// The journal grouped by word key, plus each card's own review history.
#[derive(Default)]
pub(crate) struct Journal {
    events: BTreeMap<String, Vec<Value>>,
    retracted: BTreeSet<String>,
    pub reviews: BTreeMap<String, Vec<(String, ImportedReview)>>,
}

fn attempt(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() && text.len() <= 128 => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// One scheduler answer on one card; the attempt identity keeps a multi-row answer a single review.
fn review(event: &Value) -> Option<(String, String, ImportedReview)> {
    if !matches!(event["kind"].as_str(), Some("rating" | "review")) {
        return None;
    }
    let card = event["schedulerCardId"].as_str().filter(|id| !id.is_empty() && id.len() <= 128)?;
    let rating = match event["rating"].as_str()? {
        "again" => 1,
        "hard" => 2,
        "good" => 3,
        "easy" => 4,
        _ => return None,
    };
    let t = event["t"].as_i64()?;
    let id = attempt(&event["attemptId"]).or_else(|| attempt(&event["eventId"])).unwrap_or_else(|| t.to_string());
    let latency = if event["stalled"] == true {
        0
    } else {
        event["activeLatencyMs"].as_i64().or_else(|| event["latencyMs"].as_i64()).unwrap_or(0)
    };
    Some((card.to_owned(), id, ImportedReview {
        answered_at_ms: t,
        rating,
        interval_days: event["intervalAfter"].as_i64().unwrap_or(0).max(0) / DAY_MS,
        duration_ms: latency.clamp(0, i64::from(u32::MAX)) as u32,
    }))
}

pub(crate) fn journal(source: &mut Source, staging: &Path, issues: &mut Issues) -> Result<Journal, Failure> {
    let mut rows: Vec<(String, Value)> = Vec::new();
    let database = staging.join("knowledge-history.sqlite3");
    if source.extract("knowledge-history.sqlite3", &database, mlearn_core::EXCHANGE_ENTRY_BYTES)? {
        match mlearn_storage::v2_journal::read_v2_journal(&database, JOURNAL_EVENTS) {
            Ok(journal) => {
                if journal.compacted {
                    issues.add(ExchangeIssueReason::Unmapped, "compacted v2 knowledge history");
                }
                for _ in 0..journal.oversized {
                    issues.add(ExchangeIssueReason::Invalid, "knowledge history event");
                }
                for (key, json) in journal.events {
                    match serde_json::from_str(&json) {
                        Ok(event) => rows.push((key, event)),
                        Err(_) => issues.add(ExchangeIssueReason::Invalid, "knowledge history event"),
                    }
                }
            }
            Err(_) => issues.add(ExchangeIssueReason::Invalid, "knowledge history"),
        }
        std::fs::remove_file(&database).map_err(io)?;
    }
    if source.contains("knowledge-history.sqlite3-wal") {
        issues.add(ExchangeIssueReason::Unmapped, "uncheckpointed v2 knowledge history; use Export All Data in mLearn 2");
    }
    // A journal that was never moved into the database still holds its events in this file.
    if let Some(text) = source.text("knowledge-events.json", staging, LEGACY_JOURNAL_BYTES)? {
        match serde_json::from_str::<Map<String, Value>>(&text) {
            Ok(log) => {
                for (key, events) in log {
                    for event in events.as_array().into_iter().flatten() {
                        if rows.len() == JOURNAL_EVENTS {
                            return Err(crate::exchange_source::rejected("The knowledge history holds more events than one import accepts"));
                        }
                        rows.push((key.clone(), event.clone()));
                    }
                }
            }
            Err(_) => issues.add(ExchangeIssueReason::Invalid, "knowledge history"),
        }
    }
    // Prefer the scheduler's review row over any rating observation for the same answer.
    rows.sort_by_key(|(_, event)| (event["t"].as_i64(), event["kind"] != "review"));
    let retracted = rows
        .iter()
        .filter(|(_, event)| event["kind"] == "retraction")
        .filter_map(|(_, event)| attempt(&event["retracts"]))
        .collect();
    let mut journal = Journal { retracted, ..Journal::default() };
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for (key, event) in rows {
        if let Some((card, id, review)) = review(&event)
            && !journal.retracted.contains(&id)
            && seen.insert((card.clone(), id.clone()))
        {
            journal.reviews.entry(card).or_default().push((id, review));
        }
        journal.events.entry(key).or_default().push(event);
    }
    Ok(journal)
}

/// The word's own journal events, newest kept when they exceed the bound.
fn history(journal: &mut Journal, key: &str, issues: &mut Issues) -> Vec<Value> {
    let mut events = journal.events.remove(key).unwrap_or_default();
    let mut bytes = 0;
    let keep = events
        .iter()
        .rev()
        .take_while(|event| {
            bytes += serde_json::to_vec(event).map_or(usize::MAX, |encoded| encoded.len());
            bytes <= WORD_HISTORY_BYTES
        })
        .count();
    if keep < events.len() {
        issues.add(ExchangeIssueReason::Invalid, "older knowledge history of a word");
        events.drain(..events.len() - keep);
    }
    events
}

fn status(value: &Value) -> Option<ImportedKnowledgeStatus> {
    match value.as_str()? {
        "known" => Some(ImportedKnowledgeStatus::Known),
        "learning" => Some(ImportedKnowledgeStatus::Learning),
        "unknown" => Some(ImportedKnowledgeStatus::Unknown),
        _ => None,
    }
}

/// A v2 status transition is historical, not a recomputation from ease using v3 policy.
fn inferred_status(events: &[Value], journal: &Journal) -> Option<(ImportedKnowledgeStatus, i64)> {
    events.iter().rev().find_map(|event| {
        if event["kind"] != "status" || event["aspect"] != "meaning"
            || attempt(&event["attemptId"]).is_some_and(|id| journal.retracted.contains(&id))
        {
            return None;
        }
        Some((status(&event["toStatus"])?, event["t"].as_i64()?))
    })
}

fn word(entry: &Value) -> Option<String> {
    entry["word"].as_str().map(str::trim).filter(|word| !word.is_empty() && word.len() <= 256).map(str::to_owned)
}

fn language(key: &str, entry: &Value) -> Option<String> {
    entry["language"]
        .as_str()
        .or_else(|| key.split_once(':').map(|(language, _)| language))
        .filter(|language| !language.is_empty() && language.len() <= 32)
        .map(str::to_owned)
}

fn map<'a>(store: &'a Value, name: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    store[name].as_object().into_iter().flatten()
}

/// Learner statements and tracked words become knowledge records; study exclusions are kept as
/// such. A record without its word cannot be attached to any target and is only reported.
pub(crate) fn read(store: &Value, journal: &mut Journal, issues: &mut Issues) -> Result<Vec<StagedKnowledge>, Failure> {
    let known_untracked: BTreeSet<&String> = map(store, "knownUntracked").filter(|(_, marked)| **marked == json!(true)).map(|(key, _)| key).collect();
    let mut texts: BTreeMap<&String, String> = BTreeMap::new();
    for name in ["wordCandidates", "suggestedFlashcards", "ignoredWords"] {
        for (key, entry) in map(store, name) {
            if let Some(word) = word(entry) {
                texts.entry(key).or_insert(word);
            }
        }
    }
    let mut records = Vec::new();
    for (key, entry) in map(store, "wordKnowledge") {
        let (Some(word), Some(language)) = (word(entry), language(key, entry)) else {
            issues.add(ExchangeIssueReason::Invalid, "word knowledge");
            continue;
        };
        let marked = known_untracked.contains(key);
        let events = history(journal, key, issues);
        let (kind, status, at_ms) = match status(&entry["claim"]) {
            Some(claim) => (KnowledgeImportKind::Assertion, Some(claim), entry["claimAt"].as_i64()),
            None if marked => (KnowledgeImportKind::Assertion, Some(ImportedKnowledgeStatus::Known), entry["lastStatusChange"].as_i64()),
            None => match inferred_status(&events, journal) {
                Some((state, at)) => (KnowledgeImportKind::Inference, Some(state), Some(at)),
                None => (KnowledgeImportKind::Inference, None, entry["lastSeen"].as_i64()),
            },
        };
        if entry["access"].as_object().is_some_and(|entries| !entries.is_empty()) {
            issues.add(ExchangeIssueReason::Unmapped, "word knowledge for specific skills");
        }
        records.push(StagedKnowledge {
            format: ExchangeFormat::MlearnV2,
            origin: format!("mlearn-v2:word:{key}"),
            language: Some(language),
            package_id: None,
            word: Some(word),
            kind,
            status,
            at_ms,
            seen: entry["timesSeen"].as_u64().map(|seen| seen.min(u64::from(u32::MAX)) as u32),
            resolved: None,
            payload: json!({ "entry": entry, "knownUntracked": marked, "events": events }),
        });
    }
    for key in known_untracked {
        if store["wordKnowledge"].get(key.as_str()).is_some() {
            continue;
        }
        let word = texts.get(key).cloned();
        if word.is_none() {
            issues.add(ExchangeIssueReason::Unmapped, "known words stored without their text");
        }
        let events = history(journal, key, issues);
        records.push(StagedKnowledge {
            format: ExchangeFormat::MlearnV2,
            origin: format!("mlearn-v2:word:{key}"),
            language: language(key, &Value::Null),
            package_id: None,
            word,
            kind: KnowledgeImportKind::Assertion,
            status: Some(ImportedKnowledgeStatus::Known),
            at_ms: None,
            seen: None,
            resolved: None,
            payload: json!({ "knownUntracked": true, "events": events }),
        });
    }
    for (key, entry) in map(store, "ignoredWords") {
        let (Some(word), Some(language)) = (word(entry), language(key, entry)) else {
            issues.add(ExchangeIssueReason::Invalid, "ignored word");
            continue;
        };
        issues.add(ExchangeIssueReason::Unmapped, "word study exclusions");
        records.push(StagedKnowledge {
            format: ExchangeFormat::MlearnV2,
            origin: format!("mlearn-v2:ignored:{key}"),
            language: Some(language),
            package_id: None,
            word: Some(word),
            kind: KnowledgeImportKind::Exclusion,
            status: None,
            at_ms: entry["updatedAt"].as_i64().or_else(|| entry["ignoredAt"].as_i64()),
            seen: None,
            resolved: None,
            payload: json!({ "entry": entry }),
        });
    }
    let keys: Vec<_> = journal.events.keys().cloned().collect();
    for key in keys {
        issues.add(ExchangeIssueReason::Unmapped, "knowledge history stored without its word");
        let events = history(journal, &key, issues);
        records.push(StagedKnowledge {
            format: ExchangeFormat::MlearnV2,
            origin: format!("mlearn-v2:journal:{key}"),
            language: language(&key, &Value::Null),
            package_id: None,
            word: None,
            kind: KnowledgeImportKind::Inference,
            status: None,
            at_ms: None,
            seen: None,
            resolved: None,
            payload: json!({ "events": events }),
        });
    }
    if records.len() > EXCHANGE_ITEMS {
        return Err(crate::exchange_source::rejected("The profile holds more words than one import accepts"));
    }
    for (name, subject) in [("grammarKnowledge", "grammar knowledge"), ("suggestedFlashcards", "suggested items"), ("wordCandidates", "word candidates")] {
        if store[name].as_object().is_some_and(|entries| !entries.is_empty()) {
            issues.add(ExchangeIssueReason::Unmapped, subject);
        }
    }
    Ok(records)
}
