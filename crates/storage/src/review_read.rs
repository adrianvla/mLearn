use crate::{ProfileStore, StorageError, review_event::shown};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) fn session(
    db: &Connection,
    id: &ReviewSessionId,
) -> Result<ReviewSession, StorageError> {
    let json: String = db.query_row(
        "SELECT projection FROM review_sessions WHERE id=?1",
        [&id.0],
        |r| r.get(0),
    )?;
    Ok(serde_json::from_str(&json)?)
}

pub(crate) fn admission(
    db: &Connection,
    encounter: &ReviewEncounterId,
) -> Result<ReviewAdmission, StorageError> {
    let json: String = db.query_row(
        "SELECT w.admission FROM review_encounters e JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id WHERE e.id=?1",
        [&encounter.0], |r| r.get(0),
    )?;
    Ok(serde_json::from_str(&json)?)
}

impl ProfileStore {
    pub fn review_practice_materials(
        &self,
        items: &[PracticeItem],
    ) -> Result<Vec<Material>, StorageError> {
        crate::review_admission::practice_items(items)?;
        items
            .iter()
            .map(|item| {
                crate::review_admission::practice_material(&self.connection, &item.material_id)
            })
            .collect()
    }

    /// What was asked by a question that this device has opened.
    pub fn review_admitted(
        &self,
        encounter: &ReviewEncounterId,
    ) -> Result<ReviewAdmission, StorageError> {
        admission(&self.connection, encounter)
    }

    pub fn review_session(&self, id: &ReviewSessionId) -> Result<ReviewSession, StorageError> {
        let session = session(&self.connection, id)?;
        shown(&self.connection, &self.names, session)
    }

    pub fn review_sessions(&self) -> Result<Vec<ReviewSession>, StorageError> {
        let mut stmt = self
            .connection
            .prepare("SELECT projection FROM review_sessions ORDER BY touched DESC,id LIMIT 32")?;
        stmt.query_map([], |r| r.get::<_, String>(0))?
            .map(|v| shown(&self.connection, &self.names, serde_json::from_str(&v?)?))
            .collect()
    }

    /// The Review the learner left open last, with something still to answer in it, if it is about this
    /// language or does not say about which.
    pub fn unfinished_review(
        &self,
        package_id: &str,
    ) -> Result<Option<ReviewSessionId>, StorageError> {
        Ok(self.connection.query_row(
            "SELECT id FROM review_sessions WHERE is_open=1
             AND (is_asking=1 OR suspended IS NOT NULL
                  OR EXISTS(SELECT 1 FROM review_work w WHERE w.session_id=review_sessions.id AND w.admitted=0))
             AND (package_id IS NULL OR package_id=?1)
             ORDER BY touched DESC,id LIMIT 1",
            [package_id], |row| Ok(ReviewSessionId(row.get(0)?)),
        ).optional()?)
    }

    pub fn review_source(
        &self,
        id: &ReviewSessionId,
        encounter: &ReviewEncounterId,
    ) -> Result<Option<SourceAnchor>, StorageError> {
        let belongs: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM review_encounters WHERE id=?1 AND session_id=?2)",
            params![encounter.0, id.0],
            |r| r.get(0),
        )?;
        if !belongs {
            return Err(StorageError::Invalid(
                "Encounter does not belong to session".into(),
            ));
        }
        Ok(admission(&self.connection, encounter)?.source)
    }
}
