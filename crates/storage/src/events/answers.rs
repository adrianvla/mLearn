//! Each answer given in mLearn as it counts now, for Review and Progress. Answers copied from
//! another program are left out.
use super::{Names, read, views};
use crate::{ProfileStore, StorageError};
use mlearn_core::{
    LastAnswer,
    history::{
        Answer, Event, EventId, Got, Judge, KnowledgeState, LinkEnd, Origin, Record, Settled,
        settled,
    },
};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) fn create(db: &Connection) -> Result<(), StorageError> {
    Ok(db.execute_batch(
        "CREATE TABLE IF NOT EXISTS answered(
            id TEXT PRIMARY KEY NOT NULL, t INTEGER NOT NULL, at INTEGER NOT NULL,
            place TEXT NOT NULL, session TEXT, item TEXT, question TEXT, quality INTEGER,
            checked INTEGER NOT NULL) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS answered_card ON answered(item,question,at);
         CREATE INDEX IF NOT EXISTS answered_t ON answered(t,id);
         CREATE TABLE IF NOT EXISTS result(
            id TEXT NOT NULL, link TEXT NOT NULL, got TEXT NOT NULL, right INTEGER,
            PRIMARY KEY(id,link)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS result_link ON result(link);
         CREATE TABLE IF NOT EXISTS copied(
            item TEXT NOT NULL, t INTEGER NOT NULL, id TEXT NOT NULL UNIQUE,
            PRIMARY KEY(item,t,id)) WITHOUT ROWID;",
    )?)
}

impl ProfileStore {
    /// The newest answer that proves whether a link is managed: given here, without help, and as
    /// it counts now. What the learner said themself stands in its place if that is newer.
    pub fn last_answer(&self, link: &LinkEnd) -> Result<Option<LastAnswer>, StorageError> {
        let mut newest = self.connection.prepare_cached(
            "SELECT a.t,r.right FROM result r JOIN answered a ON a.id=r.id
             WHERE r.link=?1 AND r.right IS NOT NULL ORDER BY a.t DESC,a.id DESC LIMIT 1",
        )?;
        let read = |row: &rusqlite::Row<'_>| {
            Ok(LastAnswer {
                at: row.get::<_, i64>(0)? * 1_000,
                right: row.get(1)?,
                said: false,
            })
        };
        let name = self.names.links.same(link).to_string();
        let answer = newest.query_row([name], read).optional()?;
        let said = views::standing(&self.connection, &self.names, link)?.said;
        let said = said.map(|mark| LastAnswer {
            at: mark.at,
            right: mark.state == KnowledgeState::Known,
            said: true,
        });
        Ok(answer.into_iter().chain(said).max_by_key(|last| last.at))
    }
}

/// The weakest part decides: 0 missed, 1 nearly, 2 right, 3 right and easy.
fn quality(settled: &Settled) -> Option<u8> {
    let rank = |part: &mlearn_core::history::PartNow| match part.got {
        Got::Wrong => Some(0),
        Got::Shaky | Got::Part => Some(1),
        Got::Right => {
            let easy = part.raw.as_ref().and_then(|raw| raw["easy"].as_bool());
            Some(if easy == Some(true) { 3 } else { 2 })
        }
        Got::Skip | Got::Unjudged => None,
    };
    settled.parts.iter().filter_map(rank).min()
}

/// What each part of an answer counts as now, and what was sent for it. Nothing for an answer
/// that was taken back.
pub(crate) fn given(
    db: &Connection,
    names: &Names,
    id: &EventId,
) -> Result<Vec<(Got, Option<serde_json::Value>)>, StorageError> {
    let Some(event) = read(db, id)? else {
        return Ok(Vec::new());
    };
    let mut records = views::changes(db, id)?;
    records.push(Record {
        id: id.clone(),
        event,
    });
    let parts = settled(id, &names.links, &records).map_or_else(Vec::new, |settled| settled.parts);
    Ok(parts.into_iter().map(|part| (part.got, part.raw)).collect())
}

fn write(db: &Connection, names: &Names, id: &EventId) -> Result<(), StorageError> {
    let Some(event) = read(db, id)? else {
        return Ok(());
    };
    // An answer from another program gives no progress here. Its card lists it.
    if let Event::Answer(Answer {
        origin: Origin::Import(import),
        item: Some(card),
        ..
    }) = &event
    {
        db.prepare_cached("INSERT INTO copied VALUES(?1,?2,?3)")?
            .execute(params![card.item, import.t, id.as_str()])?;
    }
    let Some(t) = event.stamp().map(|stamp| stamp.t) else {
        return Ok(());
    };
    let mut records = views::changes(db, id)?;
    records.push(Record {
        id: id.clone(),
        event,
    });
    let Some(settled) = settled(id, &names.links, &records) else {
        return Ok(());
    };
    let Some(Record {
        event: event @ Event::Answer(answer),
        ..
    }) = records.last()
    else {
        return Ok(());
    };
    let card = answer.item.as_ref();
    db.prepare_cached("INSERT INTO answered VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?
        .execute(params![
            id.as_str(),
            t.div_euclid(1000),
            event.moment(|_| true),
            answer.at,
            answer.session,
            card.map(|card| &card.item),
            card.map(|card| &card.question),
            quality(&settled),
            settled.parts.iter().any(|part| part.judge == Judge::Check),
        ])?;
    let mut statement = db.prepare_cached("INSERT INTO result VALUES(?1,?2,?3,?4)")?;
    for (link, result) in &settled.links {
        let got = serde_json::to_value(result.got)?;
        statement.execute(params![
            id.as_str(),
            link.to_string(),
            got.as_str(),
            result.right
        ])?;
    }
    Ok(())
}

/// After an answer was saved, changed or erased.
pub(super) fn refresh(db: &Connection, names: &Names, id: &EventId) -> Result<(), StorageError> {
    for table in ["result", "answered", "copied"] {
        db.prepare_cached(&format!("DELETE FROM {table} WHERE id=?1"))?
            .execute([id.as_str()])?;
    }
    write(db, names, id)
}

pub(super) fn rebuild(
    db: &Connection,
    names: &Names,
    answers: &[EventId],
) -> Result<(), StorageError> {
    db.execute_batch("DELETE FROM result; DELETE FROM answered; DELETE FROM copied;")?;
    answers.iter().try_for_each(|id| write(db, names, id))
}
