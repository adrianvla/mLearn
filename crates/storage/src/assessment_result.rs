//! Assessment results: first responses scored against the stored blueprint and pool,
//! active time excluding pauses, and the limits the scoring cannot get past.
use crate::{ProfileStore, StorageError, review_read};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;

fn active_time(started: i64, pauses: &[(i64, Option<i64>)], at: i64, now: i64) -> (u32, u32) {
    let paused: i64 = pauses
        .iter()
        .map(|(from, to)| (to.unwrap_or(now).min(at) - (*from).min(at)).max(0))
        .sum();
    let clamp = |value: i64| u32::try_from(value.max(0)).unwrap_or(u32::MAX);
    (clamp(at - started - paused), clamp(paused))
}

fn result(
    db: &Connection,
    session_id: &ReviewSessionId,
    now: i64,
) -> Result<AssessmentResult, StorageError> {
    let session = review_read::session(db, session_id)?;
    let ReviewMode::Assessment { query, sections } = &session.mode else {
        return Err(StorageError::Invalid(
            "This session is not an assessment".into(),
        ));
    };
    let (outcome, pools, started): (String, String, i64) = db
        .query_row(
            "SELECT outcome,pools,started_at FROM assessment_runs WHERE session_id=?1",
            [&session_id.0],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| StorageError::Invalid("Assessment record is missing".into()))?;
    let outcome: OutcomeDefinition = serde_json::from_str(&outcome)?;
    let pools: Vec<u32> = serde_json::from_str(&pools)?;
    let blueprint = outcome
        .assessment(&query.assessment_id)
        .ok_or_else(|| StorageError::Invalid("Assessment record is incomplete".into()))?;
    let pauses: Vec<(i64, Option<i64>)> = db
        .prepare("SELECT paused_at,resumed_at FROM assessment_pauses WHERE session_id=?1 ORDER BY paused_at")?
        .query_map([&session_id.0], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut answers = BTreeMap::new();
    let mut last = started;
    for row in db
        .prepare("SELECT e.projection,a.t,a.quality,
            (SELECT min(r.right) FROM result r WHERE r.id=a.id),
            EXISTS(SELECT 1 FROM result r WHERE r.id=a.id AND r.got IN ('skip','unjudged'))
            FROM answered a JOIN review_encounters e ON e.answer=a.id WHERE e.session_id=?1 ORDER BY a.at")?
        .query_map([&session_id.0], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, Option<u8>>(2)?,
            row.get::<_, Option<bool>>(3)?, row.get::<_, bool>(4)?)))?
    {
        let (encounter, at, quality, checked, skipped) = row?;
        let ReviewSubject::Target { target_id } =
            serde_json::from_str::<ReviewEncounter>(&encounter)?.subject
        else {
            return Err(StorageError::Invalid("An assessment asks about entries of a list".into()));
        };
        last = last.max(at);
        // One missed part makes the item incorrect. In a checked run only what the package
        // checked without help counts.
        let quality = if query.checked {
            checked.map(|correct| if correct { AttemptQuality::Struggled } else { AttemptQuality::Missed })
        } else {
            match quality {
                Some(0) => Some(AttemptQuality::Missed),
                Some(_) if !skipped => Some(AttemptQuality::Struggled),
                _ => None,
            }
        };
        answers.insert(target_id, (quality, active_time(started, &pauses, at, now).0));
    }
    let progress = match session.state {
        ReviewSessionState::Complete => AssessmentProgress::Finished,
        ReviewSessionState::Stopped => AssessmentProgress::Ended,
        ReviewSessionState::Active
        | ReviewSessionState::Paused
        | ReviewSessionState::Unavailable => AssessmentProgress::InProgress,
    };
    let end = if progress == AssessmentProgress::InProgress {
        now
    } else {
        last
    };
    let (elapsed_seconds, paused_seconds) = active_time(started, &pauses, end, now);
    let mut limits = Vec::new();
    if outcome.provenance != OutcomeProvenance::AssessmentMapping {
        limits.push(EvidenceLimit::NotOfficial {
            provenance: outcome.provenance,
        });
    }
    let grading = if query.checked {
        AssessmentGrading::Validated
    } else {
        blueprint.grading
    };
    if grading == AssessmentGrading::SelfGraded {
        limits.push(EvidenceLimit::SelfGraded);
    }
    let (mut late, mut unanswered) = (0, 0);
    let mut results = Vec::new();
    for (index, draw) in sections.iter().enumerate() {
        let section = blueprint
            .sections
            .iter()
            .find(|value| value.id == draw.section)
            .ok_or_else(|| StorageError::Invalid("Assessment record is incomplete".into()))?;
        let mut items = Vec::new();
        for item in &draw.items {
            let outcome = match answers.get(&item.target_id) {
                None | Some((None, _)) => AssessmentItemOutcome::Unanswered,
                Some((_, at))
                    if blueprint
                        .time_limit_seconds
                        .is_some_and(|limit| *at > limit) =>
                {
                    AssessmentItemOutcome::Late
                }
                Some((Some(AttemptQuality::Missed), _)) => AssessmentItemOutcome::Incorrect,
                Some((Some(AttemptQuality::Struggled | AttemptQuality::Fluent), _)) => {
                    AssessmentItemOutcome::Correct
                }
            };
            late += u32::from(outcome == AssessmentItemOutcome::Late);
            unanswered += u32::from(outcome == AssessmentItemOutcome::Unanswered);
            let label = db
                .query_row(
                    "SELECT json_extract(document,'$.summary.title') FROM collection_targets
                    WHERE package_id=?1 AND target_id=?2",
                    params![item.package_id, item.target_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten()
                .unwrap_or_else(|| item.target_id.clone());
            items.push(AssessmentItemResult {
                target_id: item.target_id.clone(),
                label,
                outcome,
            });
        }
        let correct = items
            .iter()
            .filter(|item| item.outcome == AssessmentItemOutcome::Correct)
            .count();
        let met = section
            .minimum_correct
            .filter(|_| progress != AssessmentProgress::InProgress)
            .map(|minimum| correct >= minimum as usize);
        if section.minimum_correct.is_none() {
            limits.push(EvidenceLimit::NoPassMark {
                section: section.label.clone(),
            });
        }
        let pool = pools.get(index).copied().unwrap_or_default();
        limits.push(EvidenceLimit::Sample {
            drawn: draw.items.len() as u32,
            pool,
            section: section.label.clone(),
        });
        results.push(AssessmentSectionResult {
            section: section.id.clone(),
            label: section.label.clone(),
            capability: section.capability.clone(),
            pool,
            minimum_correct: section.minimum_correct,
            met,
            items,
        });
    }
    if late > 0 {
        limits.push(EvidenceLimit::LateNotScored { count: late });
    }
    if unanswered > 0 && progress != AssessmentProgress::InProgress {
        limits.push(EvidenceLimit::Unanswered { count: unanswered });
    }
    limits.push(EvidenceLimit::Package {
        text: outcome.limitations.clone(),
    });
    Ok(AssessmentResult {
        session_id: session_id.clone(),
        query: query.clone(),
        label: blueprint.label.clone(),
        package_revision: sections
            .first()
            .and_then(|draw| draw.items.first())
            .map(|item| item.package_revision.clone())
            .unwrap_or_default(),
        grading,
        feedback: blueprint.feedback,
        time_limit_seconds: blueprint.time_limit_seconds,
        elapsed_seconds,
        paused_seconds,
        progress,
        sections: results,
        limits,
    })
}

impl ProfileStore {
    pub fn assessment_result(
        &self,
        session_id: &ReviewSessionId,
        now: i64,
    ) -> Result<AssessmentResult, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let value = result(&tx, session_id, now)?;
        tx.commit()?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::active_time;

    #[test]
    fn active_time_excludes_closed_and_open_pauses() {
        assert_eq!(active_time(100, &[], 160, 200), (60, 0));
        assert_eq!(active_time(100, &[(120, Some(150))], 200, 200), (70, 30));
        assert_eq!(active_time(100, &[(120, Some(150))], 130, 200), (20, 10));
        assert_eq!(active_time(100, &[(180, None)], 200, 200), (80, 20));
    }
}
