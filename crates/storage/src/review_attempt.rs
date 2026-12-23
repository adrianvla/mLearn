use crate::{StorageError, review_event::Writing, review_read};
use mlearn_core::*;
use rusqlite::{Connection, params};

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

fn last(db: &Connection, session: &ReviewSession) -> Result<ReviewEncounterId, StorageError> {
    let id: Option<String> = db.query_row(
        "SELECT last_encounter FROM review_sessions WHERE id=?1",
        [&session.id.0],
        |r| r.get(0),
    )?;
    id.map(ReviewEncounterId)
        .ok_or_else(|| StorageError::Invalid("No recent Review response to correct".into()))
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
        "UPDATE review_encounters SET answer=?2,conditions=?3 WHERE id=?1",
        params![
            encounter.id.0,
            answer.as_str(),
            serde_json::to_string(&encounter.conditions)?
        ],
    )?;
    db.execute(
        "UPDATE review_sessions SET last_encounter=?2 WHERE id=?1",
        params![session.id.0, encounter.id.0],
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

pub(crate) fn undo(
    db: &Connection,
    session: &mut ReviewSession,
    writing: &Writing<'_>,
) -> Result<(), StorageError> {
    if !session.can_undo {
        return Err(StorageError::Invalid(
            "No recent Review response to undo".into(),
        ));
    }
    let id = last(db, session)?;
    let encounter_json: String = db.query_row(
        "SELECT projection FROM review_encounters WHERE id=?1",
        [&id.0],
        |r| r.get(0),
    )?;
    let mut encounter: ReviewEncounter = serde_json::from_str(&encounter_json)?;
    let admission = review_read::admission(db, &id)?;
    writing.undo(&session.id, &id)?;
    db.execute(
        "UPDATE review_sessions SET suspended=?2 WHERE id=?1",
        params![
            session.id.0,
            session
                .encounter
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?
        ],
    )?;
    encounter.correction = true;
    // The answer and original exposure remain visible; Undo never manufactures
    // another cold retrieval attempt.
    encounter.answer = Some(admission.probe.answer);
    encounter.conditions.revealed = true;
    session.encounter = Some(encounter);
    session.can_undo = false;
    session.completed = session
        .completed
        .checked_sub(1)
        .ok_or_else(|| StorageError::Invalid("Review progress is inconsistent".into()))?;
    session.state = ReviewSessionState::Active;
    session.message = None;
    Ok(())
}

pub(crate) fn correct(
    db: &Connection,
    session: &mut ReviewSession,
    response: &ReviewResponse,
    writing: &Writing<'_>,
) -> Result<(), StorageError> {
    let encounter = session
        .encounter
        .as_ref()
        .ok_or_else(|| StorageError::Invalid("No Review response under correction".into()))?;
    if !encounter.correction || last(db, session)? != encounter.id {
        return Err(StorageError::Invalid(
            "Undo a recent response before correcting it".into(),
        ));
    }
    validate(response, encounter)?;
    let conditions: String = db.query_row(
        "SELECT conditions FROM review_encounters WHERE id=?1",
        [&encounter.id.0],
        |r| r.get(0),
    )?;
    let admission = review_read::admission(db, &encounter.id)?;
    let mut original = encounter.clone();
    original.conditions = serde_json::from_str(&conditions)?;
    writing.correct(&session.id, &original, response, &admission)?;
    let suspended: Option<String> = db.query_row(
        "SELECT suspended FROM review_sessions WHERE id=?1",
        [&session.id.0],
        |r| r.get(0),
    )?;
    db.execute(
        "UPDATE review_sessions SET suspended=NULL WHERE id=?1",
        [&session.id.0],
    )?;
    // Keep the corrected encounter's original retrieval conditions in history.
    original.correction = false;
    db.execute(
        "UPDATE review_encounters SET projection=?2 WHERE id=?1",
        params![original.id.0, serde_json::to_string(&original)?],
    )?;
    session.encounter = suspended.map(|v| serde_json::from_str(&v)).transpose()?;
    session.completed = session
        .completed
        .checked_add(1)
        .ok_or_else(|| StorageError::Invalid("Review progress exhausted".into()))?;
    session.can_undo = true;
    session.state = if session.total == Some(session.completed) && session.encounter.is_none() {
        ReviewSessionState::Complete
    } else {
        ReviewSessionState::Active
    };
    Ok(())
}
