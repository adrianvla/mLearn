//! Review asks what the chooser took. The choice and the question it leads to are saved together.
use crate::{
    ProfileStore, StorageError,
    review::{advance_revision, open_session},
    review_admission::{self, FRESH},
    review_event::Writing,
    review_read,
    review_receipts::{commit, identity, receipt},
};
use mlearn_core::{
    AttemptQuality, MixUpQuestion, ReviewAdmission, ReviewCommand, ReviewCommit, ReviewEnd,
    ReviewMode, ReviewResponse, ReviewSession, ReviewSessionState,
    history::{LinkEnd, PickOption, Releases},
};
use rusqlite::{OptionalExtension, TransactionBehavior};
use std::collections::BTreeMap;

/// What the chooser decided, with everything it decided from.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    /// Missing: nothing was worth asking.
    pub admission: Option<ReviewAdmission>,
    /// Why nothing was, if that is so.
    pub end: ReviewEnd,
    /// The links it asks about that were shown a moment ago, as the chooser was told. They come
    /// along with something that helps, and the answer says that they prove nothing.
    pub given: Vec<LinkEnd>,
    pub releases: Releases,
    pub options: Vec<PickOption>,
    pub took: String,
    pub draw: bool,
    pub rule: String,
    pub goals: Vec<String>,
    pub guess: BTreeMap<LinkEnd, f64>,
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
                    ReviewMode::Finite { limit } => Some(limit),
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
            ReviewMode::Continuous => true,
            ReviewMode::Finite { limit } => (1..=128).contains(&limit),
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
        session.end = chosen.admission.is_none().then_some(chosen.end);
        let admission = chosen.admission.as_ref();
        review_admission::admit(
            &tx,
            &mut session,
            admission,
            Some((&pick, &chosen.given)),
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
        if !session.mode.is_scheduled() || encounter.correction {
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
             WHERE r.link=?1 AND r.got='wrong' AND a.place='review')",
        )?;
        for target in &encounter.targets {
            let missed = response.grades.iter().any(|grade| {
                grade.target_id == target.id && grade.quality == Some(AttemptQuality::Missed)
            });
            let link = self.names.links.same(&target.link).to_string();
            if missed && before.query_row([link], |row| row.get(0))? {
                return Ok(Some(target.link.clone()));
            }
        }
        Ok(None)
    }

    /// Saves an answer, and asks beside the next card what the learner thought it was.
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

    /// What Review showed a moment ago without an answer that says anything about it: the other
    /// direction of a card, and what was passed over. What was answered is left out, because its
    /// answer says how long ago that was. Only the last question is there as a whole: it was on
    /// the screen just now, so it never follows itself.
    pub fn review_shown(&self, now: i64) -> Result<Vec<LinkEnd>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT DISTINCT d.link FROM review_disclosures d
             JOIN review_encounters e ON e.id=d.encounter_id
             WHERE d.at>?1 AND (NOT EXISTS(SELECT 1 FROM result r
                WHERE r.id=e.answer AND r.link=d.link AND r.right IS NOT NULL)
              OR e.rowid=(SELECT max(rowid) FROM review_encounters WHERE answer IS NOT NULL))",
        )?;
        let links = statement.query_map([now - FRESH], |row| row.get::<_, String>(0))?;
        links.map(|link| Ok(LinkEnd::parse(&link?)?)).collect()
    }
}
