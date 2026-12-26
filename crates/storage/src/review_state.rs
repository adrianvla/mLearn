use crate::{
    StorageError, review_admission::next, review_attempt, review_event::Writing, review_read,
};
use mlearn_core::*;
use rusqlite::Connection;

pub(crate) fn apply(
    db: &Connection,
    session: &mut ReviewSession,
    command: &ReviewCommand,
    writing: &Writing<'_>,
) -> Result<(), StorageError> {
    let now = writing.now;
    if session.state == ReviewSessionState::Stopped
        && !matches!(command, ReviewCommand::Stop { .. })
    {
        return Err(StorageError::Invalid(
            "This Practice scope has ended".into(),
        ));
    }
    if session.state == ReviewSessionState::Paused
        && !matches!(
            command,
            ReviewCommand::Resume { .. } | ReviewCommand::Pause { .. } | ReviewCommand::Stop { .. }
        )
    {
        return Err(StorageError::Invalid(
            "Resume Review before changing it".into(),
        ));
    }
    let assessment = matches!(session.mode, ReviewMode::Assessment { .. });
    if assessment
        && matches!(
            command,
            ReviewCommand::Undo { .. }
                | ReviewCommand::Correct { .. }
                | ReviewCommand::Assistance { .. }
        )
    {
        return Err(StorageError::Invalid(
            "An assessment keeps its first response and allows no lookups".into(),
        ));
    }
    let mix_up = match command {
        ReviewCommand::Next { .. }
        | ReviewCommand::Undo { .. }
        | ReviewCommand::MixUp { .. }
        | ReviewCommand::Stop { .. } => session.mix_up.take(),
        _ => None,
    };
    session.end = None;
    match command {
        ReviewCommand::Start { .. } | ReviewCommand::CaptureResponse { .. } => Err(
            StorageError::Invalid("Use the Review admission/capture entry point".into()),
        ),
        ReviewCommand::Next { .. } if corrects(session) => review_attempt::resume(db, session),
        ReviewCommand::Next { .. } => next(db, session, writing.now),
        ReviewCommand::Stop { .. } => {
            let is_review = session.mode.is_scheduled();
            if !assessment
                && !is_review
                && !matches!(session.mode, ReviewMode::CollectionPractice { .. })
            {
                return Err(StorageError::Invalid(
                    "This Practice goes on until its last item".into(),
                ));
            }
            if assessment && session.state == ReviewSessionState::Paused {
                crate::assessment::resume(db, &session.id, now)?;
            }
            session.state = ReviewSessionState::Stopped;
            session.encounter = None;
            session.can_undo = false;
            session.message = if assessment {
                Some("Assessment ended; unanswered items are not scored".into())
            } else if is_review {
                None
            } else {
                Some("Practice ended; completed responses are retained".into())
            };
            Ok(())
        }
        ReviewCommand::Pause { .. } => {
            if let Some(encounter) = session.encounter.as_mut()
                && matches!(
                    encounter.conditions.delivery,
                    ReviewDelivery::Pending | ReviewDelivery::Started
                )
            {
                // Pausing releases the player; commit its interruption with the
                // session state rather than relying on a later renderer cleanup.
                encounter.conditions.delivery = ReviewDelivery::Interrupted;
            }
            if assessment {
                crate::assessment::pause(db, &session.id, now)?;
            }
            session.state = ReviewSessionState::Paused;
            Ok(())
        }
        ReviewCommand::Resume { .. } => {
            if session.state != ReviewSessionState::Paused {
                return Err(StorageError::Invalid("Review is not paused".into()));
            }
            if assessment {
                crate::assessment::resume(db, &session.id, now)?;
            }
            session.state =
                if session.total == Some(session.completed) && session.encounter.is_none() {
                    ReviewSessionState::Complete
                } else {
                    ReviewSessionState::Active
                };
            Ok(())
        }
        ReviewCommand::Submit { response, .. } => {
            review_attempt::submit(db, session, response, writing)
        }
        ReviewCommand::Undo { .. } => review_attempt::back(db, session),
        ReviewCommand::MixUp { answer, .. } => {
            let asked = mix_up
                .ok_or_else(|| StorageError::Invalid("Nothing was asked about a mix-up".into()))?;
            writing.mixed(&asked, answer)
        }
        ReviewCommand::Correct { response, .. } => {
            review_attempt::correct(db, session, response, writing)
        }
        ReviewCommand::Reveal { encounter_id, .. } => {
            let encounter = current(session, encounter_id)?;
            // Only what was there before the answer was shown is help.
            db.execute(
                "UPDATE review_encounters SET revealed_at=?2,before=?3
                 WHERE id=?1 AND revealed_at IS NULL",
                rusqlite::params![
                    encounter_id.0,
                    writing.now,
                    serde_json::to_string(&encounter.conditions)?
                ],
            )?;
            let admission = review_read::admission(db, encounter_id)?;
            encounter.answer = Some(admission.probe.answer);
            encounter.conditions.revealed = true;
            encounter.capture = crate::review_capture::read(db, encounter_id, true)?;
            let keys = admission.task.map_or_else(
                || {
                    admission
                        .probe
                        .targets
                        .into_iter()
                        .map(|row| row.link)
                        .collect()
                },
                |task| task.answer_supplied,
            );
            crate::review_capture::disclose(db, encounter_id, &keys, "answer", writing.now)?;
            Ok(())
        }
        ReviewCommand::Assistance {
            encounter_id,
            assistance,
            ..
        } => {
            let encounter = current(session, encounter_id)?;
            if !encounter.conditions.assistance.contains(assistance) {
                encounter.conditions.assistance.push(*assistance);
            }
            Ok(())
        }
        ReviewCommand::Delivery {
            encounter_id,
            delivery,
            ..
        } => {
            let encounter = current(session, encounter_id)?;
            if encounter.required_media.is_none() {
                return Err(StorageError::Invalid(
                    "Encounter has no required audio".into(),
                ));
            }
            let previous = encounter.conditions.delivery;
            let valid = match delivery {
                ReviewDelivery::NotRequired => false,
                ReviewDelivery::Pending => true,
                ReviewDelivery::Started => {
                    matches!(previous, ReviewDelivery::Pending | ReviewDelivery::Started)
                }
                ReviewDelivery::Completed => matches!(
                    previous,
                    ReviewDelivery::Started | ReviewDelivery::Completed
                ),
                ReviewDelivery::Interrupted | ReviewDelivery::Failed => true,
            };
            if !valid {
                return Err(StorageError::Invalid(
                    "Invalid Review audio transition".into(),
                ));
            }
            if *delivery == ReviewDelivery::Pending && previous != ReviewDelivery::Pending {
                encounter.conditions.exposure_count =
                    encounter.conditions.exposure_count.saturating_add(1);
                if !encounter
                    .conditions
                    .assistance
                    .contains(&ReviewAssistance::RepeatedExposure)
                {
                    encounter
                        .conditions
                        .assistance
                        .push(ReviewAssistance::RepeatedExposure);
                }
            }
            encounter.conditions.delivery = *delivery;
            Ok(())
        }
    }
}

/// An earlier answer is shown again.
pub(crate) fn corrects(session: &ReviewSession) -> bool {
    let encounter = session.encounter.as_ref();
    encounter.is_some_and(|encounter| encounter.correction)
}

pub(crate) fn current<'a>(
    session: &'a mut ReviewSession,
    id: &ReviewEncounterId,
) -> Result<&'a mut ReviewEncounter, StorageError> {
    session
        .encounter
        .as_mut()
        .filter(|value| &value.id == id)
        .ok_or_else(|| StorageError::Invalid("Encounter is not the current Review task".into()))
}
