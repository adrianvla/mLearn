//! Word knowledge carried by an imported source. An explicit learner statement becomes a v3
//! claim only when it names one target and no claim in this profile says otherwise; everything
//! else is kept as the source's basis beside the target, never as a claim or Review evidence.
use crate::{ProfileStore, StorageError, exchange::{format_name, parse_format}};
use mlearn_core::{ExchangeFormat, ImportedKnowledge, ImportedKnowledgeKind, ImportedKnowledgeStatus, KnowledgeKey};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const PAYLOAD_BYTES: usize = 65_536;
const TARGETS: usize = 64;

pub(crate) fn migrate(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS knowledge_imports(
            origin TEXT PRIMARY KEY,format TEXT NOT NULL,language TEXT NOT NULL,package_id TEXT NOT NULL,
            word TEXT,kind TEXT NOT NULL CHECK(kind IN('assertion','inference','exclusion')),
            status TEXT CHECK(status IN('known','learning','unknown')),at_ms INTEGER,seen INTEGER,
            capability TEXT NOT NULL,claim_revision INTEGER,
            outcome TEXT NOT NULL CHECK(outcome IN('created','present','conflict')),
            payload TEXT NOT NULL CHECK(length(CAST(payload AS BLOB))<=65536),imported_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS knowledge_import_targets(
            origin TEXT NOT NULL REFERENCES knowledge_imports(origin),package_id TEXT NOT NULL,
            target_id TEXT NOT NULL,capability TEXT NOT NULL,exact INTEGER NOT NULL,
            PRIMARY KEY(package_id,target_id,capability,origin));
         CREATE INDEX IF NOT EXISTS knowledge_import_targets_origin ON knowledge_import_targets(origin);
         PRAGMA user_version=26;",
    )?;
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeImportKind {
    Assertion,
    Inference,
    /// The learner excluded the word from study in the source.
    Exclusion,
}

/// One word's knowledge as a source recorded it, with the targets the language package found for
/// the word (none when the package does not recognise it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeImport {
    pub origin: String,
    pub format: ExchangeFormat,
    pub language: String,
    pub package_id: String,
    pub word: Option<String>,
    pub kind: KnowledgeImportKind,
    pub status: Option<ImportedKnowledgeStatus>,
    pub at_ms: Option<i64>,
    pub seen: Option<u32>,
    pub capability: String,
    pub targets: Vec<String>,
    /// The source's own record, kept whole for inspection and re-export.
    pub payload: serde_json::Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KnowledgeImportOutcome {
    Created,
    /// Recorded by an earlier import, or this profile already states the same claim.
    Present,
    /// This profile already claims the opposite; its claim is kept.
    Conflict,
}

fn kind_name(kind: KnowledgeImportKind) -> &'static str {
    match kind {
        KnowledgeImportKind::Assertion => "assertion",
        KnowledgeImportKind::Inference => "inference",
        KnowledgeImportKind::Exclusion => "exclusion",
    }
}

fn status_name(status: ImportedKnowledgeStatus) -> &'static str {
    match status {
        ImportedKnowledgeStatus::Known => "known",
        ImportedKnowledgeStatus::Learning => "learning",
        ImportedKnowledgeStatus::Unknown => "unknown",
    }
}

fn parse_status(value: &str) -> Result<ImportedKnowledgeStatus, StorageError> {
    match value {
        "known" => Ok(ImportedKnowledgeStatus::Known),
        "learning" => Ok(ImportedKnowledgeStatus::Learning),
        "unknown" => Ok(ImportedKnowledgeStatus::Unknown),
        _ => Err(StorageError::Invalid("Unknown imported knowledge status".into())),
    }
}

fn parse_kind(value: &str) -> Result<KnowledgeImportKind, StorageError> {
    match value {
        "assertion" => Ok(KnowledgeImportKind::Assertion),
        "inference" => Ok(KnowledgeImportKind::Inference),
        "exclusion" => Ok(KnowledgeImportKind::Exclusion),
        _ => Err(StorageError::Invalid("Unknown imported knowledge kind".into())),
    }
}

fn validate(record: &KnowledgeImport) -> Result<String, StorageError> {
    let long = |value: &str| value.is_empty() || value.len() > 512 || value.contains('\0');
    if long(&record.origin)
        || long(&record.package_id)
        || (!record.capability.is_empty() && long(&record.capability))
        || (record.capability.is_empty() && !record.targets.is_empty())
        || record.language.len() > 32
        || record.word.as_deref().is_some_and(long)
        || record.targets.len() > TARGETS
        || record.targets.iter().any(|target| long(target))
    {
        return Err(StorageError::Invalid("Invalid imported knowledge".into()));
    }
    let payload = serde_json::to_string(&record.payload)?;
    if payload.len() > PAYLOAD_BYTES {
        return Err(StorageError::Invalid("Imported knowledge exceeds 64 KiB".into()));
    }
    Ok(payload)
}

/// The source's basis for one target: an exact statement first, then the newest.
pub(crate) fn imported(db: &Connection, key: &KnowledgeKey) -> Result<Option<ImportedKnowledge>, StorageError> {
    let row: Option<(String, String, Option<String>, Option<i64>, Option<u32>, bool)> = db
        .prepare_cached(
            "SELECT k.format,k.kind,k.status,k.at_ms,k.seen,t.exact FROM knowledge_import_targets t
             JOIN knowledge_imports k ON k.origin=t.origin
             WHERE t.package_id=?1 AND t.target_id=?2 AND t.capability=?3 AND k.kind IN('assertion','inference')
             ORDER BY t.exact DESC,k.kind='assertion' DESC,k.at_ms DESC,k.origin LIMIT 1",
        )?
        .query_row(params![key.package_id, key.target_id, key.capability], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .optional()?;
    let Some((format, kind, status, at_ms, seen, exact)) = row else { return Ok(None) };
    let kind = match parse_kind(&kind)? {
        KnowledgeImportKind::Assertion => ImportedKnowledgeKind::Assertion,
        KnowledgeImportKind::Inference => ImportedKnowledgeKind::Inference,
        KnowledgeImportKind::Exclusion => return Ok(None),
    };
    Ok(Some(ImportedKnowledge {
        format: parse_format(&format)?,
        kind,
        status: status.as_deref().map(parse_status).transpose()?,
        exact,
        at_ms,
        seen,
    }))
}

/// Whether the current claim comes from an import that was stated before this one.
fn states_later(db: &Connection, record: &KnowledgeImport, target: &str) -> Result<bool, StorageError> {
    Ok(db
        .query_row(
            "SELECT (coalesce(?4,0),?5)>(coalesce(k.at_ms,0),k.origin) FROM claims c
             JOIN knowledge_imports k ON k.claim_revision=c.revision
             JOIN knowledge_import_targets t ON t.origin=k.origin AND t.package_id=c.package_id
                AND t.target_id=c.target_id AND t.capability=c.capability
             WHERE c.package_id=?1 AND c.target_id=?2 AND c.capability=?3",
            params![record.package_id, target, record.capability, record.at_ms, record.origin],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

impl ProfileStore {
    pub(crate) fn knowledge_import(&self, origin: &str) -> Result<KnowledgeImport, StorageError> {
        self.read_imports("origin=?1", origin, 1)?
            .pop()
            .ok_or_else(|| StorageError::Invalid("Imported knowledge is missing".into()))
    }

    /// Records one word's imported knowledge in one transaction. Rerunning the same origin
    /// changes nothing; an existing claim in this profile is never overwritten.
    pub fn import_knowledge(&mut self, record: &KnowledgeImport, now_ms: i64) -> Result<KnowledgeImportOutcome, StorageError> {
        self.record_knowledge(record, now_ms, false)
    }

    /// An import made on another device. Where two imports disagree, both devices keep the one
    /// stated later; what the learner said in this application still stands above either.
    pub(crate) fn receive_knowledge(&mut self, record: &KnowledgeImport, imported_at: i64) -> Result<KnowledgeImportOutcome, StorageError> {
        self.record_knowledge(record, imported_at, true)
    }

    fn record_knowledge(&mut self, record: &KnowledgeImport, now_ms: i64, received: bool) -> Result<KnowledgeImportOutcome, StorageError> {
        let payload = validate(record)?;
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM knowledge_imports WHERE origin=?1)",
            [&record.origin],
            |r| r.get(0),
        )?;
        if known {
            return Ok(KnowledgeImportOutcome::Present);
        }
        tx.execute("UPDATE knowledge_revision SET revision=revision+1 WHERE id=1", [])?;
        let revision: u32 = tx.query_row("SELECT revision FROM knowledge_revision WHERE id=1", [], |r| r.get(0))?;
        let stated = match (record.kind, record.status) {
            (KnowledgeImportKind::Assertion, Some(ImportedKnowledgeStatus::Known)) => Some(true),
            (KnowledgeImportKind::Assertion, Some(ImportedKnowledgeStatus::Unknown)) => Some(false),
            _ => None,
        };
        let mut outcome = KnowledgeImportOutcome::Created;
        let mut claim_revision = None;
        if let (Some(claim), [target]) = (stated, record.targets.as_slice()) {
            // A withdrawn assertion is still an explicit local decision.
            let current: Option<Option<bool>> = tx
                .query_row(
                    "SELECT claim FROM claims WHERE package_id=?1 AND target_id=?2 AND capability=?3",
                    params![record.package_id, target, record.capability],
                    |r| r.get(0),
                )
                .optional()?;
            match current {
                None => {
                    tx.execute(
                        "INSERT INTO claims(package_id,target_id,capability,claim,revision) VALUES(?1,?2,?3,?4,?5)",
                        params![record.package_id, target, record.capability, claim, revision],
                    )?;
                    claim_revision = Some(revision);
                }
                Some(_) if received && states_later(&tx, record, target)? => {
                    tx.execute(
                        "UPDATE claims SET claim=?4,revision=?5 WHERE package_id=?1 AND target_id=?2 AND capability=?3",
                        params![record.package_id, target, record.capability, claim, revision],
                    )?;
                    claim_revision = Some(revision);
                }
                Some(Some(current)) if current == claim => {}
                Some(_) => outcome = KnowledgeImportOutcome::Conflict,
            }
        }
        tx.execute(
            "INSERT INTO knowledge_imports(origin,format,language,package_id,word,kind,status,at_ms,seen,capability,
                claim_revision,outcome,payload,imported_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                record.origin,
                format_name(record.format),
                record.language,
                record.package_id,
                record.word,
                kind_name(record.kind),
                record.status.map(status_name),
                record.at_ms,
                record.seen,
                record.capability,
                claim_revision,
                match outcome {
                    KnowledgeImportOutcome::Created => "created",
                    KnowledgeImportOutcome::Present => "present",
                    KnowledgeImportOutcome::Conflict => "conflict",
                },
                payload,
                now_ms,
            ],
        )?;
        let exact = record.targets.len() == 1;
        for target in &record.targets {
            tx.execute(
                "INSERT OR IGNORE INTO knowledge_import_targets(origin,package_id,target_id,capability,exact) VALUES(?1,?2,?3,?4,?5)",
                params![record.origin, record.package_id, target, record.capability, exact],
            )?;
        }
        tx.commit()?;
        Ok(outcome)
    }

    /// Imported knowledge in origin order, one bounded page after `after`, for re-export.
    pub fn knowledge_imports(&self, after: Option<&str>, limit: u32) -> Result<Vec<KnowledgeImport>, StorageError> {
        self.read_imports("origin>?1", after.unwrap_or(""), limit)
    }

    fn read_imports(&self, filter: &str, origin: &str, limit: u32) -> Result<Vec<KnowledgeImport>, StorageError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT origin,format,language,package_id,word,kind,status,at_ms,seen,capability,payload
             FROM knowledge_imports WHERE {filter} ORDER BY origin LIMIT ?2",
        ))?;
        let mut targets = self
            .connection
            .prepare("SELECT target_id FROM knowledge_import_targets WHERE origin=?1 ORDER BY target_id")?;
        let rows = statement
            .query_map(params![origin, limit.min(1000)], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                    r.get::<_, Option<u32>>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(origin, format, language, package_id, word, kind, status, at_ms, seen, capability, payload)| {
                let targets = targets
                    .query_map([&origin], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(KnowledgeImport {
                    format: parse_format(&format)?,
                    kind: parse_kind(&kind)?,
                    status: status.as_deref().map(parse_status).transpose()?,
                    payload: serde_json::from_str(&payload)?,
                    origin,
                    language,
                    package_id,
                    word,
                    at_ms,
                    seen,
                    capability,
                    targets,
                })
            })
            .collect()
    }
}
