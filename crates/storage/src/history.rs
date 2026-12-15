//! Version 29. Keep an attempt's complete set of attributed outcomes together:
//! a scope matching two of them must still count only one physical answer.
use crate::StorageError;
use rusqlite::Connection;

pub(crate) fn migrate(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS history_review(
            bucket INTEGER NOT NULL, days INTEGER NOT NULL,
            package_id TEXT NOT NULL,revision TEXT NOT NULL,material TEXT NOT NULL,
            direction TEXT NOT NULL,contract INTEGER NOT NULL,probe TEXT NOT NULL,
            purpose TEXT NOT NULL,conditions TEXT NOT NULL,outcomes TEXT NOT NULL,
            attempts INTEGER NOT NULL,anchor INTEGER NOT NULL,
            PRIMARY KEY(bucket,days,package_id,revision,material,direction,contract,
                        probe,purpose,conditions,outcomes)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS history_activity(
            bucket INTEGER NOT NULL,days INTEGER NOT NULL,package_id TEXT NOT NULL,
            kind TEXT NOT NULL,quantity INTEGER NOT NULL,
            PRIMARY KEY(bucket,days,package_id,kind)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS history_blocks(
            id INTEGER PRIMARY KEY,month TEXT NOT NULL,first_sequence INTEGER NOT NULL UNIQUE,
            digest BLOB NOT NULL,payload BLOB NOT NULL CHECK(length(payload)<=8388608));
         CREATE TABLE IF NOT EXISTS history_replay(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,capability TEXT NOT NULL,
            revision TEXT NOT NULL,direction TEXT NOT NULL,contract INTEGER NOT NULL,
            sequence INTEGER NOT NULL,row_id TEXT NOT NULL,at INTEGER NOT NULL,
            fluent INTEGER NOT NULL,validated INTEGER NOT NULL,
            block INTEGER NOT NULL REFERENCES history_blocks(id),
            PRIMARY KEY(package_id,target_id,capability,revision,direction,contract,sequence,row_id)
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS history_block_rows ON history_replay(block);
         CREATE TABLE IF NOT EXISTS history_latest(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,capability TEXT NOT NULL,
            sequence INTEGER NOT NULL,attempt TEXT NOT NULL,assessed INTEGER NOT NULL,
            PRIMARY KEY(package_id,target_id,capability)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS history_sessions(
            id TEXT PRIMARY KEY,closed INTEGER NOT NULL,archived INTEGER NOT NULL DEFAULT 0);
         CREATE INDEX IF NOT EXISTS history_closed ON history_sessions(archived,closed);
         CREATE TABLE IF NOT EXISTS history_commands(
            id TEXT PRIMARY KEY,cutoff INTEGER NOT NULL,finished INTEGER NOT NULL DEFAULT 0,
            intervals INTEGER NOT NULL DEFAULT 0,explicit INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS history_receipt_session ON review_receipts(session_id);
         CREATE INDEX IF NOT EXISTS history_attempt_time ON review_attempts(created_at);
         CREATE INDEX IF NOT EXISTS history_last_touch ON review_sessions(touched);
         INSERT OR IGNORE INTO history_sessions(id,closed)
            SELECT s.id,coalesce((SELECT max(created_at) FROM review_attempts a
                WHERE a.session_id=s.id),unixepoch())
            FROM review_sessions s WHERE json_extract(s.projection,'$.state') IN ('complete','stopped');
         CREATE VIEW IF NOT EXISTS history_live AS
            SELECT a.sequence,a.created_at,a.id,a.session_id,a.active,
                json_extract(w.admission,'$.packageId') AS package_id,
                json_extract(w.admission,'$.packageRevision') AS revision,
                coalesce(json_extract(w.admission,'$.materialId'),'') AS material,
                json_extract(w.admission,'$.probe.direction') AS direction,
                json_extract(w.admission,'$.probe.contractVersion') AS contract,
                json_extract(w.admission,'$.probe.id') AS probe,
                json_extract(s.projection,'$.mode.kind') AS purpose,a.conditions,
                (SELECT json_group_array(json_array(o.target_id,o.capability,o.assessed,
                    json_extract(o.grade,'$.quality'),json_extract(o.grade,'$.method'),
                    json_extract(o.grade,'$.easy'),coalesce(json_type(a.response,'$.captureId')='text',0))
                    ORDER BY o.row_id) FROM review_observations o
                    WHERE o.attempt_id=a.id) AS outcomes
            FROM review_attempts a JOIN review_sessions s ON s.id=a.session_id
            JOIN review_encounters e ON e.id=a.encounter_id
            JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id;",
    )?;
    Ok(())
}

pub(crate) fn track(
    db: &Connection,
    session: &mlearn_core::ReviewSession,
    now: i64,
) -> Result<(), StorageError> {
    use mlearn_core::ReviewSessionState::*;
    match session.state {
        Complete | Stopped => {
            db.execute(
                "INSERT INTO history_sessions(id,closed) VALUES(?1,?2)
                ON CONFLICT(id) DO UPDATE SET closed=max(closed,excluded.closed)",
                (&session.id.0, now),
            )?;
        }
        Active | Paused | Unavailable => {
            db.execute(
                "DELETE FROM history_sessions WHERE id=?1 AND archived=0",
                [&session.id.0],
            )?;
        }
    }
    Ok(())
}
