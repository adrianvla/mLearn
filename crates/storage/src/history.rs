//! Version 29. Keep an attempt's complete set of attributed outcomes together:
//! a scope matching two of them must still count only one physical answer.
use crate::StorageError;
use rusqlite::Connection;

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
