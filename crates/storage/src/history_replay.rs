use crate::{StorageError, prediction::Series};
use mlearn_core::*;
use rusqlite::Connection;

// The archived projection and remaining live series can interleave (paused
// peers, corrections, answers another device sends late). Time orders them, then sequence.
impl Series<'_> {
    pub(crate) fn archived(&self, db: &Connection) -> Result<bool, StorageError> {
        Ok(db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM history_replay WHERE
            package_id=?1 AND target_id=?2 AND capability=?3 AND revision=?4
            AND direction=?5 AND contract=?6)",
            )?
            .query_row(self.params(), |r| r.get(0))?)
    }

    pub(crate) fn exact(
        &self,
        db: &Connection,
    ) -> Result<Option<(RetrievalCheckpoint, PredictionHistory)>, StorageError> {
        let mut stmt = db.prepare_cached(
            "SELECT sequence,at,fluent,validated,row_id FROM history_replay
             WHERE package_id=?1 AND target_id=?2 AND capability=?3 AND revision=?4
              AND direction=?5 AND contract=?6
             UNION ALL
             SELECT a.sequence,a.created_at,o.assessed,coalesce(json_type(a.response,'$.captureId')='text',0),o.row_id
             FROM review_observations o JOIN review_attempts a ON a.id=o.attempt_id
             JOIN review_encounters e ON e.id=a.encounter_id
             JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
             WHERE o.package_id=?1 AND o.target_id=?2 AND o.capability=?3
               AND o.assessed IS NOT NULL AND a.active=1
               AND json_extract(w.admission,'$.packageRevision')=?4
               AND json_extract(w.admission,'$.probe.direction')=?5
               AND json_extract(w.admission,'$.probe.contractVersion')=?6
               AND NOT EXISTS(SELECT 1 FROM history_replay h WHERE h.package_id=?1 AND h.target_id=?2
                  AND h.capability=?3 AND h.revision=?4 AND h.direction=?5 AND h.contract=?6
                  AND h.sequence=a.sequence AND h.row_id=o.row_id)
             ORDER BY 2,1,5")?;
        let mut rows = stmt.query(self.params())?;
        let mut state = None;
        while let Some(row) = rows.next()? {
            let observation = RetrievalObservation {
                at: row.get(1)?,
                fluent: row.get(2)?,
                validated: row.get(3)?,
            };
            // Match the persisted numeric boundary between ordinary M13 writes.
            state = retrieval_checkpoint(&[observation], state, false).map(|v| v.0);
            if let Some(next) = state {
                state = Some(serde_json::from_slice(&serde_json::to_vec(&next)?)?);
            }
        }
        Ok(state.map(|s| (s, PredictionHistory::RetainedReplay)))
    }
}

pub(crate) fn verify(db: &Connection, previous_block: i64) -> Result<(), StorageError> {
    // While both forms exist, a missing archived row must not be masked by
    // the live half of the replay union. Identity is unique on each side.
    let complete: bool = db.query_row(
        "WITH source AS (
          SELECT o.package_id,o.target_id,o.capability,l.revision,l.direction,l.contract,
                 l.sequence,o.row_id,l.created_at,o.assessed,
                 coalesce(json_type(a.response,'$.captureId')='text',0)
          FROM history_live l JOIN review_attempts a ON a.sequence=l.sequence
          JOIN review_observations o ON o.attempt_id=a.id
          WHERE l.session_id IN history_batch AND l.active=1 AND o.assessed IS NOT NULL
         ), stored AS (
          SELECT package_id,target_id,capability,revision,direction,contract,
                 sequence,row_id,at,fluent,validated FROM history_replay WHERE block>?1
         ) SELECT (SELECT count(*) FROM source)=(SELECT count(*) FROM stored)
           AND NOT EXISTS(SELECT * FROM source EXCEPT SELECT * FROM stored)",
        [previous_block],
        |row| row.get(0),
    )?;
    if !complete {
        return Err(StorageError::Invalid(
            "Incomplete archive replay index".into(),
        ));
    }
    let mut stmt = db.prepare(
        "SELECT DISTINCT package_id,target_id,capability,revision,direction,contract
         FROM history_replay WHERE block>?1",
    )?;
    let mut rows = stmt.query([previous_block])?;
    while let Some(row) = rows.next()? {
        let key = KnowledgeKey {
            package_id: row.get(0)?,
            target_id: row.get(1)?,
            capability: row.get(2)?,
        };
        let direction: String = row.get(4)?;
        let series = Series {
            key: &key,
            revision: &row.get::<_, String>(3)?,
            direction: &direction,
            contract: row.get(5)?,
        };
        let Some((expected, _)) = series.checkpoint(db)? else {
            return Err(StorageError::Invalid(
                "Missing Review checkpoint; retain detail".into(),
            ));
        };
        let Some((exact, _)) = series.exact(db)? else {
            return Err(StorageError::Invalid("Missing Review replay".into()));
        };
        if serde_json::to_vec(&expected)? != serde_json::to_vec(&exact)? {
            return Err(StorageError::Invalid(
                "Review checkpoint differs from replay; retain detail".into(),
            ));
        }
    }
    Ok(())
}
