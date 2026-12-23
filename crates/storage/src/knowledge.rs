use crate::{
    ProfileStore, StorageError,
    devices::{EntryKind, Origin, append, newest, record_conflict},
};
use mlearn_core::{ClaimChange, DeviceConflictReason, KnowledgeKey, KnowledgeProjection};
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

pub(crate) fn claim_sql(package: &str, target: &str, capability: &str) -> String {
    format!(
        "(SELECT c.claim FROM claims c WHERE c.package_id={package} AND c.target_id={target} AND c.capability={capability})"
    )
}

pub(crate) fn assessed_sql(package: &str, target: &str, capability: &str) -> String {
    assessment_sql("assessed", package, target, capability)
}

fn assessment_sql(field: &str, package: &str, target: &str, capability: &str) -> String {
    format!(
        "(SELECT {field} FROM (
          SELECT o.assessed,a.id,a.sequence,coalesce((SELECT w.clock FROM review_answers w WHERE w.answer=a.id),0) AS clock
          FROM review_observations o JOIN review_attempts a ON a.id=o.attempt_id
          WHERE o.package_id={package} AND o.target_id={target} AND o.capability={capability}
            AND a.active=1 AND o.assessed IS NOT NULL
          UNION ALL SELECT h.assessed,h.attempt,h.sequence,
            coalesce((SELECT w.clock FROM review_answers w WHERE w.answer=h.attempt),0) FROM history_latest h
          WHERE h.package_id={package} AND h.target_id={target} AND h.capability={capability}
          UNION ALL SELECT e.assessed,e.answer,0,w.clock FROM review_elsewhere e
          JOIN review_answers w ON w.answer=e.answer AND w.active=1
          WHERE e.package_id={package} AND e.target_id={target} AND e.capability={capability}
        ) ORDER BY clock DESC,sequence DESC,id LIMIT 1)"
    )
}

/// Shared by point projections and collection membership. Expressions are
/// native SQL identifiers/placeholders, never interpolated request text.
pub(crate) fn state_sql(package: &str, target: &str, capability: &str) -> String {
    let claim = claim_sql(package, target, capability);
    let assessed = assessed_sql(package, target, capability);
    format!(
        "CASE {claim} WHEN 1 THEN 'claimed_known' WHEN 0 THEN 'claimed_unknown' ELSE CASE {assessed} WHEN 1 THEN 'assessed_known' WHEN 0 THEN 'assessed_unknown' ELSE 'untracked' END END"
    )
}

impl ProfileStore {
    /// Bounded current evidence under the same snapshot as the shared status.
    /// No cue, answer, whole session or parallel learner model is transported.
    pub fn knowledge_evidence(
        &self,
        query: &mlearn_core::KnowledgeEvidenceQuery,
    ) -> Result<mlearn_core::KnowledgeEvidencePage, StorageError> {
        use mlearn_core::*;
        if [
            &query.key.package_id,
            &query.key.target_id,
            &query.key.capability,
        ]
        .iter()
        .any(|value| value.is_empty() || value.len() > 512 || value.contains('\0'))
        {
            return Err(StorageError::Invalid(
                "Invalid Knowledge evidence key".into(),
            ));
        }
        let tx = self.connection.unchecked_transaction()?;
        let projection = crate::review_read::projection(&tx, &query.key)?;
        let identity = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(&query.key, projection.revision))?)
        );
        if query.after.as_ref().is_some_and(|cursor| {
            cursor.before == 0
                || cursor.revision != projection.revision
                || cursor.identity != identity
        }) {
            return Err(StorageError::Invalid(
                "Knowledge changed; refresh its evidence".into(),
            ));
        }
        let key = &query.key;
        let claim_revision = tx
            .query_row(
                "SELECT revision FROM claims WHERE package_id=?1 AND target_id=?2 AND capability=?3",
                params![key.package_id, key.target_id, key.capability],
                |row| row.get(0),
            )
            .optional()?;
        let assessed_attempt: Option<String> = tx.query_row(
            &format!("SELECT {}", assessment_sql("id", "?1", "?2", "?3")),
            params![key.package_id, key.target_id, key.capability],
            |row| row.get(0),
        )?;
        let (observations, more) = {
            let mut statement = tx.prepare(
                "SELECT a.sequence,a.id,a.session_id,a.encounter_id,a.active,a.created_at,
                        o.grade,o.assessed,a.conditions,w.admission,
                        json_extract(s.projection,'$.mode.kind')
                 FROM review_observations o
                 JOIN review_attempts a ON a.id=o.attempt_id
                 JOIN review_encounters e ON e.id=a.encounter_id
                 JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
                 JOIN review_sessions s ON s.id=a.session_id
                 WHERE o.package_id=?1 AND o.target_id=?2 AND o.capability=?3
                   AND (?4 IS NULL OR a.sequence<?4)
                 ORDER BY a.sequence DESC LIMIT 17",
            )?;
            let mut rows = statement.query(params![
                key.package_id,
                key.target_id,
                key.capability,
                query.after.as_ref().map(|cursor| cursor.before),
            ])?;
            let mut observations = Vec::new();
            let mut bytes = 0;
            let mut more = false;
            while let Some(row) = rows.next()? {
                let admission: ReviewAdmission = serde_json::from_str(&row.get::<_, String>(9)?)?;
                let purpose = match row.get::<_, String>(10)?.as_str() {
                    "continuous" | "finite" => ReviewPurpose::Review,
                    "practice"
                    | "target_practice"
                    | "collection_practice"
                    | "authored_practice" => ReviewPurpose::Practice,
                    "calibration" => ReviewPurpose::Calibration,
                    "assessment" => ReviewPurpose::Assessment,
                    _ => {
                        return Err(StorageError::Invalid(
                            "Unknown learning-session purpose".into(),
                        ));
                    }
                };
                let observation = KnowledgeObservation {
                    sequence: row.get(0)?,
                    attempt_id: ReviewAttemptId(row.get(1)?),
                    session_id: ReviewSessionId(row.get(2)?),
                    encounter_id: ReviewEncounterId(row.get(3)?),
                    active: row.get(4)?,
                    created_at: row.get(5)?,
                    subject: admission.subject,
                    package_version: admission.package_version,
                    package_revision: admission.package_revision,
                    probe_id: admission.probe.id,
                    probe_contract_version: admission.probe.contract_version,
                    direction: admission.probe.direction,
                    conditions: serde_json::from_str(&row.get::<_, String>(8)?)?,
                    grade: serde_json::from_str(&row.get::<_, String>(6)?)?,
                    assessed: row.get(7)?,
                    practice: purpose != ReviewPurpose::Review,
                    purpose: Some(purpose),
                    source: admission.source,
                    capture: crate::review_capture::read(
                        &tx,
                        &ReviewEncounterId(row.get(3)?),
                        true,
                    )?,
                };
                let size = serde_json::to_vec(&observation)?.len();
                if size > 128 * 1024 {
                    return Err(StorageError::Invalid(
                        "Knowledge observation exceeds the read bound".into(),
                    ));
                }
                if observations.len() == 16 || bytes + size > 128 * 1024 {
                    more = true;
                    break;
                }
                bytes += size;
                observations.push(observation);
            }
            (observations, more)
        };
        let next = observations
            .last()
            .filter(|_| more)
            .map(|last| KnowledgeEvidenceCursor {
                identity,
                before: last.sequence,
                revision: projection.revision,
            });
        tx.commit()?;
        Ok(KnowledgeEvidencePage {
            projection,
            claim_revision,
            assessed_attempt: assessed_attempt.map(ReviewAttemptId),
            observations,
            next,
        })
    }

    pub fn knowledge(
        &self,
        keys: &[KnowledgeKey],
    ) -> Result<Vec<KnowledgeProjection>, StorageError> {
        if keys.len() > 256 {
            return Err(StorageError::Invalid(
                "Knowledge batch exceeds 256 targets".into(),
            ));
        }
        keys.iter()
            .map(|key| crate::review_read::projection(&self.connection, key))
            .collect()
    }
    pub fn change_claim(
        &mut self,
        change: &ClaimChange,
    ) -> Result<KnowledgeProjection, StorageError> {
        self.admit_claim(change, None)
    }

    pub fn admit_claim(
        &mut self,
        change: &ClaimChange,
        origin: Origin<'_>,
    ) -> Result<KnowledgeProjection, StorageError> {
        if change.command_id.is_empty()
            || change.command_id.len() > 128
            || [
                &change.key.package_id,
                &change.key.target_id,
                &change.key.capability,
            ]
            .iter()
            .any(|v| v.is_empty() || v.len() > 512)
        {
            return Err(StorageError::Invalid("Invalid claim identity".into()));
        }
        let digest = Sha256::digest(serde_json::to_vec(change)?).to_vec();
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<(Vec<u8>, String)> = tx
            .query_row(
                "SELECT digest,projection FROM claim_receipts WHERE command_id=?1",
                [&change.command_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((old, result)) = previous {
            if old != digest {
                return Err(StorageError::Invalid(
                    "Command identity reused for different claim".into(),
                ));
            }
            return Ok(serde_json::from_str(&result)?);
        }
        let target = serde_json::to_string(&change.key)?;
        let wins = newest(&tx, &target, origin, &change.command_id)?;
        if !wins {
            record_conflict(&tx, EntryKind::Claim, &change.command_id, DeviceConflictReason::Superseded)?;
        } else {
        tx.execute(
            "UPDATE knowledge_revision SET revision=revision+1 WHERE id=1",
            [],
        )?;
        let revision: u32 = tx.query_row(
            "SELECT revision FROM knowledge_revision WHERE id=1",
            [],
            |r| r.get(0),
        )?;
        tx.execute("INSERT INTO claims(package_id,target_id,capability,claim,revision) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(package_id,target_id,capability) DO UPDATE SET claim=excluded.claim,revision=excluded.revision",params![change.key.package_id,change.key.target_id,change.key.capability,change.claim,revision])?;
        }
        let projection = crate::review_read::projection(&tx, &change.key)?;
        tx.execute(
            "INSERT INTO claim_receipts(command_id,digest,projection) VALUES(?1,?2,?3)",
            params![
                change.command_id,
                digest,
                serde_json::to_string(&projection)?
            ],
        )?;
        append(&tx, EntryKind::Claim, &change.command_id, &serde_json::to_value(change)?, Some(target.as_str()), origin)?;
        // Receipts live with durable commands: retry identity must survive restart.
        tx.commit()?;
        Ok(projection)
    }
}
