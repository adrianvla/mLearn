use crate::{
    ProfileStore, StorageError, history_archive, history_replay, material_validation::bounded,
};
use rusqlite::{Connection, TransactionBehavior};

const DAY: i64 = 86400;
const DETAIL: i64 = 90 * DAY;

// Revisit previously compacted days as they age. Only combine rows with an
// identical attribution signature, and never materialize empty periods.
fn coarsen(db: &Connection, cutoff: i64) -> Result<(), StorageError> {
    let before = (cutoff - DETAIL).div_euclid(DAY);
    let monday = before - (before + 3).rem_euclid(7);
    db.execute(
        "INSERT INTO history_review
        SELECT bucket-((bucket+3)%7),7,package_id,revision,material,direction,contract,
          probe,purpose,conditions,outcomes,sum(attempts),min(anchor)
        FROM history_review WHERE days=1 AND bucket<?1 GROUP BY 1,3,4,5,6,7,8,9,10,11
        ON CONFLICT DO UPDATE SET attempts=attempts+excluded.attempts",
        [monday],
    )?;
    db.execute(
        "DELETE FROM history_review WHERE days=1 AND bucket<?1",
        [monday],
    )?;
    db.execute(
        "INSERT INTO history_activity
        SELECT bucket-((bucket+3)%7),7,package_id,kind,sum(quantity)
        FROM history_activity WHERE days=1 AND bucket<?1 GROUP BY 1,3,4
        ON CONFLICT DO UPDATE SET quantity=quantity+excluded.quantity",
        [monday],
    )?;
    db.execute(
        "DELETE FROM history_activity WHERE days=1 AND bucket<?1",
        [monday],
    )?;
    Ok(())
}

fn cohort(db: &Connection, cutoff: i64) -> Result<usize, StorageError> {
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS history_batch(id TEXT PRIMARY KEY);
         CREATE TEMP TABLE IF NOT EXISTS history_generations(id TEXT PRIMARY KEY);
         DELETE FROM history_batch; DELETE FROM history_generations;",
    )?;
    // Keep assessment scoring inputs, unresolved disclosures and resumable
    // work. An exposed but untested answer can still affect future admission.
    let sessions = db.execute(
        "WITH eligible AS MATERIALIZED (
           SELECT h.id,h.closed FROM history_sessions h
           JOIN review_sessions s ON s.id=h.id
           WHERE h.archived=0 AND h.closed<?1 AND s.suspended IS NULL
           AND json_extract(s.projection,'$.state') IN ('complete','stopped')
           AND NOT EXISTS(SELECT 1 FROM assessment_runs WHERE session_id=h.id)
           AND NOT EXISTS(SELECT 1 FROM review_attempts a WHERE a.session_id=h.id AND a.created_at>=?1)
           AND NOT EXISTS(
             SELECT 1 FROM review_encounters e WHERE e.session_id=h.id AND NOT EXISTS(
               SELECT 1 FROM review_attempts a WHERE a.encounter_id=e.id AND a.active=1
               AND (json_extract(a.response,'$.captureId') IS NOT NULL OR EXISTS(
                 SELECT 1 FROM json_each(a.response,'$.grades') g WHERE json_extract(g.value,'$.quality') IS NOT NULL))))
           ORDER BY h.closed,h.id LIMIT 512)
         INSERT INTO history_batch SELECT id FROM eligible WHERE strftime('%Y-%m',closed,'unixepoch')
           =(SELECT strftime('%Y-%m',min(closed),'unixepoch') FROM eligible)",[cutoff])?;
    if sessions != 0 {
        return Ok(sessions);
    }
    Ok(db.execute(
        "WITH eligible AS MATERIALIZED (
           SELECT g.id,max(json_extract(t.data,'$.atMs'))/1000 AS last_at
           FROM conversation_generations g JOIN conversation_traces t ON t.generation_id=g.id
           WHERE g.active=0 GROUP BY g.id HAVING last_at<?1
           ORDER BY last_at,g.id LIMIT 2048)
         INSERT INTO history_generations SELECT id FROM eligible WHERE strftime('%Y-%m',last_at,'unixepoch')
           =(SELECT strftime('%Y-%m',min(last_at),'unixepoch') FROM eligible)", [cutoff])?)
}

fn transfer(db: &Connection, cutoff: i64) -> Result<(), StorageError> {
    let previous = db.query_row("SELECT coalesce(max(id),0) FROM history_blocks", [], |r| {
        r.get(0)
    })?;
    history_archive::stage(db)?;
    history_replay::verify(db, previous)?;
    for sql in [
        include_str!("history_review.sql"),
        include_str!("history_activity.sql"),
        include_str!("history_traces.sql"),
    ] {
        db.execute(sql, [cutoff - DETAIL])?;
    }
    db.execute_batch(
        "INSERT INTO history_latest
         SELECT o.package_id,o.target_id,o.capability,a.sequence,a.id,o.assessed
         FROM review_attempts a JOIN review_observations o ON o.attempt_id=a.id
         WHERE a.session_id IN history_batch AND a.active=1 AND o.assessed IS NOT NULL
         ON CONFLICT DO UPDATE SET sequence=excluded.sequence,attempt=excluded.attempt,assessed=excluded.assessed
            WHERE (coalesce((SELECT clock FROM review_answers WHERE answer=excluded.attempt),0),excluded.sequence)
                >(coalesce((SELECT clock FROM review_answers WHERE answer=history_latest.attempt),0),history_latest.sequence);
         DELETE FROM review_observations WHERE attempt_id IN
            (SELECT id FROM review_attempts WHERE session_id IN history_batch);
         DELETE FROM review_attempts WHERE session_id IN history_batch;
         DELETE FROM review_disclosures WHERE encounter_id IN
            (SELECT id FROM review_encounters WHERE session_id IN history_batch);
         DELETE FROM review_captures WHERE encounter_id IN
            (SELECT id FROM review_encounters WHERE session_id IN history_batch);
         DELETE FROM review_encounters WHERE session_id IN history_batch;
         DELETE FROM review_receipts WHERE session_id IN history_batch;
         DELETE FROM review_work WHERE session_id IN history_batch;
         DELETE FROM review_collection_scopes WHERE session_id IN history_batch;
         DELETE FROM review_sessions WHERE id IN history_batch;
         UPDATE history_sessions SET archived=1 WHERE id IN history_batch;
         DELETE FROM conversation_traces WHERE generation_id IN history_generations;")?;
    Ok(())
}

impl ProfileStore {
    /// One atomic, resumable interval per call. The caller may yield between
    /// intervals. Retry with the same command id, including after process loss.
    pub fn compact_history(
        &mut self,
        id: &str,
        explicit: bool,
        now: i64,
    ) -> Result<mlearn_core::HistoryMaintenance, StorageError> {
        use mlearn_core::HistoryMaintenance;
        bounded(id, 128)?;
        let cutoff = now
            .checked_sub(DETAIL)
            .filter(|_| now >= 0)
            .ok_or_else(|| StorageError::Invalid("Invalid retention time".into()))?;
        let scheduled = explicit
            || self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM history_commands WHERE id=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            )?
            || self.storage_usage(0)?.iter().any(|row| row.over_budget);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO history_commands(id,cutoff,finished,explicit) VALUES(?1,?2,?3,?4)",
            (id, cutoff, !scheduled,explicit),
        )?;
        let (cutoff, mut finished, mut intervals): (i64, bool, u32) = tx.query_row(
            "SELECT cutoff,finished,intervals FROM history_commands WHERE id=?1 AND explicit=?2",
            (id, explicit),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if !finished {
            finished = cohort(&tx, cutoff)? == 0;
            if finished {
                coarsen(&tx, cutoff)?;
            } else {
                transfer(&tx, cutoff)?;
                intervals = intervals
                    .checked_add(1)
                    .ok_or_else(|| StorageError::Invalid("Interval count overflow".into()))?;
            }
            tx.execute(
                "UPDATE history_commands SET finished=?2,intervals=?3 WHERE id=?1",
                (id, finished, intervals),
            )?;
        }
        tx.commit()?;
        Ok(HistoryMaintenance {
            command_id: id.into(),
            finished,
            intervals,
        })
    }
}
