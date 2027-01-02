//! Review answers in the learner's history. The first answer stays; taking it back and
//! correcting it are events of their own.
use crate::{
    Chosen, StorageError,
    events::{self, Clock, Names, explain, record},
};
use mlearn_core::history::{
    Answer, Change, Correction, Dot, Edit, Event, EventId, Got, How, ItemQuestion, Judge, LinkEnd,
    LinkUse, Meeting, Need, Origin, Part, PartNow, Pick, Releases, Response, Said, Say, Scaffold,
    ScaffoldKind, Share, Shown, ShownScaffold, Source, Way, WaySource, WritingTag,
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

/// The answer to a question. The name of the installation is part of it: a restored device can open
/// the same question again, and its answer is another one.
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

/// The session as the learner sees it: a question that is corrected says what its answer counts as now.
pub(crate) fn shown(
    db: &Connection,
    names: &Names,
    mut session: ReviewSession,
) -> Result<ReviewSession, StorageError> {
    if let Some(encounter) = session.encounter.as_mut().filter(|shown| shown.correction) {
        // The event says itself what counts. The grade that was sent may be one of a newer version.
        let given = events::given(db, names, &answer_id(db, &encounter.id)?)?;
        let grade = |part: &PartNow| {
            let Need::Link(tested) = &part.need else {
                return None;
            };
            let mut asked = encounter.parts.iter();
            let asked = asked.find(|asked| names.links.is_same(&asked.link, &tested.of))?;
            Some(ReviewGrade {
                part_id: asked.id.clone(),
                quality: match part.got {
                    Got::Right => Some(AttemptQuality::Fluent),
                    Got::Shaky | Got::Part => Some(AttemptQuality::Struggled),
                    Got::Wrong => Some(AttemptQuality::Missed),
                    Got::Skip | Got::Unjudged => None,
                },
                way: part.way.unwrap_or(Way::Remembered),
                easy: events::is_easy(part),
            })
        };
        encounter.kept = Some(given.iter().filter_map(grade).collect());
    }
    Ok(session)
}

/// What the question was like when its answer was shown.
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

fn environment(mode: &SessionMode) -> Environment {
    match mode {
        SessionMode::Continuous { .. } | SessionMode::Finite { .. } => Environment::Review,
        SessionMode::Assessment { .. } => Environment::Assessment,
        SessionMode::Practice { .. }
        | SessionMode::ItemPractice { .. }
        | SessionMode::CollectionPractice { .. }
        | SessionMode::MaterialPractice { .. } => Environment::Practice,
        SessionMode::WordSync { .. } => Environment::WordSync,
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
    asked: &AskedPart,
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
        .find(|part| part.id == asked.id)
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

fn need(part: &AskedPart) -> Need {
    Need::Link(LinkUse {
        of: part.link.clone(),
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
    let parts = encounter.parts.iter();
    parts
        .map(|part| {
            let mut grades = response.grades.iter();
            let grade = grades
                .find(|grade| grade.part_id == part.id)
                .ok_or_else(|| StorageError::Invalid("Missing grade of an asked part".into()))?;
            let (got, judge) = verdict(encounter, part, grade, correcting)?;
            Ok(Judged {
                need: need(part),
                got,
                judge,
                how: how(grade),
                raw: without_nulls(serde_json::to_value(grade)?),
            })
        })
        .collect()
}

/// What the question was like when it was answered.
fn conditions<'a>(
    encounter: &'a ReviewEncounter,
    before: &'a ReviewConditions,
) -> &'a ReviewConditions {
    match &encounter.capture {
        Some(capture) => &capture.conditions,
        None => before,
    }
}

/// The scaffolds that were there before the answer, and how much of it they gave away. `given` is
/// what Review was told was shown a moment ago; any other mode only knows it of the question.
fn scaffolds(
    encounter: &ReviewEncounter,
    conditions: &ReviewConditions,
    given: Option<&[LinkEnd]>,
) -> Vec<ShownScaffold> {
    let mut kinds = conditions.scaffolds.clone();
    if encounter.capture.is_some() && conditions.revealed {
        kinds.push(ScaffoldKind::Solution);
    }
    let share = |kind: &ScaffoldKind| match kind {
        ScaffoldKind::Inspector | ScaffoldKind::Solution | ScaffoldKind::SolutionBefore => {
            Share::All
        }
        ScaffoldKind::Source
        | ScaffoldKind::ShownAgain
        | ScaffoldKind::Cue
        | ScaffoldKind::SoundAbove
        | ScaffoldKind::MeaningBeside
        | ScaffoldKind::SourceSound
        | ScaffoldKind::CardFront
        | ScaffoldKind::Package(_)
        | ScaffoldKind::Newer(_) => Share::Part,
    };
    let gives = |kind: &ScaffoldKind| {
        let links = encounter.parts.iter().map(|part| &part.link);
        let given = given.filter(|_| *kind == ScaffoldKind::SolutionBefore);
        let helped = links.filter(|link| given.is_none_or(|given| given.contains(link)));
        helped.map(|link| (link.clone(), share(kind))).collect()
    };
    kinds
        .into_iter()
        .map(|kind| ShownScaffold {
            ms: 0,
            scaffold: Scaffold {
                gives: gives(&kind),
                kind,
            },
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
                environment: Environment::Review.into(),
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
        let mut all = admission.question.answer_writing.iter().map(|part| &part.writing);
        let writing = all.next().filter(|first| all.all(|other| other == *first));
        let writing = in_shapes(writing.cloned(), drawn);
        let shown = match admission.task {
            Some(task) => task.solution_gives_away,
            None => {
                let parts = admission.question.parts.into_iter();
                parts.map(|part| part.link).collect()
            }
        };
        let links = shown.into_iter().chain(admission.question.given_away);
        let make = |stamp| {
            Event::Meeting(Meeting {
                stamp,
                environment: environment(&session.mode).into(),
                from: Source {
                    id: answer.as_str().into(),
                    revision: admission.package_revision,
                },
                rel,
                writing,
                runs: Vec::new(),
                occ: Vec::new(),
                scaffolds: vec![ShownScaffold {
                    ms: 0,
                    scaffold: Scaffold {
                        kind: ScaffoldKind::Solution,
                        gives: links.map(|link| (link, Share::All)).collect(),
                    },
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
                question: admission.question.id.clone(),
            });
        let about = admission.item.as_deref().map(Dot::parse).transpose()?;
        let (pick, shown): (Option<String>, Option<String>) = self.db.query_row(
            "SELECT pick,given_away FROM review_encounters WHERE id=?1",
            [&encounter.id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let shown: Option<Vec<LinkEnd>> = shown
            .map(|given| serde_json::from_str(&given))
            .transpose()?;
        let before = before(self.db, encounter)?;
        let conditions = conditions(encounter, &before);
        let help = scaffolds(encounter, conditions, shown.as_deref());
        let cut_short = !matches!(
            conditions.delivery,
            ReviewDelivery::NotRequired | ReviewDelivery::Completed
        );
        let pick = pick.map(|id| EventId::parse(&id)).transpose()?;
        let make = |stamp| {
            Event::Answer(Answer {
                origin: Origin::Device(stamp),
                environment: environment(&session.mode).into(),
                rel: releases(admission),
                task: Some(admission.question.id.clone()),
                session: Some(session.id.0.clone()),
                cue: vec![cue],
                scaffolds: Some(help),
                cut_short,
                resp: given(encounter, admission, &response.drawn),
                ms: response.ms.clone(),
                away: None,
                parts,
                item,
                about,
                pick,
            })
        };
        let id = new_answer_id(self.db, &session.id, &encounter.id)?;
        // An answer begins when its question appeared.
        let since = response.ms.as_ref().and_then(|ms| ms.submitted);
        let mut clock = self.clock()?;
        clock.t -= i64::from(since.unwrap_or(0));
        // The clock of Review only knows whole seconds. Two quick answers keep their order all the same.
        let before: Option<i64> = self.db.query_row(
            "SELECT max(a.at) FROM review_encounters e JOIN answered a ON a.id=e.answer WHERE e.session_id=?1",
            [&session.id.0],
            |row| row.get(0),
        )?;
        clock.t = clock.t.max(before.map_or(i64::MIN, |at| at + 1));
        if record(self.db, self.names, &id, clock, make)? {
            explain(self.db, self.names, &admission.meant)?;
        }
        Ok(id)
    }

    /// What the learner thought it was. Passing over says nothing about them.
    pub fn mixed(&self, asked: &MixUpQuestion, answer: &MixUpAnswer) -> Result<(), StorageError> {
        let id = EventId::of("command", &[self.command_id]);
        let guesses = match &asked.typed {
            None => asked.guesses.as_slice(),
            Some(TypedGuess::Offered { guesses, .. }) => guesses,
            Some(TypedGuess::Taken { .. }) => &[],
        };
        match (answer, &asked.typed) {
            (MixUpAnswer::Skip, _) | (MixUpAnswer::AsWritten, Some(TypedGuess::Offered { .. })) => {
                Ok(())
            }
            (MixUpAnswer::AsWritten, Some(TypedGuess::Taken { .. })) => {
                self.change(self.taken_id(&asked.encounter_id)?, Change::Undo)
            }
            (MixUpAnswer::Guess { link }, _) if guesses.iter().any(|guess| guess.link == *link) => {
                self.say_mixed(&id, asked, vec![link.clone()], None)
            }
            (MixUpAnswer::Text { text }, None) if asked.takes_text => {
                let text = text.trim();
                crate::material_validation::bounded(text, 256)?;
                self.say_mixed(&id, asked, Vec::new(), Some(text.to_owned()))
            }
            (
                MixUpAnswer::Guess { .. } | MixUpAnswer::Text { .. } | MixUpAnswer::AsWritten,
                _,
            ) => Err(StorageError::Invalid(
                "This was not one of the guesses".into(),
            )),
        }
    }

    /// What a typed text was taken for. It is an event of its own, so that taking it back leaves the
    /// text. It is asked once about an answer.
    fn taken_id(&self, encounter: &ReviewEncounterId) -> Result<EventId, StorageError> {
        let here: String = self.db.query_row("SELECT name FROM here", [], |r| r.get(0))?;
        Ok(EventId::of("typed", &[&here, &encounter.0]))
    }

    pub fn taken(&self, asked: &MixUpQuestion, guess: &MixUpGuess) -> Result<(), StorageError> {
        let id = self.taken_id(&asked.encounter_id)?;
        self.say_mixed(&id, asked, vec![guess.link.clone()], None)
    }

    fn say_mixed(
        &self,
        id: &EventId,
        asked: &MixUpQuestion,
        with: Vec<LinkEnd>,
        text: Option<String>,
    ) -> Result<(), StorageError> {
        let admission = crate::review_read::admission(self.db, &asked.encounter_id)?;
        let make = |stamp| {
            Event::Say(Say {
                stamp,
                environment: Environment::Review.into(),
                rel: releases(&admission),
                cue: Vec::new(),
                scaffolds: Vec::new(),
                said: Said::Mixed {
                    on: vec![asked.link.clone()],
                    with,
                    text,
                },
            })
        };
        record(self.db, self.names, id, self.clock()?, make)?;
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
