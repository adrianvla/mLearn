//! What the next step on Home is chosen from.
use crate::{ProfileStore, StorageError, plan};
use mlearn_core::{history::LinkEnd, *};
use rusqlite::{params, params_from_iter, types::Value};

impl ProfileStore {
    /// How likely a link is still known, from every clear answer about it.
    pub fn prediction(
        &self,
        link: &LinkEnd,
        at: i64,
    ) -> Result<Option<RetrievalPrediction>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT a.t,r.right,a.checked FROM result r JOIN answered a ON a.id=r.id
             WHERE r.link=?1 AND r.right IS NOT NULL ORDER BY a.at,a.id",
        )?;
        let link = self.names.links.same(link).to_string();
        let rows = statement
            .query_map([link], |row| {
                Ok(RetrievalObservation {
                    at: row.get(0)?,
                    fluent: row.get(1)?,
                    validated: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(retrieval_prediction(&rows, at))
    }

    pub fn decision_deadline_close(&self, deadline: &str, at: i64) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT julianday(?1) - julianday(date(?2,'unixepoch')) BETWEEN 0 AND 7",
            params![deadline, at],
            |row| row.get(0),
        )?)
    }

    pub fn decision_material(
        &self,
        id: &MaterialId,
        revision: u32,
    ) -> Result<Option<Material>, StorageError> {
        let exists: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM materials WHERE id=?1 AND revision=?2 AND excluded=0)",
            params![id.0, revision],
            |row| row.get(0),
        )?;
        exists.then(|| self.material(id)).transpose()
    }

    pub fn decision_due(&self, admission: &ReviewAdmission, at: i64) -> Result<bool, StorageError> {
        Ok(crate::review_read::schedule(&self.connection, admission)?
            .is_some_and(|row| row.due_at <= at))
    }

    pub fn decision_catalog_ready(
        &self,
        package: &str,
        revision: &str,
    ) -> Result<bool, StorageError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM collection_catalogs WHERE package_id=?1 AND revision=?2 AND processed=total)",
            params![package, revision], |row| row.get(0),
        )?)
    }

    /// Discover recent actual task contracts without loading whole sessions or scanning the catalog.
    pub fn recent_prediction_admissions(
        &self,
        package: &str,
        revision: &str,
    ) -> Result<Vec<ReviewAdmission>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "WITH recent AS MATERIALIZED (
                SELECT id, t FROM answered ORDER BY t DESC,id DESC LIMIT 64
             )
             SELECT w.admission FROM recent a JOIN review_encounters e ON e.answer=a.id
             JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id
             WHERE json_extract(w.admission,'$.packageId')=?1
               AND json_extract(w.admission,'$.packageRevision')=?2
             ORDER BY a.t DESC,a.id DESC LIMIT 12",
        )?;
        statement
            .query_map(params![package, revision], |row| row.get::<_, String>(0))?
            .map(|json| Ok(serde_json::from_str(&json?)?))
            .collect()
    }

    pub fn decision_scope_contains(
        &self,
        goal: &PlanGoal,
        key: &KnowledgeKey,
    ) -> Result<bool, StorageError> {
        let (_, description, outcome) =
            plan::outcome(&self.connection, &goal.package_id, &goal.outcome_id)?;
        let mut values = vec![
            Value::Text(key.package_id.clone()),
            Value::Text(key.target_id.clone()),
        ];
        let subsets: Vec<_> = outcome
            .groups
            .iter()
            .filter(|group| {
                goal.groups.contains(&group.id)
                    && outcome.requirements.iter().any(|requirement| {
                        requirement.capability == key.capability
                            && requirement.groups.contains(&group.id)
                    })
            })
            .filter_map(|group| plan::members(&description, group, &mut values).ok())
            .collect();
        if subsets.is_empty() {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM ({}) WHERE target_id=?2)",
                subsets.join(" UNION ALL ")
            ),
            params_from_iter(&values),
            |row| row.get(0),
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
