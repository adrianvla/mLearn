//! Read-only projections over canonical review evidence, not another evidence store.
use crate::{ProfileStore, StorageError, material_validation::bounded, plan};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter, types::Value};

const HISTORY_LIMIT: usize = 32;

pub(crate) fn invalidate(db: &Connection, attempt: &ReviewAttemptId) -> Result<(), StorageError> {
    db.execute(
        "DELETE FROM retrieval_checkpoints WHERE (package_id,target_id,capability) IN (
           SELECT package_id,target_id,capability FROM review_observations
           WHERE attempt_id=?1 AND assessed IS NOT NULL)",
        [&attempt.0],
    )?;
    Ok(())
}

pub(crate) struct Series<'a> {
    pub(crate) key: &'a KnowledgeKey,
    pub(crate) revision: &'a str,
    pub(crate) direction: &'a str,
    pub(crate) contract: u32,
}

impl<'a> Series<'a> {
    fn new(admission: &'a ReviewAdmission, key: &'a KnowledgeKey) -> Self {
        Self {
            key, revision: &admission.package_revision, contract: admission.probe.contract_version,
            direction: match admission.probe.direction {
                ReviewDirection::Written => "written",
                ReviewDirection::Focused => "focused",
                ReviewDirection::Audio => "audio",
            },
        }
    }

    pub(crate) fn params(&self) -> impl rusqlite::Params + '_ {
        (&self.key.package_id, &self.key.target_id, &self.key.capability, self.revision, self.direction, self.contract)
    }

    pub(crate) fn checkpoint(&self, db: &Connection) -> Result<Option<(RetrievalCheckpoint, PredictionHistory)>, StorageError> {
        db.prepare_cached(
            "SELECT document FROM retrieval_checkpoints
             WHERE package_id=?1 AND target_id=?2 AND capability=?3 AND revision=?4 AND direction=?5 AND contract=?6",
        )?.query_row(self.params(), |row| row.get::<_, String>(0))
            .optional()?.map(|json| serde_json::from_str(&json)).transpose().map_err(Into::into)
    }

    /// Every answer of the series in the order it was given, wherever it arrived from.
    fn exact(&self, db: &Connection) -> Result<Option<(RetrievalCheckpoint, PredictionHistory)>, StorageError> {
        let mut statement = db.prepare_cached(
            "SELECT a.created_at,o.assessed,coalesce(json_type(a.response,'$.captureId')='text',0)
             FROM review_observations o JOIN review_attempts a ON a.id=o.attempt_id
             JOIN review_encounters e ON e.id=a.encounter_id
             JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
             WHERE o.package_id=?1 AND o.target_id=?2 AND o.capability=?3
               AND o.assessed IS NOT NULL AND a.active=1
               AND json_extract(w.admission,'$.packageRevision')=?4
               AND json_extract(w.admission,'$.probe.direction')=?5
               AND json_extract(w.admission,'$.probe.contractVersion')=?6
             ORDER BY a.created_at,a.sequence,o.row_id",
        )?;
        let mut rows = statement.query(self.params())?;
        let mut state = None;
        while let Some(row) = rows.next()? {
            let observation = RetrievalObservation { at: row.get(0)?, fluent: row.get(1)?, validated: row.get(2)? };
            // Match the persisted numeric boundary between ordinary writes.
            state = match retrieval_checkpoint(&[observation], state, false) {
                Some((next, _)) => Some(serde_json::from_slice(&serde_json::to_vec(&next)?)?),
                None => None,
            };
        }
        Ok(state.map(|state| (state, PredictionHistory::RetainedReplay)))
    }

    fn replay(&self, db: &Connection, incompatible: bool) -> Result<Option<(RetrievalCheckpoint, PredictionHistory)>, StorageError> {
        // Only qualifying rows can inform the posterior. The extra row witnesses truncation.
        let mut statement = db.prepare_cached(
            "SELECT a.created_at,o.assessed,json_type(a.response,'$.captureId')='text'
             FROM review_observations o JOIN review_attempts a ON a.id=o.attempt_id
             JOIN review_encounters e ON e.id=a.encounter_id
             JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
             WHERE o.package_id=?1 AND o.target_id=?2 AND o.capability=?3
               AND o.assessed IS NOT NULL AND a.active=1
               AND json_extract(w.admission,'$.packageRevision')=?4
               AND json_extract(w.admission,'$.probe.direction')=?5
               AND json_extract(w.admission,'$.probe.contractVersion')=?6
             ORDER BY a.created_at DESC,a.sequence DESC LIMIT ?7",
        )?;
        let mut rows = statement.query_map(
            params![self.key.package_id,self.key.target_id,self.key.capability,self.revision,self.direction,self.contract,HISTORY_LIMIT + 1],
            |row| Ok(RetrievalObservation {
                at: row.get(0)?, fluent: row.get(1)?,
                validated: row.get::<_, Option<bool>>(2)?.unwrap_or(false),
            }),
        )?.collect::<Result<Vec<_>, _>>()?;
        let earlier_revisions: bool = db.query_row(
            "SELECT EXISTS(
               SELECT 1 FROM review_observations o JOIN review_attempts a ON a.id=o.attempt_id
               JOIN review_encounters e ON e.id=a.encounter_id
               JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
               WHERE o.package_id=?1 AND o.target_id=?2 AND o.capability=?3
                 AND o.assessed IS NOT NULL AND a.active=1
                 AND json_extract(w.admission,'$.probe.direction')=?5
                 AND (json_extract(w.admission,'$.packageRevision')<>?4
                     OR json_extract(w.admission,'$.probe.contractVersion')<>?6))",
            self.params(), |row| row.get(0),
        )?;
        let incomplete = rows.len() > HISTORY_LIMIT || earlier_revisions || incompatible;
        rows.truncate(HISTORY_LIMIT);
        rows.reverse();
        Ok(retrieval_checkpoint(&rows, None, incomplete))
    }
}

pub(crate) fn advance(
    db: &Connection, admission: &ReviewAdmission, key: &KnowledgeKey, row: RetrievalObservation,
    corrected: bool,
) -> Result<(), StorageError> {
    let series = Series::new(admission, key);
    let previous = if corrected { None } else { series.checkpoint(db)? };
    let next = previous.and_then(|(state, basis)| {
        retrieval_checkpoint(&[row], Some(state), false)
            .filter(|(_, history)| *history == PredictionHistory::CompatibleCheckpoint)
            .map(|(checkpoint, _)| (checkpoint, basis))
    });
    // An older answer that arrives late takes its own place in the series.
    let late = previous.is_some_and(|(state, _)| state.is_past(row.at));
    let state = match next {
        Some(state) => Some(state),
        None if late => series.exact(db)?,
        None => series.replay(db, previous.is_some())?,
    };
    if let Some(state) = state {
        db.execute(
            "INSERT OR REPLACE INTO retrieval_checkpoints VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![key.package_id,key.target_id,key.capability,series.revision,series.direction,
                series.contract,serde_json::to_string(&state)?],
        )?;
    }
    Ok(())
}

impl ProfileStore {
    /// Explicit offline verification, without reading or changing current checkpoints.
    pub fn replay_prediction(&self, admission: &ReviewAdmission, key: &KnowledgeKey, at: i64)
        -> Result<Option<RetrievalPrediction>, StorageError>
    {
        Ok(Series::new(admission,key).exact(&self.connection)?
            .map(|(state,history)| state.prediction(at,history)))
    }

    pub fn decision_deadline_close(&self, deadline: &str, at: i64) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT julianday(?1) - julianday(date(?2,'unixepoch')) BETWEEN 0 AND 7",
            params![deadline, at], |row| row.get(0),
        )?)
    }

    pub fn decision_material(
        &self, id: &MaterialId, revision: u32,
    ) -> Result<Option<Material>, StorageError> {
        let exists: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM materials WHERE id=?1 AND revision=?2 AND excluded=0)",
            params![id.0,revision], |row| row.get(0),
        )?;
        exists.then(|| self.material(id)).transpose()
    }

    pub fn decision_due(&self, admission: &ReviewAdmission, at: i64) -> Result<bool, StorageError> {
        Ok(crate::review_read::schedule(&self.connection, admission)?.is_some_and(|row| row.due_at <= at))
    }

    pub fn decision_catalog_ready(&self, package: &str, revision: &str) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM collection_catalogs WHERE package_id=?1 AND revision=?2 AND processed=total)",
            params![package, revision], |row| row.get(0),
        )?)
    }

    /// Discover recent actual task contracts without loading whole sessions or scanning the catalog.
    pub fn recent_prediction_admissions(
        &self, package: &str, revision: &str,
    ) -> Result<Vec<ReviewAdmission>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "WITH recent AS MATERIALIZED (
                SELECT encounter_id, sequence FROM review_attempts
                WHERE active=1 ORDER BY sequence DESC LIMIT 64
             )
             SELECT w.admission FROM recent a JOIN review_encounters e ON e.id=a.encounter_id
             JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
             WHERE json_extract(w.admission,'$.packageId')=?1
               AND json_extract(w.admission,'$.packageRevision')=?2
             ORDER BY a.sequence DESC LIMIT 12",
        )?;
        statement.query_map(params![package, revision], |row| row.get::<_, String>(0))?
            .map(|json| Ok(serde_json::from_str(&json?)?)).collect()
    }

    pub fn decision_prediction(
        &self, admission: &ReviewAdmission, key: &KnowledgeKey, at: i64,
    ) -> Result<Option<RetrievalPrediction>, StorageError> {
        bounded(&key.package_id, 512)?;
        bounded(&key.target_id, 512)?;
        bounded(&key.capability, 512)?;
        let series = Series::new(admission, key);
        let checkpoint = series.checkpoint(&self.connection)?;
        if let Some((state, basis)) = checkpoint
            && retrieval_checkpoint(&[], Some(state), false).is_some()
        {
            let history = if basis == PredictionHistory::RecentOnly { basis } else { PredictionHistory::CompatibleCheckpoint };
            return Ok(Some(state.prediction(at, history)));
        }
        Ok(series.replay(&self.connection, checkpoint.is_some())?.map(|(state, basis)| state.prediction(at, basis)))
    }

    pub fn decision_scope_contains(&self, goal: &PlanGoal, key: &KnowledgeKey) -> Result<bool, StorageError> {
        let (_, description, outcome) = plan::outcome(&self.connection, &goal.package_id, &goal.outcome_id)?;
        let mut values = vec![Value::Text(key.package_id.clone()), Value::Text(key.target_id.clone())];
        let subsets: Vec<_> = outcome.groups.iter().filter(|group| {
            goal.groups.contains(&group.id) && outcome.requirements.iter()
                .any(|requirement| requirement.capability == key.capability && requirement.groups.contains(&group.id))
        }).filter_map(|group| plan::members(&description, group, &mut values).ok()).collect();
        if subsets.is_empty() {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM ({}) WHERE target_id=?2)", subsets.join(" UNION ALL ")),
            params_from_iter(&values), |row| row.get(0),
        )?)
    }

    pub fn decision_protected_session(&self) -> Result<Option<ReviewSessionId>, StorageError> {
        use rusqlite::OptionalExtension;
        Ok(self.connection.query_row(
            "SELECT id FROM review_sessions WHERE json_extract(projection,'$.state') IN ('active','paused','unavailable')
             AND (json_type(projection,'$.encounter')='object' OR suspended IS NOT NULL
                  OR EXISTS(SELECT 1 FROM review_work w WHERE w.session_id=review_sessions.id AND w.admitted=0))
             ORDER BY touched DESC,id LIMIT 1",
            [], |row| Ok(ReviewSessionId(row.get(0)?)),
        ).optional()?)
    }
}
