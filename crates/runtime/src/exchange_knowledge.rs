//! Imports staged word knowledge into the Knowledge owner. The language package decides which
//! targets a word can mean (its own analyzer), and the package's annotation capability is the one
//! the Inspector's Known control states, so an imported claim lands on the same key.
use crate::{
    Runtime,
    exchange_source::{Issues, StagedKnowledge},
    exchange_write::now_ms,
    execution::{Cancellation, Failure},
    guest_gate::GuestGate,
};
use mlearn_core::{AnalyzedToken, ExchangeIssueReason, ExchangeTally, ImportedKnowledgeStatus};
use mlearn_storage::{KnowledgeImport, KnowledgeImportKind, KnowledgeImportOutcome};
use serde_json::json;
use std::sync::Mutex;

const ANALYZE: &str = "text.analyze.v1";
/// The package analyzer's own batch bound.
const BATCH: usize = 16;

fn poisoned() -> Failure {
    Failure::Operation("Native runtime lock poisoned".into())
}

/// A word maps to the targets of the single word token the analyzer finds for it; a phrase, or a
/// word the package does not know, maps to none.
fn targets(word: &str, tokens: &[AnalyzedToken]) -> Vec<String> {
    let mut words = tokens.iter().filter(|token| token.text.chars().any(char::is_alphanumeric));
    match (words.next(), words.next()) {
        (Some(token), None) if token.text == word => token.targets.iter().take(64).cloned().collect(),
        _ => Vec::new(),
    }
}

fn analyze(package: &crate::Installed, cancellation: &Cancellation, words: &[&str]) -> Result<Vec<Vec<AnalyzedToken>>, Failure> {
    let output = cancellation.invoke(package, ANALYZE, json!({ "texts": words }))?;
    let tokens: Vec<Vec<AnalyzedToken>> = serde_json::from_value(output).map_err(|error| Failure::Operation(error.to_string()))?;
    if tokens.len() != words.len() {
        return Err(Failure::Operation("Analysis result does not match its input".into()));
    }
    Ok(tokens)
}

/// The annotation capability and each word's candidate targets. A batch the analyzer refuses is
/// retried word by word, so one unsupported word leaves only itself unresolved.
fn resolve(runtime: &Mutex<Runtime>, guest: &GuestGate, package_id: &str, words: &[&str]) -> Result<(String, Vec<Vec<String>>), Failure> {
    let package = runtime
        .lock()
        .map_err(|_| poisoned())?
        .installed
        .get(package_id)
        .cloned()
        .ok_or_else(|| Failure::Protocol("exchange_package", "Install this language before importing".into()))?;
    let _admission = guest.lock()?;
    let cancellation = Cancellation::durable();
    let capability = crate::language::description(&package, &cancellation)?.annotation_capability;
    if !package.manifest.capabilities.iter().any(|name| name == ANALYZE) {
        return Ok((capability, vec![Vec::new(); words.len()]));
    }
    let mut resolved = Vec::with_capacity(words.len());
    for batch in words.chunks(BATCH) {
        match analyze(&package, &cancellation, batch) {
            Ok(tokens) => resolved.extend(batch.iter().zip(&tokens).map(|(word, tokens)| targets(word, tokens))),
            Err(Failure::Busy) => return Err(Failure::Busy),
            Err(_) => {
                for word in batch {
                    match analyze(&package, &cancellation, &[word]) {
                        Ok(tokens) => resolved.push(targets(word, &tokens[0])),
                        Err(Failure::Busy) => return Err(Failure::Busy),
                        Err(_) => resolved.push(Vec::new()),
                    }
                }
            }
        }
    }
    Ok((capability, resolved))
}

pub(crate) fn import(
    runtime: &Mutex<Runtime>,
    guest: &GuestGate,
    package_id: &str,
    entries: &[&StagedKnowledge],
    tally: &mut ExchangeTally,
    issues: &mut Issues,
) -> Result<(), Failure> {
    let pending: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.resolved.is_none())
        .filter_map(|entry| entry.word.as_deref())
        .collect();
    let (capability, mut found) = if pending.is_empty() {
        (String::new(), Vec::new())
    } else {
        resolve(runtime, guest, package_id, &pending)?
    };
    found.reverse();
    for entry in entries {
        let source_language = entry.language.as_deref().unwrap_or_default();
        let (language, capability, targets) = match (&entry.resolved, &entry.word) {
            (Some((language, capability, targets)), _) => (language.as_str(), capability.clone(), targets.clone()),
            (None, Some(_)) => (source_language, capability.clone(), found.pop().unwrap_or_default()),
            (None, None) => (source_language, String::new(), Vec::new()),
        };
        let subject: String = entry.word.as_deref().unwrap_or_default().chars().take(60).collect();
        let record = KnowledgeImport {
            origin: entry.origin.clone(),
            format: entry.format,
            language: language.to_owned(),
            package_id: package_id.to_owned(),
            word: entry.word.clone(),
            kind: entry.kind,
            status: entry.status,
            at_ms: entry.at_ms,
            seen: entry.seen,
            capability,
            targets,
            payload: entry.payload.clone(),
        };
        let outcome = runtime.lock().map_err(|_| poisoned())?.store.import_knowledge(&record, now_ms());
        match outcome {
            Ok(KnowledgeImportOutcome::Created) => {
                tally.knowledge_added += 1;
                let stated = entry.kind == KnowledgeImportKind::Assertion
                    && matches!(entry.status, Some(ImportedKnowledgeStatus::Known | ImportedKnowledgeStatus::Unknown));
                match record.targets.len() {
                    0 if entry.word.is_some() && entry.kind != KnowledgeImportKind::Exclusion => {
                        issues.add(ExchangeIssueReason::Unmapped, "words this language doesn’t recognise");
                    }
                    2.. if stated => issues.add(ExchangeIssueReason::Unmapped, "words marked without saying which meaning"),
                    _ => {}
                }
            }
            Ok(KnowledgeImportOutcome::Present) => tally.knowledge_present += 1,
            Ok(KnowledgeImportOutcome::Conflict) => {
                tally.knowledge_added += 1;
                issues.add(ExchangeIssueReason::Conflict, &subject);
            }
            Err(mlearn_storage::StorageError::Invalid(_)) => issues.add(ExchangeIssueReason::Invalid, &subject),
            Err(error) => return Err(Failure::Operation(error.to_string())),
        }
    }
    Ok(())
}
