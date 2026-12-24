//! Each answer given in mLearn as it counts now, and what follows from it: when a card is due,
//! how likely it is still known, and Progress. Answers copied from another program are left out.
use super::{Names, read, views};
use crate::StorageError;
use mlearn_core::history::{Answer, Event, EventId, Got, Judge, Origin, Record, Settled, settled};
use mlearn_core::{AttemptQuality, ReviewSchedule, review_schedule};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

/// A learning item and one of its questions.
type Card = (String, String);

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
            PRIMARY KEY(item,t,id)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS review_schedules(
            material_id TEXT NOT NULL,probe_id TEXT NOT NULL,document TEXT NOT NULL,
            PRIMARY KEY(material_id,probe_id));",
    )?)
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

fn write(db: &Connection, names: &Names, id: &EventId) -> Result<Option<Card>, StorageError> {
    let Some(event) = read(db, id)? else {
        return Ok(None);
    };
    // An answer from another program gives no date and no progress here. Its card lists it.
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
        return Ok(None);
    };
    let mut records = views::changes(db, id)?;
    records.push(Record {
        id: id.clone(),
        event,
    });
    let Some(settled) = settled(id, &names.links, &records) else {
        return Ok(None);
    };
    let Some(Record {
        event: event @ Event::Answer(answer),
        ..
    }) = records.last()
    else {
        return Ok(None);
    };
    let card = answer.item.as_ref();
    let card = card.map(|card| (card.item.clone(), card.question.clone()));
    db.prepare_cached("INSERT INTO answered VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?
        .execute(params![
            id.as_str(),
            t.div_euclid(1000),
            event.moment(|_| true),
            answer.at,
            answer.session,
            card.as_ref().map(|(item, _)| item),
            card.as_ref().map(|(_, question)| question),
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
    Ok(card)
}

fn date(db: &Connection, (item, question): &Card) -> Result<(), StorageError> {
    let mut schedule: Option<ReviewSchedule> = None;
    let mut statement = db.prepare_cached(
        "SELECT t,quality FROM answered WHERE item=?1 AND question=?2 AND place='review'
           AND quality IS NOT NULL ORDER BY at,id",
    )?;
    let mut rows = statement.query([item, question])?;
    while let Some(row) = rows.next()? {
        let quality = match row.get(1)? {
            0 => AttemptQuality::Missed,
            1 => AttemptQuality::Struggled,
            _ => AttemptQuality::Fluent,
        };
        let easy = row.get::<_, u8>(1)? == 3;
        schedule = Some(review_schedule(
            schedule.as_ref(),
            quality,
            easy,
            row.get(0)?,
        ));
    }
    match schedule {
        Some(schedule) => db
            .prepare_cached("INSERT OR REPLACE INTO review_schedules VALUES(?1,?2,?3)")?
            .execute(params![item, question, serde_json::to_string(&schedule)?])?,
        None => db
            .prepare_cached("DELETE FROM review_schedules WHERE material_id=?1 AND probe_id=?2")?
            .execute([item, question])?,
    };
    Ok(())
}

/// After an answer was saved, changed or erased.
pub(super) fn refresh(db: &Connection, names: &Names, id: &EventId) -> Result<(), StorageError> {
    let before: Option<(Option<String>, Option<String>)> = db
        .prepare_cached("SELECT item,question FROM answered WHERE id=?1")?
        .query_row([id.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let mut cards: BTreeSet<Card> = BTreeSet::new();
    if let Some((Some(item), Some(question))) = before {
        cards.insert((item, question));
    }
    for table in ["result", "answered", "copied"] {
        db.prepare_cached(&format!("DELETE FROM {table} WHERE id=?1"))?
            .execute([id.as_str()])?;
    }
    cards.extend(write(db, names, id)?);
    cards.iter().try_for_each(|card| date(db, card))
}

pub(super) fn rebuild(
    db: &Connection,
    names: &Names,
    answers: &[EventId],
) -> Result<(), StorageError> {
    db.execute_batch("DELETE FROM result; DELETE FROM answered; DELETE FROM copied; DELETE FROM review_schedules;")?;
    let mut cards = BTreeSet::new();
    for id in answers {
        cards.extend(write(db, names, id)?);
    }
    cards.iter().try_for_each(|card| date(db, card))
}
