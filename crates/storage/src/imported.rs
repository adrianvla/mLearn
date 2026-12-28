//! Reviews copied from another program. Each is one answer in the history, named by its record
//! there, so that importing it again or on another device adds nothing.
use crate::{
    ProfileStore, StorageError,
    events::{self, Names},
};
use mlearn_core::{
    ImportedReview, MaterialId,
    history::{Answer, Event, EventId, Got, Origin, Understood},
};
use rusqlite::{Connection, TransactionBehavior};
use std::collections::BTreeSet;

/// Where these answers were given.
pub const OUTSIDE: &str = "anki";
const KEY: char = '/';

/// The name of one review: the note it belongs to and its number in the review log.
#[must_use]
pub fn review_key(origin: &str, review: &str) -> String {
    format!("{origin}{KEY}{review}")
}

fn read(answer: &Answer) -> Option<(String, String, ImportedReview)> {
    let Origin::Import(import) = &answer.origin else {
        return None;
    };
    let (origin, review) = import.key.rsplit_once(KEY)?;
    let raw = answer.parts.first()?.raw.as_ref()?;
    Some((
        origin.into(),
        review.into(),
        ImportedReview {
            answered_at_ms: import.t,
            rating: u8::try_from(raw["rating"].as_u64()?).ok()?,
            interval_days: raw["days"].as_i64()?,
            duration_ms: answer.ms.as_ref().map_or(0, |ms| ms.answered),
            card: raw["card"].as_i64(),
            front: answer.aid.is_some().then(|| answer.cue.clone()),
        },
    ))
}

/// The copied reviews of an item, oldest first: origin, name of the review, review.
pub(crate) fn of_item(
    db: &Connection,
    item: &MaterialId,
) -> Result<Vec<(String, String, ImportedReview)>, StorageError> {
    let mut statement = db.prepare_cached(
        "SELECT e.body FROM copied c JOIN event e ON e.id=c.id WHERE c.item=?1 ORDER BY c.t,c.id",
    )?;
    let bodies = statement
        .query_map([item.0.as_str()], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let answers = bodies.iter().filter_map(|body| match Event::parse(body) {
        Ok(Event::Answer(answer)) => read(&answer),
        _ => None,
    });
    Ok(answers.collect())
}

/// The copied reviews of an item as one setup understands them.
#[derive(Clone)]
pub struct Reading {
    pub item: MaterialId,
    pub read: Understood,
    pub answers: Vec<Answer>,
    /// What the links mean that the answers name.
    pub meant: Vec<Event>,
}

fn save(
    tx: &Connection,
    names: &Names,
    answers: Vec<Answer>,
    meant: &[Event],
) -> Result<u32, StorageError> {
    let (mut added, mut changed) = (0, false);
    for answer in answers {
        let Origin::Import(import) = &answer.origin else {
            return Err(StorageError::Invalid(
                "Only copied answers are imported".into(),
            ));
        };
        let id = EventId::of("import", &[&import.key]);
        let known = events::read(tx, &id)?;
        // Of the same reading, what is here stays.
        if known.is_some() && events::understood(known.as_ref()) >= import.read.as_ref() {
            continue;
        }
        let text = Event::Answer(answer).to_text()?;
        let saved = events::insert(tx, names, &id, &text, None)?;
        changed |= saved;
        added += u32::from(saved && known.is_none());
    }
    if changed {
        events::explain(tx, names, meant)?;
    }
    Ok(added)
}

/// The copied answers of an item that a newer reading leaves out, without their worth. The reviews
/// stay in the history with their rating, and prove nothing.
fn left_out(
    db: &Connection,
    item: &MaterialId,
    read: &Understood,
    kept: &BTreeSet<String>,
) -> Result<Vec<Answer>, StorageError> {
    let mut statement =
        db.prepare_cached("SELECT e.body FROM copied c JOIN event e ON e.id=c.id WHERE c.item=?1")?;
    let bodies = statement.query_map([item.0.as_str()], |r| r.get::<_, String>(0))?;
    let mut answers = Vec::new();
    for body in bodies {
        if let Ok(Event::Answer(mut answer)) = Event::parse(&body?)
            && let Origin::Import(import) = &mut answer.origin
            && !kept.contains(&import.key)
        {
            import.read = Some(read.clone());
            for part in &mut answer.parts {
                part.got = Got::Unjudged;
            }
            answers.push(answer);
        }
    }
    Ok(answers)
}

impl ProfileStore {
    /// How many items got copied reviews after a position in the history.
    pub fn copied_after(&self, position: i64) -> Result<u32, StorageError> {
        let sql =
            "SELECT count(DISTINCT c.item) FROM event e JOIN copied c ON c.id=e.id WHERE e.n>?1";
        let mut statement = self.connection.prepare_cached(sql)?;
        Ok(statement.query_row([position], |row| row.get(0))?)
    }

    /// The latest reading of any copied review of an item, or nothing if it has none here.
    pub fn copied_reading(&self, item: &MaterialId) -> Result<Option<Understood>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT e.body FROM copied c JOIN event e ON e.id=c.id WHERE c.item=?1",
        )?;
        let bodies = statement.query_map([item.0.as_str()], |r| r.get::<_, String>(0))?;
        let mut latest = None;
        for body in bodies {
            let event = Event::parse(&body?).ok();
            latest = latest.max(events::understood(event.as_ref()).cloned());
        }
        Ok(latest)
    }

    /// Saves copied answers with what their links mean, and says how many were new. An answer that
    /// is here already is replaced if it is a later reading of the same review.
    pub fn import_answers(
        &mut self,
        answers: Vec<Answer>,
        meant: &[Event],
    ) -> Result<u32, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let added = save(&tx, &self.names, answers, meant)?;
        tx.commit()?;
        Ok(added)
    }

    /// Saves how the reviews of some items are read now, all together, and says how many were new.
    pub fn import_readings(&mut self, readings: Vec<Reading>) -> Result<u32, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut added = 0;
        for reading in readings {
            let kept = reading
                .answers
                .iter()
                .filter_map(|answer| match &answer.origin {
                    Origin::Import(import) => Some(import.key.clone()),
                    Origin::Device(_) => None,
                });
            let kept = kept.collect();
            added += save(&tx, &self.names, reading.answers, &reading.meant)?;
            let silent = left_out(&tx, &reading.item, &reading.read, &kept)?;
            save(&tx, &self.names, silent, &[])?;
        }
        tx.commit()?;
        Ok(added)
    }
}
