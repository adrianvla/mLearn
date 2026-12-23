//! What each answer decided, on whichever device it was given. The current answer to a question
//! and the next date of a card follow from these rows alone, so the order in which answers
//! arrive never matters.
use crate::{StorageError, devices::JournalEntry, review_evidence, review_read};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Seconds that still fit a device clock in microseconds.
const LAST_SECOND: i64 = 8_000_000_000;

/// `active` is set for an answer of another device's branch of a session; an answer of this
/// device's own branch has its state in `review_attempts`.
pub(crate) fn prepare(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS review_answers(
            answer TEXT PRIMARY KEY, clock INTEGER NOT NULL, at INTEGER NOT NULL,
            material_id TEXT, probe_id TEXT, schedule TEXT, active INTEGER);
         CREATE INDEX IF NOT EXISTS review_answers_card ON review_answers(material_id, probe_id, at)
            WHERE schedule IS NOT NULL;
         CREATE TABLE IF NOT EXISTS review_elsewhere(
            answer TEXT NOT NULL, package_id TEXT NOT NULL, target_id TEXT NOT NULL,
            capability TEXT NOT NULL, assessed INTEGER NOT NULL,
            PRIMARY KEY(package_id, target_id, capability, answer));
         CREATE INDEX IF NOT EXISTS review_elsewhere_answer ON review_elsewhere(answer);
         CREATE TABLE IF NOT EXISTS review_answers_seen(sequence INTEGER NOT NULL);",
    )?;
    // Answers given with the previous application, also after going back to it. This one marks
    // the last answer it recorded, so only later entries are looked at.
    let found = db.execute(
            "INSERT OR IGNORE INTO review_answers(answer,clock,at)
             SELECT a.id,max(j.clock,min(json_extract(j.payload,'$.now'),?1)*1000000),a.created_at
             FROM device_journal j JOIN review_attempts a
               ON a.session_id=json_extract(j.payload,'$.command.mutation.sessionId')
              AND a.encounter_id=json_extract(j.payload,'$.command.response.encounterId')
             WHERE j.sequence>(SELECT coalesce(max(sequence),0) FROM review_answers_seen) AND j.kind='review'
               AND json_extract(j.payload,'$.command.kind')='submit'",
            [LAST_SECOND],
        )?;
    if found > 0 {
        mark(db)?;
    }
    Ok(())
}

fn mark(db: &Connection) -> Result<(), StorageError> {
    db.execute("DELETE FROM review_answers_seen", [])?;
    db.execute(
        "INSERT INTO review_answers_seen(sequence) SELECT max(sequence) FROM device_journal",
        [],
    )?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Assessed {
    key: KnowledgeKey,
    assessed: bool,
}

/// What another device needs to count an answer it cannot place in its own copy of the session.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Answer {
    encounter: String,
    at: i64,
    card: Option<(String, String)>,
    assessed: Vec<Assessed>,
}

pub(crate) struct Decided {
    attempt: String,
    pub answer: Answer,
    /// When the card is due next, had this been the latest answer to it.
    pub schedule: Option<ReviewSchedule>,
}

/// Describes the answer a command just gave, took back or corrected.
pub(crate) fn decide(
    db: &Connection,
    session: &ReviewSession,
    command: &ReviewCommand,
    received: Option<&ReviewSchedule>,
) -> Result<Option<Decided>, StorageError> {
    let response = match command {
        ReviewCommand::Submit { response, .. } | ReviewCommand::Correct { response, .. } => Some(response),
        ReviewCommand::Undo { .. } => None,
        _ => return Ok(None),
    };
    let (attempt, encounter, at, previous): (String, String, i64, Option<String>) = db.query_row(
        "SELECT a.id,a.encounter_id,a.created_at,a.previous_schedule
         FROM review_sessions s JOIN review_attempts a ON a.id=s.last_attempt WHERE s.id=?1",
        [&session.id.0],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let admission = review_read::admission(db, &ReviewEncounterId(encounter.clone()))?;
    let card = admission
        .subject
        .material()
        .filter(|_| session.mode.is_scheduled())
        .map(|(id, _)| (id.0.clone(), admission.probe.id.clone()));
    let mut schedule = received.cloned();
    if schedule.is_none()
        && card.is_some()
        && let Some((quality, easy)) = response.and_then(review_evidence::quality)
    {
        let previous: Option<ReviewSchedule> =
            previous.map(|text| serde_json::from_str(&text)).transpose()?;
        let id = ReviewAttemptId(attempt.clone());
        schedule = Some(review_schedule(previous.as_ref(), quality, easy, at, &id));
    }
    let assessed = db
        .prepare_cached(
            "SELECT package_id,target_id,capability,assessed FROM review_observations
             WHERE attempt_id=?1 AND assessed IS NOT NULL ORDER BY row_id",
        )?
        .query_map([&attempt], |r| {
            Ok(Assessed {
                key: KnowledgeKey {
                    package_id: r.get(0)?,
                    target_id: r.get(1)?,
                    capability: r.get(2)?,
                },
                assessed: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(Decided {
        attempt,
        answer: Answer { encounter, at, card, assessed },
        schedule,
    }))
}

/// The order all devices agree on: the time of the tap, or of the answer where an earlier version
/// only counted its changes.
fn order(clock: i64, now: i64) -> i64 {
    clock.max(now.clamp(0, LAST_SECOND) * 1_000_000)
}

/// Records an answer of this device's own branch. A correction keeps the place of its answer.
pub(crate) fn record(
    db: &Connection,
    command: &ReviewCommand,
    command_id: &str,
    now: i64,
    decided: &Decided,
) -> Result<(), StorageError> {
    if !matches!(command, ReviewCommand::Undo { .. }) {
        let clock: i64 = db.query_row(
            "SELECT clock FROM device_journal WHERE kind='review' AND command_id=?1",
            [command_id],
            |r| r.get(0),
        )?;
        write(db, &decided.attempt, order(clock, now), &decided.answer, decided.schedule.as_ref(), None)?;
        mark(db)?;
    }
    settle(db, &decided.answer)
}

fn write(
    db: &Connection,
    id: &str,
    clock: i64,
    answer: &Answer,
    schedule: Option<&ReviewSchedule>,
    active: Option<bool>,
) -> Result<(), StorageError> {
    let (material, probe) = answer.card.as_ref().map(|(material, probe)| (material, probe)).unzip();
    db.execute(
        "INSERT INTO review_answers(answer,clock,at,material_id,probe_id,schedule,active) VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(answer) DO UPDATE SET material_id=excluded.material_id,probe_id=excluded.probe_id,
            schedule=excluded.schedule,active=excluded.active",
        params![id, clock, answer.at, material, probe, schedule.map(serde_json::to_string).transpose()?, active],
    )?;
    Ok(())
}

/// Counts an answer of another device's branch of a session. The branch stays apart: only what
/// was answered counts, not the state of the session.
pub(crate) fn elsewhere(
    db: &Connection,
    entry: &JournalEntry,
    branch: &str,
) -> Result<(), StorageError> {
    let Some(answer) = entry
        .payload
        .get("answer")
        .and_then(|value| serde_json::from_value::<Answer>(value.clone()).ok())
    else {
        return Ok(());
    };
    let id = format!("{branch}:{}", answer.encounter);
    if entry.payload["command"]["kind"] == "undo" {
        db.execute("UPDATE review_answers SET active=0 WHERE answer=?1", [&id])?;
    } else {
        let schedule: Option<ReviewSchedule> =
            serde_json::from_value(entry.payload["schedule"].clone()).unwrap_or_default();
        let now = entry.payload["now"].as_i64().unwrap_or_default();
        write(db, &id, order(entry.clock, now), &answer, schedule.as_ref(), Some(true))?;
        db.execute("DELETE FROM review_elsewhere WHERE answer=?1", [&id])?;
        for Assessed { key, assessed } in &answer.assessed {
            db.execute(
                "INSERT OR REPLACE INTO review_elsewhere(answer,package_id,target_id,capability,assessed)
                 VALUES(?1,?2,?3,?4,?5)",
                params![id, key.package_id, key.target_id, key.capability, assessed],
            )?;
        }
    }
    settle(db, &answer)?;
    db.execute("UPDATE knowledge_revision SET revision=revision+1 WHERE id=1", [])?;
    Ok(())
}

/// Gives the card the date its latest answer decided. A date no recorded answer decided, from an
/// earlier version, stays unless a later answer is known.
fn settle(db: &Connection, answer: &Answer) -> Result<(), StorageError> {
    let Some((material, probe)) = &answer.card else {
        return Ok(());
    };
    let latest: Option<(String, i64)> = db
        .query_row(
            "SELECT w.schedule,w.at FROM review_answers w LEFT JOIN review_attempts a ON a.id=w.answer
             WHERE w.material_id=?1 AND w.probe_id=?2 AND w.schedule IS NOT NULL
               AND coalesce(w.active,a.active,1)=1
             ORDER BY w.at DESC,w.clock DESC,w.schedule DESC LIMIT 1",
            params![material, probe],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((latest, at)) = latest else {
        return Ok(());
    };
    let current: Option<String> = db
        .query_row(
            "SELECT document FROM review_schedules WHERE material_id=?1 AND probe_id=?2",
            params![material, probe],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(current) = current {
        if current == latest {
            return Ok(());
        }
        let current: ReviewSchedule = serde_json::from_str(&current)?;
        let recorded: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM review_answers WHERE answer=?1 AND schedule IS NOT NULL)",
            [current.owner_attempt.as_ref().map(|owner| &owner.0)],
            |r| r.get(0),
        )?;
        if !recorded && current.due_at - i64::from(current.interval_seconds) > at {
            return Ok(());
        }
    }
    db.execute(
        "INSERT INTO review_schedules VALUES(?1,?2,?3)
         ON CONFLICT(material_id,probe_id) DO UPDATE SET document=excluded.document",
        params![material, probe, latest],
    )?;
    Ok(())
}
