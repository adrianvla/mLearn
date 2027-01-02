//! Review asks what the chooser took. The choice and the question it leads to are saved together.
use crate::{
    ProfileStore, StorageError,
    events::Names,
    review::{advance_revision, open_session},
    review_admission,
    review_event::Writing,
    review_read,
    review_receipts::{commit, identity, receipt},
};
use mlearn_core::{
    AttemptQuality, Environment, MixUpAnswer, MixUpQuestion, ReviewAdmission, ReviewCommand, ReviewCommit,
    ReviewEnd, SessionMode, ReviewResponse, ReviewSession, ReviewSessionId, ReviewSessionState,
    history::{LinkEnd, PickOption, Releases},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::BTreeMap;

/// Something that was missed and not answered well since.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub link: LinkEnd,
    /// It may come again once something else was asked. Else it rests until another day.
    pub has_tries: bool,
}

/// What the chooser decided, with everything it decided from.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    /// Missing: nothing was worth asking.
    pub admission: Option<ReviewAdmission>,
    /// What is left, if nothing was.
    pub left: Vec<Left>,
    /// The links it asks about that were shown a moment ago, as the chooser was told. They come
    /// along with something that helps, and the answer says that they prove nothing.
    pub given_away: Vec<LinkEnd>,
    pub releases: Releases,
    pub options: Vec<PickOption>,
    pub took: String,
    pub draw: bool,
    pub rule: String,
    pub goals: Vec<String>,
    pub guess: BTreeMap<LinkEnd, f64>,
}

/// Why this session ends. What was missed in an earlier one is not its matter.
fn end(
    db: &Connection,
    names: &Names,
    session: &ReviewSessionId,
    left: &[Left],
) -> Result<ReviewEnd, StorageError> {
    let mut missed = db.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM answered a JOIN result r ON r.id=a.id
         WHERE a.session=?1 AND r.link=?2 AND r.got NOT IN ('right','skip','unjudged'))",
    )?;
    let mut tries = Vec::new();
    for left in left {
        let link = names.links.same(&left.link).to_string();
        if missed.query_row([&session.0, &link], |row| row.get(0))? {
            tries.push(left.has_tries);
        }
    }
    Ok(match tries.as_slice() {
        [] => ReviewEnd::NothingHelps,
        tries if tries.iter().all(|has_tries| *has_tries) => ReviewEnd::MissedWaits,
        _ => ReviewEnd::MissedRests,
    })
}

impl ProfileStore {
    /// Starts a Review, or goes on with one, by what was chosen for this command.
    pub fn review_choose(
        &mut self,
        command: &ReviewCommand,
        chosen: &Chosen,
        now: i64,
    ) -> Result<ReviewCommit, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(value) = receipt(&tx, command)? {
            drop(tx);
            return self.shown(value);
        }
        let mut session = match command {
            ReviewCommand::Start { start } => {
                let mut session = open_session(&tx, start)?;
                session.total = match start.mode {
                    SessionMode::Finite { limit, .. } => Some(limit),
                    _ => None,
                };
                session
            }
            ReviewCommand::Next { mutation } => {
                let mut session = review_read::session(&tx, &mutation.session_id)?;
                if session.revision != mutation.expected_revision {
                    return Err(StorageError::Conflict);
                }
                if session.state != ReviewSessionState::Active || session.encounter.is_some() {
                    return Err(StorageError::Invalid(
                        "Finish the active encounter and resume Review before advancing".into(),
                    ));
                }
                advance_revision(&mut session)?;
                session.mix_up = None;
                session
            }
            _ => return Err(StorageError::Invalid("Nothing is chosen for this".into())),
        };
        let is_open = match session.mode {
            SessionMode::Continuous { .. } => true,
            SessionMode::Finite { limit, .. } => (1..=128).contains(&limit),
            _ => false,
        };
        if !is_open {
            return Err(StorageError::Invalid(
                "Only Review of one to 128 encounters, or without an end, asks what is chosen"
                    .into(),
            ));
        }
        let writing = Writing {
            db: &tx,
            names: &self.names,
            command_id: identity(command).0,
            now,
        };
        let pick = writing.pick(chosen)?;
        if let Some(admission) = &chosen.admission {
            review_admission::queue(&tx, &session.id, admission)?;
        } else if session.total.is_some() {
            session.total = Some(session.completed);
        }
        session.end = match &chosen.admission {
            Some(_) => None,
            None => Some(end(&tx, &self.names, &session.id, &chosen.left)?),
        };
        let admission = chosen.admission.as_ref();
        review_admission::admit(
            &tx,
            &self.names,
            &mut session,
            admission,
            Some((&pick, &chosen.given_away)),
            now,
        )?;
        let result = commit(&tx, command, &session)?;
        tx.commit()?;
        Ok(result)
    }

    /// The part of this answer that Review saw missed before, if the learner may be asked what
    /// they thought it was. The question before this one must not have asked that.
    pub fn review_missed_again(
        &self,
        session: &ReviewSession,
        response: &ReviewResponse,
    ) -> Result<Option<LinkEnd>, StorageError> {
        let Some(encounter) = &session.encounter else {
            return Ok(None);
        };
        if !session.mode.is_chosen() || encounter.correction {
            return Ok(None);
        }
        let just_asked: Option<bool> = self
            .connection
            .query_row(
                "SELECT mixed FROM review_encounters WHERE answer IS NOT NULL ORDER BY rowid DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if just_asked == Some(true) {
            return Ok(None);
        }
        let mut before = self.connection.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM result r JOIN answered a ON a.id=r.id
             WHERE r.link=?1 AND r.got='wrong' AND a.environment=?2)",
        )?;
        let review = serde_json::to_value(Environment::Review)?;
        for part in &encounter.parts {
            let missed = response.grades.iter().any(|grade| {
                grade.part_id == part.id && grade.quality == Some(AttemptQuality::Missed)
            });
            let link = self.names.links.same(&part.link).to_string();
            if missed && before.query_row(params![link, review.as_str()], |row| row.get(0))? {
                return Ok(Some(part.link.clone()));
            }
        }
        Ok(None)
    }

    /// Saves an answer, and asks beside the next question what the learner thought it was.
    pub fn review_submit_asking(
        &mut self,
        command: &ReviewCommand,
        mix_up: MixUpQuestion,
        now: i64,
    ) -> Result<ReviewCommit, StorageError> {
        if !matches!(command, ReviewCommand::Submit { .. }) {
            return Err(StorageError::Invalid(
                "Only a miss asks for a mix-up".into(),
            ));
        }
        self.review_mutate(command, &[], Some(mix_up), now)
    }

    /// Saves what the learner typed instead of a guess, and shows what it was taken for or could be.
    pub fn review_typed(
        &mut self,
        command: &ReviewCommand,
        mix_up: MixUpQuestion,
        now: i64,
    ) -> Result<ReviewCommit, StorageError> {
        let is_text = matches!(
            command,
            ReviewCommand::MixUp {
                answer: MixUpAnswer::Text { .. },
                ..
            }
        );
        if !is_text || mix_up.typed.is_none() {
            return Err(StorageError::Invalid("Nothing was typed".into()));
        }
        self.review_mutate(command, &[], Some(mix_up), now)
    }

    /// What a question shows that is still open, such as in a session that was left.
    pub fn review_open_cues(&self, now: i64) -> Result<Vec<LinkEnd>, StorageError> {
        review_admission::open_cues(&self.connection, now)
    }
}
