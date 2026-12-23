//! Review answers in the learner's history. The first answer stays; taking it back and
//! correcting it are events of their own.
use crate::{
    events::{record, Clock, Names},
    StorageError,
};
use mlearn_core::history::{
    Aid, Answer, Change, Correction, Edit, Event, EventId, Got, How, ItemQuestion, Judge, LinkUse,
    Need, Origin, Part, Releases, Response, Share, Shown, Way, WaySource,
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

fn answer_id(session: &ReviewSessionId, encounter: &ReviewEncounterId) -> EventId {
    EventId::of("review", &[&session.0, &encounter.0])
}

fn text(value: &str) -> Shown {
    Shown {
        ch: "text".into(),
        v: value.into(),
        span: None,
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
/// otherwise the learner's own rating.
fn verdict(
    encounter: &ReviewEncounter,
    target: &ReviewTarget,
    grade: &ReviewGrade,
) -> Result<(Got, Judge), StorageError> {
    let Some(capture) = &encounter.capture else {
        let got = match grade.quality {
            Some(AttemptQuality::Fluent) => Got::Right,
            Some(AttemptQuality::Struggled) => Got::Shaky,
            Some(AttemptQuality::Missed) => Got::Wrong,
            None => Got::Skip,
        };
        return Ok((got, Judge::Learner));
    };
    let parts = capture.feedback.iter().flat_map(|result| &result.parts);
    let part = parts
        .filter(|part| part.id == target.id)
        .next()
        .ok_or_else(|| StorageError::Invalid("Missing captured validation row".into()))?;
    Ok((part.got, Judge::Check))
}

fn how(grade: &ReviewGrade) -> How {
    match grade.method {
        ResponseMethod::Remembered => How {
            way: Way::Recalled,
            by: WaySource::Default,
        },
        ResponseMethod::WorkedOut => How {
            way: Way::Worked,
            by: WaySource::Learner,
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
) -> Result<Vec<Judged>, StorageError> {
    let targets = encounter.targets.iter();
    targets
        .map(|target| {
            let mut grades = response.grades.iter();
            let grade = grades
                .find(|grade| grade.target_id == target.id)
                .ok_or_else(|| StorageError::Invalid("Missing Review target grade".into()))?;
            let (got, judge) = verdict(encounter, target, grade)?;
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

/// The help that was there before the answer, and how much of the answer it gave away.
fn aid(encounter: &ReviewEncounter) -> Vec<Aid> {
    let conditions = match &encounter.capture {
        Some(capture) => &capture.conditions,
        None => &encounter.conditions,
    };
    let mut help: Vec<_> = conditions
        .assistance
        .iter()
        .map(|assistance| match assistance {
            ReviewAssistance::Inspector => ("inspector", Share::All),
            ReviewAssistance::PriorDisclosure => ("answer-before", Share::All),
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
    let gives = |share| {
        encounter
            .targets
            .iter()
            .map(move |target| (target.link.clone(), share))
    };
    help.into_iter()
        .map(|(what, share)| Aid {
            what: what.into(),
            ms: 0,
            gives: gives(share).collect(),
        })
        .collect()
}

/// What the learner typed or chose, with every option that was there.
fn given(encounter: &ReviewEncounter) -> Option<Response> {
    let capture = encounter.capture.as_ref()?;
    let task = encounter.task.as_ref()?;
    capture.response.given(&task.response_spec)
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

    pub fn answer(
        &self,
        session: &ReviewSession,
        encounter: &ReviewEncounter,
        response: &ReviewResponse,
        admission: &ReviewAdmission,
    ) -> Result<EventId, StorageError> {
        let parts = judged(encounter, response)?.into_iter().map(|part| Part {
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
        let at = match session.mode {
            ReviewMode::Continuous | ReviewMode::Finite { .. } => "review",
            ReviewMode::Assessment { .. } => "assessment",
            ReviewMode::Practice { .. }
            | ReviewMode::TargetPractice { .. }
            | ReviewMode::CollectionPractice { .. }
            | ReviewMode::AuthoredPractice { .. } => "practice",
            ReviewMode::Calibration { .. } => "calibration",
        };
        let cue = match &encounter.required_media {
            Some(media) => Shown {
                ch: "sound".into(),
                ..text(&media.0)
            },
            None => text(&encounter.cue),
        };
        let item = admission
            .subject
            .material()
            .map(|(material, _)| ItemQuestion {
                item: material.0.clone(),
                question: admission.probe.id.clone(),
            });
        let make = |stamp| {
            Event::Answer(Answer {
                origin: Origin::Device(stamp),
                at: at.into(),
                rel: releases(admission),
                task: Some(admission.probe.id.clone()),
                session: Some(session.id.0.clone()),
                cue: vec![cue],
                aid: Some(aid(encounter)),
                resp: given(encounter),
                ms: response.ms.clone(),
                away: None,
                parts,
                item,
                pick: None,
            })
        };
        let id = answer_id(&session.id, &encounter.id);
        // An answer begins when its question appeared.
        let since = response.ms.as_ref().and_then(|ms| ms.submitted);
        let mut clock = self.clock()?;
        clock.t -= i64::from(since.unwrap_or(0));
        record(self.db, self.names, &id, clock, make)?;
        Ok(id)
    }

    fn change(&self, of: EventId, change: Change) -> Result<(), StorageError> {
        let id = EventId::of("command", &[self.command_id]);
        let make = |stamp| Event::Edit(Edit { stamp, of, change });
        record(self.db, self.names, &id, self.clock()?, make)?;
        Ok(())
    }

    pub fn undo(
        &self,
        session: &ReviewSessionId,
        encounter: &ReviewEncounterId,
    ) -> Result<(), StorageError> {
        self.change(answer_id(session, encounter), Change::Undo)
    }

    pub fn correct(
        &self,
        session: &ReviewSessionId,
        encounter: &ReviewEncounter,
        response: &ReviewResponse,
        admission: &ReviewAdmission,
    ) -> Result<(), StorageError> {
        let parts = judged(encounter, response)?;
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
        self.change(answer_id(session, &encounter.id), change)
    }
}
