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

/// The claim on one target follows the latest statement of all imports about it. What the learner
/// said or withdrew in this application stands above them.
fn settle_claim(db: &Connection, record: &KnowledgeImport, target: &str, imported: bool, revision: u32) -> Result<(), StorageError> {
    let current: Option<(Option<bool>, u32)> = read_claim(db, record, target)?;
    if current.is_some() && !imported {
        return Ok(());
    }
    let key = params![record.package_id, target, record.capability];
    let latest: Option<(String, bool)> = db
        .query_row(
            "SELECT k.origin,k.status='known' FROM knowledge_import_targets t JOIN knowledge_imports k ON k.origin=t.origin
             WHERE t.package_id=?1 AND t.target_id=?2 AND t.capability=?3 AND t.exact=1
               AND k.kind='assertion' AND k.status IN('known','unknown')
             ORDER BY coalesce(k.at_ms,0) DESC,k.origin DESC LIMIT 1",
            key,
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((origin, claim)) = latest else {
        db.execute("DELETE FROM claims WHERE package_id=?1 AND target_id=?2 AND capability=?3", key)?;
        return Ok(());
    };
    let revision = match current {
        Some((Some(held), held_at)) if held == claim => {
            db.execute("UPDATE knowledge_imports SET claim_revision=NULL WHERE claim_revision=?1", [held_at])?;
            held_at
        }
        _ => {
            db.execute(
                "INSERT INTO claims(package_id,target_id,capability,claim,revision) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(package_id,target_id,capability) DO UPDATE SET claim=excluded.claim,revision=excluded.revision",
                params![record.package_id, target, record.capability, claim, revision],
            )?;
            revision
        }
    };
    db.execute("UPDATE knowledge_imports SET claim_revision=?2 WHERE origin=?1", params![origin, revision])?;
    Ok(())
}

fn read_claim(db: &Connection, record: &KnowledgeImport, target: &str) -> Result<Option<(Option<bool>, u32)>, StorageError> {
    Ok(db
        .query_row(
            "SELECT claim,revision FROM claims WHERE package_id=?1 AND target_id=?2 AND capability=?3",
            params![record.package_id, target, record.capability],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

impl ProfileStore {
    pub(crate) fn knowledge_import(&self, origin: &str) -> Result<KnowledgeImport, StorageError> {
        self.read_imports("origin=?1", origin, 1)?
            .pop()
            .ok_or_else(|| StorageError::Invalid("Imported knowledge is missing".into()))
    }

    /// Records one word's imported knowledge in one transaction. Rerunning the same origin
    /// changes nothing; a later statement of it replaces the earlier one. Where two imports disagree, the one stated later counts, here and on the
    /// other device; what the learner said in this application stands above either.
    pub fn import_knowledge(&mut self, record: &KnowledgeImport, now_ms: i64) -> Result<KnowledgeImportOutcome, StorageError> {
        let payload = validate(record)?;
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let earlier: Option<(i64, String)> = tx
            .query_row(
                "SELECT coalesce(at_ms,0),payload FROM knowledge_imports WHERE origin=?1",
                [&record.origin],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if earlier.is_some_and(|earlier| (record.at_ms.unwrap_or(0), payload.clone()) <= earlier) {
            return Ok(KnowledgeImportOutcome::Present);
        }
        tx.execute("UPDATE knowledge_revision SET revision=revision+1 WHERE id=1", [])?;
        let revision: u32 = tx.query_row("SELECT revision FROM knowledge_revision WHERE id=1", [], |r| r.get(0))?;
        let stated = match (record.kind, record.status) {
            (KnowledgeImportKind::Assertion, Some(ImportedKnowledgeStatus::Known)) => Some(true),
            (KnowledgeImportKind::Assertion, Some(ImportedKnowledgeStatus::Unknown)) => Some(false),
            _ => None,
        };
        let one = match record.targets.as_slice() {
            [target] => Some(target),
            _ => None,
        };
        let imported: bool = match one.map(|target| read_claim(&tx, record, target)).transpose()?.flatten() {
            Some((_, held_at)) => tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM knowledge_imports WHERE claim_revision=?1)",
                [held_at],
                |r| r.get(0),
            )?,
            None => false,
        };
        // A new place at the end, so that a replaced statement is sent to every device again.
        let place: i64 = tx.query_row("SELECT coalesce(max(rowid),0)+1 FROM knowledge_imports", [], |r| r.get(0))?;
        tx.execute("DELETE FROM knowledge_import_targets WHERE origin=?1", [&record.origin])?;
        tx.execute("DELETE FROM knowledge_imports WHERE origin=?1", [&record.origin])?;
        tx.execute(
            "INSERT INTO knowledge_imports(rowid,origin,format,language,package_id,word,kind,status,at_ms,seen,capability,
                outcome,payload,imported_at) VALUES(?13,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'created',?11,?12)",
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
                payload,
                now_ms,
                place,
            ],
        )?;
        let exact = record.targets.len() == 1;
        for target in &record.targets {
            tx.execute(
                "INSERT OR IGNORE INTO knowledge_import_targets(origin,package_id,target_id,capability,exact) VALUES(?1,?2,?3,?4,?5)",
                params![record.origin, record.package_id, target, record.capability, exact],
            )?;
        }
        let mut outcome = KnowledgeImportOutcome::Created;
        if let Some(target) = one {
            settle_claim(&tx, record, target, imported, revision)?;
            let claim = read_claim(&tx, record, target)?.and_then(|(claim, _)| claim);
            if stated.is_some() && claim != stated {
                outcome = KnowledgeImportOutcome::Conflict;
                tx.execute("UPDATE knowledge_imports SET outcome='conflict' WHERE origin=?1", [&record.origin])?;
            }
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
