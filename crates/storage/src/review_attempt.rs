use crate::{review_event::Writing, review_read, StorageError};
use mlearn_core::*;
use rusqlite::{params, Connection, OptionalExtension};

fn validate(response: &ReviewResponse, encounter: &ReviewEncounter) -> Result<(), StorageError> {
    let requires_capture = encounter
        .task
        .as_ref()
        .is_some_and(|task| !matches!(task.response_spec, ResponseSpec::SelfReport));
    if requires_capture != response.capture_id.is_some()
        || response.capture_id.as_ref() != encounter.capture.as_ref().map(|capture| &capture.id)
    {
        return Err(StorageError::Invalid(
            "Submit the immutable captured response for this task".into(),
        ));
    }
    if response.encounter_id != encounter.id
        || !encounter.conditions.revealed
        || response.grades.len() != encounter.targets.len()
    {
        return Err(StorageError::Invalid(
            "Reveal and rate each Review target exactly once".into(),
        ));
    }
    let mut ids = std::collections::HashSet::new();
    for grade in &response.grades {
        if !ids.insert(&grade.target_id)
            || !encounter
                .targets
                .iter()
                .any(|target| target.id == grade.target_id)
            || (grade.easy && grade.quality != Some(AttemptQuality::Fluent))
        {
            return Err(StorageError::Invalid(
                "Invalid Review response target or Easy grade".into(),
            ));
        }
    }
    Ok(())
}

/// The answered card before `current`, or the last one.
fn earlier(
    db: &Connection,
    session: &ReviewSessionId,
    current: Option<&ReviewEncounterId>,
) -> Result<Option<ReviewEncounter>, StorageError> {
    let json: Option<String> = db
        .query_row(
            "SELECT projection FROM review_encounters e WHERE session_id=?1 AND answer IS NOT NULL
               AND (?2 IS NULL OR rowid<(SELECT rowid FROM review_encounters WHERE id=?2))
             ORDER BY rowid DESC LIMIT 1",
            params![session.0, current.map(|id| &id.0)],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json.map(|json| serde_json::from_str(&json)).transpose()?)
}

pub(crate) fn submit(
    db: &Connection,
    session: &mut ReviewSession,
    response: &ReviewResponse,
    writing: &Writing<'_>,
) -> Result<(), StorageError> {
    let encounter = session
        .encounter
        .as_ref()
        .ok_or_else(|| StorageError::Invalid("No admitted Review encounter".into()))?;
    if encounter.correction {
        return Err(StorageError::Invalid(
            "Replace the undone response with Correct".into(),
        ));
    }
    validate(response, encounter)?;
    let admission = review_read::admission(db, &encounter.id)?;
    let answer = writing.answer(session, encounter, response, &admission)?;
    db.execute(
        "UPDATE review_encounters SET answer=?2 WHERE id=?1",
        params![encounter.id.0, answer.as_str()],
    )?;
    session.completed = session
        .completed
        .checked_add(1)
        .ok_or_else(|| StorageError::Invalid("Review progress exhausted".into()))?;
    session.can_undo = true;
    session.encounter = None;
    if session.total == Some(session.completed) {
        session.state = ReviewSessionState::Complete;
    }
    Ok(())
}

/// Goes back to the answered card before the one that is shown. Nothing changes yet: only an
/// answer that is corrected counts differently, and the ones passed on the way stay.
pub(crate) fn back(db: &Connection, session: &mut ReviewSession) -> Result<(), StorageError> {
    let shown = session.encounter.as_ref();
    let correcting = shown.filter(|encounter| encounter.correction);
    let mut encounter = earlier(db, &session.id, correcting.map(|shown| &shown.id))?
        .filter(|_| session.can_undo)
        .ok_or_else(|| StorageError::Invalid("No earlier Review response".into()))?;
    if correcting.is_none() {
        let suspended = shown.map(serde_json::to_string).transpose()?;
        db.execute(
            "UPDATE review_sessions SET suspended=?2 WHERE id=?1",
            params![session.id.0, suspended],
        )?;
    }
    // The answer and how it was first shown remain visible; going back never manufactures
    // another cold retrieval attempt.
    let admission = review_read::admission(db, &encounter.id)?;
    encounter.correction = true;
    encounter.answer = Some(admission.probe.answer);
    encounter.answer_writing = admission.probe.answer_writing;
    encounter.conditions.revealed = true;
    session.can_undo = earlier(db, &session.id, Some(&encounter.id))?.is_some();
    session.encounter = Some(encounter);
    session.state = ReviewSessionState::Active;
    session.message = None;
    Ok(())
}

/// Straight back to where the learner was before going back.
pub(crate) fn resume(db: &Connection, session: &mut ReviewSession) -> Result<(), StorageError> {
    let suspended: Option<String> = db.query_row(
        "SELECT suspended FROM review_sessions WHERE id=?1",
        [&session.id.0],
        |r| r.get(0),
    )?;
    session.encounter = suspended.map(|v| serde_json::from_str(&v)).transpose()?;
    session.can_undo = true;
    session.state = if session.total == Some(session.completed) && session.encounter.is_none() {
        ReviewSessionState::Complete
    } else {
        ReviewSessionState::Active
    };
    Ok(())
}

pub(crate) fn correct(
    db: &Connection,
    session: &mut ReviewSession,
    response: &ReviewResponse,
    writing: &Writing<'_>,
) -> Result<(), StorageError> {
    let encounter = session.encounter.as_ref();
    let encounter = encounter
        .filter(|encounter| encounter.correction)
        .ok_or_else(|| StorageError::Invalid("No Review response under correction".into()))?;
    validate(response, encounter)?;
    if response.grades.iter().all(|grade| grade.quality.is_none()) && encounter.capture.is_none() {
        writing.undo(&encounter.id)?;
    } else {
        let admission = review_read::admission(db, &encounter.id)?;
        writing.correct(encounter, response, &admission)?;
    }
    resume(db, session)
}
