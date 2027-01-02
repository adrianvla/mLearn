//! Each answer as it counts now, for Review and Progress. Answers copied from another program are
//! among them, because the brain learns from them too.
use super::{Names, read, views};
use crate::{ProfileStore, StorageError};
use mlearn_core::{
    ChanceBasis, LastAnswer,
    history::{
        Answer, Event, EventId, Finding, Got, Judge, KnowledgeState, LinkEnd, Origin, PartNow,
        Record, Settled, Statement, Way, settled,
    },
};
use rusqlite::{Connection, params};

pub(super) fn create(db: &Connection) -> Result<(), StorageError> {
    Ok(db.execute_batch(
        "CREATE TABLE IF NOT EXISTS answered(
            id TEXT PRIMARY KEY NOT NULL, t INTEGER NOT NULL, at INTEGER NOT NULL,
            environment TEXT NOT NULL, session TEXT, item TEXT, question TEXT, quality INTEGER,
            checked INTEGER NOT NULL, package TEXT, about TEXT) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS answered_card ON answered(item,question,at);
         CREATE INDEX IF NOT EXISTS answered_at ON answered(at,id);
         CREATE TABLE IF NOT EXISTS result(
            id TEXT NOT NULL, link TEXT NOT NULL, got TEXT NOT NULL, right INTEGER,
            proof INTEGER, helped INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(id,link)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS result_link ON result(link);
         CREATE TABLE IF NOT EXISTS copied(
            item TEXT NOT NULL, t INTEGER NOT NULL, id TEXT NOT NULL UNIQUE,
            PRIMARY KEY(item,t,id)) WITHOUT ROWID;",
    )?)
}

impl ProfileStore {
    /// What a chance about a link rests on, and the newest answer that proves whether it is managed:
    /// without help and not soon after its solution was shown, as it counts now. What
    /// the learner said themself stands in its place if that is newer.
    pub fn grounds(
        &self,
        link: &LinkEnd,
    ) -> Result<(ChanceBasis, Option<LastAnswer>), StorageError> {
        let (db, names) = (&self.connection, &self.names);
        let link = names.links.same(link);
        let records = views::about_link(db, names, link)?;
        let told = views::told(link, &names.links, &records);
        let is_worked_out = |finding: &Finding| match finding {
            Finding::Result { outcomes, .. } => {
                let mut ways = outcomes.iter().map(|outcome| outcome.way);
                ways.all(|way| way == Some(Way::WorkedOut))
            }
            Finding::Joint(outcome) => outcome.way == Some(Way::WorkedOut),
            Finding::Given | Finding::Said(_) => false,
        };
        let is_answer = |statement: &&Statement| !matches!(statement.finding, Finding::Said(_));
        let mut answers = told.iter().filter(is_answer).peekable();
        let mut asked = db.prepare_cached("SELECT EXISTS(SELECT 1 FROM result WHERE link=?1)")?;
        let unproven = if answers.peek().is_some() && answers.all(|one| is_worked_out(&one.finding))
        {
            ChanceBasis::WorkedOut
        } else if asked.query_row([link.to_string()], |row| row.get(0))? {
            ChanceBasis::Unproven
        } else {
            ChanceBasis::Usual
        };
        let proving = views::proving(told, &records);
        // The state goes by this order too. The clocks of two devices can say another.
        let answer = proving.iter().rev().find_map(|statement| {
            let Finding::Result {
                clear: Some((_, got)),
                ..
            } = &statement.finding
            else {
                return None;
            };
            let record = records.iter().find(|record| record.id == statement.id)?;
            let last = LastAnswer {
                at: views::time(&record.event)?,
                got: *got,
                said: false,
            };
            Some((statement.at, last))
        });
        let basis = if answer.is_some() {
            ChanceBasis::Answers
        } else {
            unproven
        };
        let said = views::standing(db, names, link)?.said;
        let said = said.map(|mark| {
            let got = if mark.state == KnowledgeState::Known {
                Got::Right
            } else {
                Got::Wrong
            };
            let last = LastAnswer {
                at: mark.at,
                got,
                said: true,
            };
            (mark.at, last)
        });
        let last = answer.into_iter().chain(said).max_by_key(|(at, _)| *at);
        Ok((basis, last.map(|(_, last)| last)))
    }
}

/// Whether the learner called a right answer easy. Only the grade that was sent says so.
pub(crate) fn is_easy(part: &PartNow) -> bool {
    let easy = part.raw.as_ref().and_then(|raw| raw["easy"].as_bool());
    part.got == Got::Right && easy == Some(true)
}

/// The weakest part decides: 0 missed, 1 nearly, 2 right, 3 right and easy.
fn quality(settled: &Settled) -> Option<u8> {
    let rank = |part: &PartNow| match part.got {
        Got::Wrong => Some(0),
        Got::Shaky | Got::Part => Some(1),
        Got::Right => Some(if is_easy(part) { 3 } else { 2 }),
        Got::Skip | Got::Unjudged => None,
    };
    settled.parts.iter().filter_map(rank).min()
}

/// The parts of an answer as they count now. None for an answer that was taken back.
pub(crate) fn given(
    db: &Connection,
    names: &Names,
    id: &EventId,
) -> Result<Vec<PartNow>, StorageError> {
    let Some(event) = read(db, id)? else {
        return Ok(Vec::new());
    };
    let mut records = views::changes(db, id)?;
    records.push(Record {
        id: id.clone(),
        event,
    });
    let settled = settled(id, &names.links, &records);
    Ok(settled.map_or_else(Vec::new, |settled| settled.parts))
}

fn write(db: &Connection, names: &Names, id: &EventId) -> Result<(), StorageError> {
    let Some(event) = read(db, id)? else {
        return Ok(());
    };
    if let Event::Answer(Answer {
        origin: Origin::Import(import),
        item: Some(card),
        ..
    }) = &event
    {
        db.prepare_cached("INSERT INTO copied VALUES(?1,?2,?3)")?
            .execute(params![card.item, import.t, id.as_str()])?;
    }
    let Some(t) = views::time(&event) else {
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
    let is_copied = matches!(answer.origin, Origin::Import(_));
    // A copied review that says nothing, because its deck was left out, is only listed at its card.
    if is_copied && settled.parts.iter().all(|part| part.got == Got::Unjudged) {
        return Ok(());
    }
    let card = answer.item.as_ref();
    let environment = serde_json::to_value(&answer.environment)?;
    db.prepare_cached("INSERT INTO answered VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)")?
        .execute(params![
            id.as_str(),
            t.div_euclid(1000),
            event.moment(|_| true),
            environment.as_str(),
            answer.session,
            card.map(|card| &card.item),
            card.map(|card| &card.question),
            quality(&settled),
            settled.parts.iter().any(|part| part.judge == Judge::Check),
            answer.about.as_ref().and(answer.rel.keys().next()),
            answer.about.as_ref().map(ToString::to_string),
        ])?;
    let mut statement =
        db.prepare_cached("INSERT INTO result(id,link,got,right) VALUES(?1,?2,?3,?4)")?;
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
    crate::candidates::answer_changed(db, id.as_str(), || {
        for table in ["result", "answered", "copied"] {
            db.prepare_cached(&format!("DELETE FROM {table} WHERE id=?1"))?
                .execute([id.as_str()])?;
        }
        write(db, names, id)
    })
}

pub(super) fn rebuild(
    db: &Connection,
    names: &Names,
    answers: &[EventId],
) -> Result<(), StorageError> {
    db.execute_batch("DELETE FROM result; DELETE FROM answered; DELETE FROM copied;")?;
    answers.iter().try_for_each(|id| write(db, names, id))
}
