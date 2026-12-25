//! Reviews copied from another program. Each is one answer in the history, named by its record
//! there, so that importing it again or on another device adds nothing.
use crate::{ProfileStore, StorageError, events};
use mlearn_core::{
    ImportedReview, MaterialId,
    history::{Answer, Event, EventId, Origin},
};
use rusqlite::{Connection, TransactionBehavior};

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

impl ProfileStore {
    /// Saves copied answers with what their links mean, and says how many were new.
    pub fn import_answers(
        &mut self,
        answers: Vec<Answer>,
        meant: &[Event],
    ) -> Result<u32, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut added = 0;
        for answer in answers {
            let Origin::Import(import) = &answer.origin else {
                return Err(StorageError::Invalid(
                    "Only copied answers are imported".into(),
                ));
            };
            let id = EventId::of("import", &[&import.key]);
            let text = Event::Answer(answer).to_text()?;
            let known: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM event WHERE id=?1)",
                [id.as_str()],
                |r| r.get(0),
            )?;
            // What is here stays: a deck that went through mLearn has lost which side was shown.
            if !known && events::insert(&tx, &self.names, &id, &text, None)? {
                added += 1;
            }
        }
        if added > 0 {
            events::explain(&tx, &self.names, meant)?;
        }
        tx.commit()?;
        Ok(added)
    }
}
