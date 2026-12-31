//! Review answers in the learner's history. The first answer stays; taking it back and
//! correcting it are events of their own.
use crate::{
    Chosen, StorageError,
    events::{self, Clock, Names, explain, record},
};
use mlearn_core::history::{
    Aid, Answer, Change, Correction, Edit, Event, EventId, Got, How, ItemQuestion, Judge, LinkEnd,
    LinkUse, Met, Need, Origin, Part, Pick, Releases, Response, SOLUTION, Said, Say, Share, Shown,
    Source, Way, WaySource, WritingTag,
};
use mlearn_core::*;
use rusqlite::Connection;

/// The place an answer is given in the history, and who is asking to change it.
pub(crate) struct Writing<'a> {
    pub db: &'a Connection,
    pub names: &'a Names,
    pub command_id: &'a str,
    /// In seconds, like every time in Review.
    pub now: i64,
}

/// The answer to a card. The name of the installation is part of it: a restored device can open
/// the same card again, and its answer is another one.
fn new_answer_id(
    db: &Connection,
    session: &ReviewSessionId,
    encounter: &ReviewEncounterId,
) -> Result<EventId, StorageError> {
    let here: String = db.query_row("SELECT name FROM here", [], |r| r.get(0))?;
    Ok(EventId::of("review", &[&here, &session.0, &encounter.0]))
}

fn answer_id(db: &Connection, encounter: &ReviewEncounterId) -> Result<EventId, StorageError> {
    let id: String = db.query_row(
        "SELECT answer FROM review_encounters WHERE id=?1 AND answer IS NOT NULL",
        [&encounter.0],
        |r| r.get(0),
    )?;
    Ok(EventId::parse(&id)?)
}

/// The session as the learner sees it: a card that is corrected says what its answer counts as now.
pub(crate) fn shown(
    db: &Connection,
    names: &Names,
    mut session: ReviewSession,
) -> Result<ReviewSession, StorageError> {
    if let Some(encounter) = session.encounter.as_mut().filter(|shown| shown.correction) {
        let parts = events::given(db, names, &answer_id(db, &encounter.id)?)?;
        let grade = |(got, raw): (Got, Option<serde_json::Value>)| {
            let mut grade: ReviewGrade = serde_json::from_value(raw?).ok()?;
            grade.quality = match got {
                Got::Right => Some(AttemptQuality::Fluent),
                Got::Shaky | Got::Part => Some(AttemptQuality::Struggled),
                Got::Wrong => Some(AttemptQuality::Missed),
                Got::Skip | Got::Unjudged => None,
            };
            grade.easy &= got == Got::Right;
            Some(grade)
        };
        encounter.kept = Some(parts.into_iter().filter_map(grade).collect());
    }
    Ok(session)
}

/// What the card was like when its answer was shown.
fn before(db: &Connection, encounter: &ReviewEncounter) -> Result<ReviewConditions, StorageError> {
    let kept: Option<String> = db.query_row(
        "SELECT before FROM review_encounters WHERE id=?1",
        [&encounter.id.0],
        |r| r.get(0),
    )?;
    Ok(match kept {
        Some(kept) => serde_json::from_str(&kept)?,
        None => encounter.conditions.clone(),
    })
}

fn text(value: &str) -> Shown {
    Shown {
        ch: "text".into(),
        v: value.into(),
        span: None,
        writing: None,
    }
}

/// Where Review asks what the chooser took, as the history names it.
pub(crate) const REVIEW: &str = "review";

/// The environment, as the history names it.
fn place(mode: &ReviewMode) -> &'static str {
    match mode {
        ReviewMode::Continuous { .. } | ReviewMode::Finite { .. } => REVIEW,
        ReviewMode::Assessment { .. } => "assessment",
        ReviewMode::Practice { .. }
        | ReviewMode::TargetPractice { .. }
        | ReviewMode::CollectionPractice { .. }
        | ReviewMode::AuthoredPractice { .. } => "practice",
        ReviewMode::Calibration { .. } => "calibration",
    }
}

fn releases(admission: &ReviewAdmission) -> Releases {
    [(
        admission.package_id.clone(),
        admission.package_version.clone(),
    )]
    .into()
}

/// What each part of an answer is worth: the package's verdict if it checked the answer, and
/// otherwise the learner's own rating. Who corrects a slip, such as a typing mistake, knows better.
fn verdict(
    encounter: &ReviewEncounter,
    target: &ReviewTarget,
    grade: &ReviewGrade,
    correcting: bool,
) -> Result<(Got, Judge), StorageError> {
    let own = match grade.quality {
        Some(AttemptQuality::Fluent) => Got::Right,
        Some(AttemptQuality::Struggled) => Got::Shaky,
        Some(AttemptQuality::Missed) => Got::Wrong,
        None => Got::Skip,
    };
    let own = (own, Judge::Learner);
    let Some(capture) = &encounter.capture else {
        return Ok(own);
    };
    if correcting && grade.quality.is_some() {
        return Ok(own);
    }
    let mut parts = capture.feedback.iter().flat_map(|result| &result.parts);
    let part = parts
        .find(|part| part.id == target.id)
        .ok_or_else(|| StorageError::Invalid("Missing captured validation row".into()))?;
    Ok((part.got, Judge::Check))
}

fn how(grade: &ReviewGrade) -> How {
    How {
        way: grade.way,
        // Remembered is what a rating means where the learner says nothing else.
        by: match grade.way {
            Way::Remembered => WaySource::Default,
            Way::WorkedOut | Way::Lucky => WaySource::Learner,
        },
    }
}

fn need(target: &ReviewTarget) -> Need {
    Need::Link(LinkUse {
        of: target.link.clone(),
        number: None,
    })
}

/// An event says nothing where there is nothing to say.
fn without_nulls(mut value: serde_json::Value) -> serde_json::Value {
    if let serde_json::Value::Object(fields) = &mut value {
        fields.retain(|_, field| !field.is_null());
    }
    value
}

struct Judged {
    need: Need,
    got: Got,
    judge: Judge,
    how: How,
    raw: serde_json::Value,
}

fn judged(
    encounter: &ReviewEncounter,
    response: &ReviewResponse,
    correcting: bool,
) -> Result<Vec<Judged>, StorageError> {
    let targets = encounter.targets.iter();
    targets
        .map(|target| {
            let mut grades = response.grades.iter();
            let grade = grades
                .find(|grade| grade.target_id == target.id)
                .ok_or_else(|| StorageError::Invalid("Missing Review target grade".into()))?;
            let (got, judge) = verdict(encounter, target, grade, correcting)?;
            Ok(Judged {
                need: need(target),
                got,
                judge,
                how: how(grade),
                raw: without_nulls(serde_json::to_value(grade)?),
            })
        })
        .collect()
}

/// The help that was there before the answer, and how much of the answer it gave away. `given` is
/// what Review was told was shown a moment ago; any other mode only knows it of the question.
fn aid(
    encounter: &ReviewEncounter,
    before: &ReviewConditions,
    given: Option<&[LinkEnd]>,
) -> Vec<Aid> {
    let conditions = match &encounter.capture {
        Some(capture) => &capture.conditions,
        None => before,
    };
    let mut help: Vec<_> = conditions
        .assistance
        .iter()
        .map(|assistance| match assistance {
            ReviewAssistance::Inspector => ("inspector", Share::All),
            ReviewAssistance::PriorDisclosure => (events::SHOWN_BEFORE, Share::All),
            ReviewAssistance::Source => ("source", Share::Part),
            ReviewAssistance::RepeatedExposure => ("again", Share::Part),
        })
        .collect();
    if encounter.capture.is_some() && conditions.revealed {
        help.push(("answer", Share::All));
    }
    if !matches!(
        conditions.delivery,
        ReviewDelivery::NotRequired | ReviewDelivery::Completed
    ) {
        help.push(("not-heard-to-the-end", Share::Part));
    }
    let gives = |what: &str, share| {
        let targets = encounter.targets.iter().map(|target| &target.link);
        let given = given.filter(|_| what == events::SHOWN_BEFORE);
        let helped = targets.filter(|link| given.is_none_or(|given| given.contains(link)));
        helped.map(|link| (link.clone(), share)).collect()
    };
    help.into_iter()
        .map(|(what, share)| Aid {
            what: what.into(),
            ms: 0,
            gives: gives(what, share),
        })
        .collect()
}

/// A writing counts as shown only if this device had the letter shapes for it.
fn in_shapes(writing: Option<WritingTag>, drawn: &[WritingTag]) -> Option<WritingTag> {
    writing.filter(|writing| drawn.contains(writing))
}

/// What the learner typed or chose, with every option that was there and what it stood for.
fn given(
    encounter: &ReviewEncounter,
    admission: &ReviewAdmission,
    drawn: &[WritingTag],
) -> Option<Response> {
    let capture = encounter.capture.as_ref()?;
    let mut given = capture.response.given(admission.task.as_ref()?)?;
    if let Response::Chose { options, .. } = &mut given {
        for option in options {
            option.shown.writing = in_shapes(option.shown.writing.take(), drawn);
        }
    }
    Some(given)
}

impl Writing<'_> {
    fn clock(&self) -> Result<Clock, StorageError> {
        let z = self.db.query_row(
            "SELECT (unixepoch(?1,'unixepoch','localtime')-?1)/60",
            [self.now],
            |r| r.get(0),
        )?;
        Ok(Clock {
            t: self.now.saturating_mul(1000),
            z,
        })
    }

    /// Saves what was chosen for this command, also that nothing was.
    pub fn pick(&self, chosen: &Chosen) -> Result<EventId, StorageError> {
        let id = EventId::of("pick", &[self.command_id]);
        let make = |stamp| {
            Event::Pick(Pick {
                stamp,
                at: REVIEW.into(),
                rel: chosen.releases.clone(),
                opts: chosen.options.clone(),
                took: chosen.took.clone(),
                draw: chosen.draw,
                rule: chosen.rule.clone(),
                goal: chosen.goals.clone(),
                guess: chosen.guess.clone(),
            })
        };
        record(self.db, self.names, &id, self.clock()?, make)?;
        Ok(id)
    }

    /// Saves what a question and its solution showed. It is saved before the answer, so no device
    /// has the answer without it.
    pub fn solution(
        &self,
        session: &ReviewSession,
        encounter: &ReviewEncounterId,
        admission: ReviewAdmission,
        drawn: &[WritingTag],
    ) -> Result<(), StorageError> {
        let answer = new_answer_id(self.db, &session.id, encounter)?;
        let rel = releases(&admission);
        // A solution in several writings has no one of its own.
        let mut all = admission.probe.answer_writing.iter().map(|part| &part.writing);
        let writing = all.next().filter(|first| all.all(|other| other == *first));
        let writing = in_shapes(writing.cloned(), drawn);
        let shown = match admission.task {
            Some(task) => task.answer_supplied,
            None => {
                let targets = admission.probe.targets.into_iter();
                targets.map(|target| target.link).collect()
            }
        };
        let links = shown.into_iter().chain(admission.probe.supplied);
        let make = |stamp| {
            Event::Met(Met {
                stamp,
                at: place(&session.mode).into(),
                from: Source {
                    id: answer.as_str().into(),
                    revision: admission.package_revision,
                },
                rel,
                writing,
                runs: Vec::new(),
                occ: Vec::new(),
                aid: vec![Aid {
                    what: SOLUTION.into(),
                    ms: 0,
                    gives: links.map(|link| (link, Share::All)).collect(),
                }],
                acts: Vec::new(),
                lost: None,
                quiet: None,
            })
        };
        let id = events::solution_id(&answer);
        record(self.db, self.names, &id, self.clock()?, make)?;
        Ok(())
    }

    pub fn answer(
        &self,
        session: &ReviewSession,
        encounter: &ReviewEncounter,
        response: &ReviewResponse,
        admission: &ReviewAdmission,
    ) -> Result<EventId, StorageError> {
        let parts = judged(encounter, response, false)?
            .into_iter()
            .map(|part| Part {
                need: part.need,
                got: part.got,
                judge: part.judge,
                how: Some(part.how),
                free: false,
                ms: None,
                resp: None,
                raw: Some(part.raw),
            });
        let parts: Vec<_> = parts.collect();
        let cue = match &encounter.required_media {
            Some(media) => Shown {
                ch: "sound".into(),
                ..text(&media.0)
            },
            None => Shown {
                writing: in_shapes(encounter.cue_writing.clone(), &response.drawn),
                ..text(&encounter.cue)
            },
        };
        let item = admission
            .subject
            .material()
            .map(|(material, _)| ItemQuestion {
                item: material.0.clone(),
                question: admission.probe.id.clone(),
            });
        let (pick, shown): (Option<String>, Option<String>) = self.db.query_row(
            "SELECT pick,given FROM review_encounters WHERE id=?1",
            [&encounter.id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let shown: Option<Vec<LinkEnd>> = shown
            .map(|given| serde_json::from_str(&given))
            .transpose()?;
        let help = aid(encounter, &before(self.db, encounter)?, shown.as_deref());
        let pick = pick.map(|id| EventId::parse(&id)).transpose()?;
        let make = |stamp| {
            Event::Answer(Answer {
                origin: Origin::Device(stamp),
                at: place(&session.mode).into(),
                rel: releases(admission),
                task: Some(admission.probe.id.clone()),
                session: Some(session.id.0.clone()),
                cue: vec![cue],
                aid: Some(help),
                resp: given(encounter, admission, &response.drawn),
                ms: response.ms.clone(),
                away: None,
                parts,
                item,
                pick,
            })
        };
        let id = new_answer_id(self.db, &session.id, &encounter.id)?;
        // An answer begins when its question appeared.
        let since = response.ms.as_ref().and_then(|ms| ms.submitted);
        let mut clock = self.clock()?;
        clock.t -= i64::from(since.unwrap_or(0));
        if record(self.db, self.names, &id, clock, make)? {
            explain(self.db, self.names, &admission.meant)?;
        }
        Ok(id)
    }

    /// What the learner thought it was. Passing over says nothing about them.
    pub fn mixed(&self, asked: &MixUpQuestion, answer: &MixUpAnswer) -> Result<(), StorageError> {
        let (with, text) = match answer {
            MixUpAnswer::Skip => return Ok(()),
            MixUpAnswer::Guess { link } => {
                if !asked.guesses.iter().any(|guess| guess.link == *link) {
                    return Err(StorageError::Invalid(
                        "This was not one of the guesses".into(),
                    ));
                }
                (vec![link.clone()], None)
            }
            MixUpAnswer::Text { text } => {
                let text = text.trim();
                crate::material_validation::bounded(text, 256)?;
                (Vec::new(), Some(text.to_owned()))
            }
        };
        let admission = crate::review_read::admission(self.db, &asked.encounter_id)?;
        let id = EventId::of("command", &[self.command_id]);
        let make = |stamp| {
            Event::Say(Say {
                stamp,
                at: REVIEW.into(),
                rel: releases(&admission),
                cue: Vec::new(),
                aid: Vec::new(),
                said: Said::Mixed {
                    on: vec![asked.link.clone()],
                    with,
                    text,
                },
            })
        };
        record(self.db, self.names, &id, self.clock()?, make)?;
        Ok(())
    }

    fn change(&self, of: EventId, change: Change) -> Result<(), StorageError> {
        let id = EventId::of("command", &[self.command_id]);
        let make = |stamp| Event::Edit(Edit { stamp, of, change });
        record(self.db, self.names, &id, self.clock()?, make)?;
        Ok(())
    }

    pub fn undo(&self, encounter: &ReviewEncounterId) -> Result<(), StorageError> {
        self.change(answer_id(self.db, encounter)?, Change::Undo)
    }

    pub fn correct(
        &self,
        encounter: &ReviewEncounter,
        response: &ReviewResponse,
        admission: &ReviewAdmission,
    ) -> Result<(), StorageError> {
        let parts = judged(encounter, response, true)?;
        let parts = parts.into_iter().enumerate().map(|(at, part)| Correction {
            was: at + 1,
            need: part.need,
            got: part.got,
            judge: part.judge,
            how: Some(part.how),
            free: false,
            raw: Some(part.raw),
        });
        let change = Change::Replace {
            rel: releases(admission),
            parts: parts.collect(),
        };
        self.change(answer_id(self.db, &encounter.id)?, change)
    }
}
