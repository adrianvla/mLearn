//! Reviews from another program as answers in the history. The package names the links of the
//! card, and what the front really showed decides which of them was tested.
use super::questions::Asked;
use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::{
    history::{
        Aid, Answer, Any, Event, Got, Import, ItemQuestion, Judge, LinkEnd, LinkUse, Need, Origin, Part,
        Share, Shown, Timing,
    },
    ImportedReview, Material, ReviewDirection,
};
use mlearn_storage::{review_key, OUTSIDE};
use std::collections::BTreeSet;

/// Stands for the recording of a card in a question. It names no file.
const RECORDING: &str = "front";

/// What a review tested, and the help the front gave. No help is known if the front is not.
struct Tested<'a> {
    question: &'a Asked,
    need: Need,
    aid: Option<Vec<Aid>>,
}

fn link(question: &Asked) -> Option<&LinkEnd> {
    question.probe.targets.first().map(|target| &target.link)
}

fn one(of: &LinkEnd) -> Need {
    Need::Link(LinkUse {
        of: of.clone(),
        number: None,
    })
}

fn tested<'a>(
    questions: &'a [Asked],
    material: &Material,
    front: Option<&[Shown]>,
) -> Option<Tested<'a>> {
    let asks = |is: &dyn Fn(&Asked) -> bool| {
        let mut all = questions.iter().filter(|question| question.is_self_rated());
        all.find(|question| is(question))
    };
    let written = asks(&|question| question.probe.direction == ReviewDirection::Written);
    let heard = asks(&|question| question.probe.direction == ReviewDirection::Audio);
    let meaning = material.content.meaning.trim();
    let found = asks(&|question| {
        question.probe.direction == ReviewDirection::Focused && question.probe.cue.trim() == meaning
    });
    let shows = |text: &str| {
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .peekable();
        lines.peek().is_some()
            && lines
                .all(|line| front.is_some_and(|front| front.iter().any(|shown| shown.v == line)))
    };
    let (phrase, meant) = (shows(&material.content.phrase), shows(meaning));
    let sounds = front.is_some_and(|front| front.iter().any(|shown| shown.ch == "sound"));
    // Any other text on the front, such as a sentence with the word in it, may have been read.
    let only = |text: &str| {
        let mut lines = front
            .into_iter()
            .flatten()
            .filter(|shown| shown.ch == "text");
        lines.all(|shown| text.lines().any(|line| line.trim() == shown.v))
    };
    let known = |question: &'a Asked, need| {
        let aid = Some(Vec::new());
        Some(Tested {
            question,
            need,
            aid,
        })
    };
    match (phrase, meant, sounds) {
        // Both sides of the card: the answer was there.
        (true, true, _) => {
            let question = written?;
            let aid = Aid {
                what: "front".into(),
                ms: 0,
                gives: [(link(question)?.clone(), Share::All)].into(),
            };
            let need = one(link(question)?);
            Some(Tested {
                question,
                need,
                aid: Some(vec![aid]),
            })
        }
        (true, false, true) if heard.is_some() => {
            let question = written?;
            let any = vec![one(link(question)?), one(link(heard?)?)];
            known(question, Need::Any(Any { any }))
        }
        (true, false, _) => known(written?, one(link(written?)?)),
        (false, true, _) if found.is_some() && only(meaning) => known(found?, one(link(found?)?)),
        (false, false, true) if heard.is_some() && only("") => known(heard?, one(link(heard?)?)),
        // Nobody knows what was asked, so it says something about all of them and about none alone.
        _ => {
            let all = [written, heard, found].into_iter().flatten();
            let any: Vec<_> = all.clone().filter_map(link).map(one).collect();
            Some(Tested {
                question: all.into_iter().next()?,
                need: Need::Any(Any { any }),
                aid: None,
            })
        }
    }
}

impl LanguageWork {
    /// One answer for each copied review, and what the links they name mean. A card that leaves
    /// nothing to ask has none.
    pub(crate) fn copied_answers(
        &self,
        material: &Material,
        reviews: &[(String, String, ImportedReview)],
    ) -> Result<(Vec<Answer>, Vec<Event>), Failure> {
        let has_sound = |review: &ImportedReview| {
            let mut front = review.front.iter().flatten();
            front.any(|shown| shown.ch == "sound")
        };
        let recording = reviews.iter().any(|(_, _, review)| has_sound(review));
        let questions = self.own_questions(material, recording.then_some(RECORDING))?;
        let manifest = &self.package.manifest;
        let answers = reviews.iter().filter_map(|(origin, id, review)| {
            let Tested {
                question,
                need,
                aid,
            } = tested(&questions, material, review.front.as_deref())?;
            let raw = serde_json::json!({
                "rating": review.rating, "days": review.interval_days, "card": review.card,
            });
            let part = Part {
                need,
                got: match review.rating {
                    1 => Got::Wrong,
                    2 => Got::Shaky,
                    _ => Got::Right,
                },
                judge: Judge::Outside,
                how: None,
                free: false,
                ms: None,
                resp: None,
                raw: Some(raw),
            };
            Some(Answer {
                origin: Origin::Import(Import {
                    key: review_key(origin, id),
                    t: review.answered_at_ms,
                }),
                at: OUTSIDE.into(),
                rel: [(manifest.id.clone(), manifest.version.clone())].into(),
                task: Some(question.probe.id.clone()),
                session: None,
                cue: review.front.clone().unwrap_or_default(),
                aid,
                resp: None,
                ms: (review.duration_ms > 0).then_some(Timing {
                    answered: review.duration_ms,
                    submitted: None,
                }),
                away: None,
                parts: vec![part],
                item: Some(ItemQuestion {
                    item: material.id.0.clone(),
                    question: question.probe.id.clone(),
                }),
                pick: None,
            })
        });
        let answers: Vec<_> = answers.collect();
        let parts = answers.iter().flat_map(|answer| &answer.parts);
        let uses = parts.flat_map(|part| part.need.uses());
        let named: BTreeSet<_> = uses.map(|link| &link.of.link).collect();
        let meant = questions.iter().flat_map(|question| &question.meant);
        let meant = meant.filter(|event| match event {
            Event::Def(def) => named.contains(&def.link),
            _ => false,
        });
        let meant = meant.cloned().collect();
        Ok((answers, meant))
    }
}
