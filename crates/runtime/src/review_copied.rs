//! Reviews from another program as answers in the history. The package names the links of the
//! card, and what the front really showed decides which of them was tested.
use super::questions::Asked;
use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::{
    Environment, ImportedReview, Material, ReviewDirection,
    history::{
        Answer, Any, Event, Got, Import, ItemQuestion, Judge, LinkEnd, LinkUse, Need, Origin, Part,
        Scaffold, ScaffoldKind, Share, Shown, ShownScaffold, Timing, Understood,
    },
};
use mlearn_storage::review_key;
use std::collections::{BTreeMap, BTreeSet};

/// Stands for the recording of a card in a question. It names no file.
const RECORDING: &str = "front";

/// What a review tested, and the help the front gave. No help is known if the front is not.
struct Tested<'a> {
    asked: &'a Asked,
    need: Need,
    scaffolds: Option<Vec<ShownScaffold>>,
}

fn link(asked: &Asked) -> Option<&LinkEnd> {
    asked.question.parts.first().map(|part| &part.link)
}

type Alike = BTreeMap<LinkEnd, Vec<LinkEnd>>;

/// What a question asks about: its link, or every link it could be about if nobody can tell which
/// meaning of the word the card is for.
struct Questions<'a> {
    all: &'a [Asked],
    alike: Alike,
}

impl Questions<'_> {
    fn need(&self, of: &LinkEnd) -> Need {
        let one = |of: &LinkEnd| {
            Need::Link(LinkUse {
                of: of.clone(),
                number: None,
            })
        };
        match self.alike.get(of) {
            Some(alike) if alike.len() > 1 => Need::Any(Any {
                any: alike.iter().map(one).collect(),
            }),
            _ => one(of),
        }
    }

    fn any(&self, of: &[&LinkEnd]) -> Need {
        let any = of.iter().map(|link| self.need(link));
        Need::Any(Any { any: any.collect() })
    }

    fn tested(&self, material: &Material, front: Option<&[Shown]>) -> Option<Tested<'_>> {
        let asks = |is: &dyn Fn(&Asked) -> bool| {
            let mut all = self.all.iter().filter(|asked| asked.is_self_rated());
            all.find(|asked| is(asked))
        };
        let written = asks(&|asked| asked.question.direction == ReviewDirection::Written);
        let heard = asks(&|asked| asked.question.direction == ReviewDirection::Audio);
        let meaning = material.content.meaning.trim();
        let found = asks(&|asked| {
            asked.question.direction == ReviewDirection::Focused
                && asked.question.cue.trim() == meaning
        });
        let phrase = material.content.phrase.trim();
        let sound = material.content.sound.trim();
        let texts: Vec<&str> = front
            .into_iter()
            .flatten()
            .filter(|shown| shown.ch == "text")
            .map(|shown| shown.v.as_str())
            .collect();
        let says = |text: &str, line: &str| text.lines().any(|own| own.trim() == line);
        let shows = |text: &str| {
            let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
            !text.is_empty() && lines.all(|line| texts.contains(&line))
        };
        let (has_phrase, has_meaning) = (shows(phrase), shows(meaning));
        let has = |ch: &str| front.is_some_and(|front| front.iter().any(|shown| shown.ch == ch));
        let has_sound = has("sound");
        // Any other text on the front, such as a sentence with the word in it, may have been read.
        let only = |text: &str| texts.iter().all(|line| says(text, line));
        let in_sentence = !phrase.is_empty() && texts.iter().any(|line| line.contains(phrase));
        let help = |gives: BTreeMap<LinkEnd, Share>| {
            let front = (!gives.is_empty()).then_some(ShownScaffold {
                ms: 0,
                scaffold: Scaffold {
                    kind: ScaffoldKind::CardFront,
                    gives,
                },
            });
            front.into_iter().collect::<Vec<_>>()
        };
        let seen = |asked: &Asked| {
            let mut parts = asked.question.parts.iter().map(|part| part.link.clone());
            let mut gives = BTreeMap::new();
            // The sentence around a word gives a part of its meaning away.
            let is_more = |line: &&str| !says(phrase, line) && !says(sound, line);
            if let Some(first) = parts.next()
                && texts.iter().any(is_more)
            {
                let alike = self.alike.get(&first).cloned().unwrap_or(vec![first]);
                gives.extend(alike.into_iter().map(|link| (link, Share::Part)));
            }
            // How it sounds stands beside it, so whatever else the word asks for is given.
            if sound != phrase && shows(sound) {
                gives.extend(parts.map(|link| (link, Share::All)));
            }
            help(gives)
        };
        // Nobody knows whether a hint was opened, so nobody knows whether there was help.
        let has_hint = has("hint");
        let known = |asked, need, scaffolds| {
            Some(Tested {
                asked,
                need,
                scaffolds: (!has_hint).then_some(scaffolds),
            })
        };
        match (has_phrase, has_meaning, has_sound) {
            // Both sides of the card: the answer was there.
            (true, true, _) => {
                let asked = written?;
                let gives = [(link(asked)?.clone(), Share::All)].into();
                let need = Need::Link(LinkUse {
                    of: link(asked)?.clone(),
                    number: None,
                });
                known(asked, need, help(gives))
            }
            (true, false, true) if heard.is_some() => {
                let asked = written?;
                let need = self.any(&[link(asked)?, link(heard?)?]);
                known(asked, need, seen(asked))
            }
            (true, false, _) => known(written?, self.need(link(written?)?), seen(written?)),
            (false, true, _) if found.is_some() && only(meaning) => {
                known(found?, self.need(link(found?)?), Vec::new())
            }
            (false, false, true) if heard.is_some() && texts.is_empty() => {
                known(heard?, self.need(link(heard?)?), Vec::new())
            }
            (false, false, false) if in_sentence && written.is_some() => {
                known(written?, self.need(link(written?)?), seen(written?))
            }
            // Nobody knows what was asked, so it says something about all of them and about none
            // alone.
            _ => {
                let all = [written, heard, found].into_iter().flatten();
                let links: Vec<_> = all.clone().filter_map(link).collect();
                Some(Tested {
                    asked: all.into_iter().next()?,
                    need: self.any(&links),
                    scaffolds: None,
                })
            }
        }
    }
}

impl LanguageWork {
    /// For each question about a word, the links of all its meanings, and what they mean.
    fn alike(
        &self,
        material: &Material,
        questions: &[Asked],
    ) -> Result<(Alike, Vec<Event>), Failure> {
        let Some(target) = &material.content.item_id else {
            return Ok((BTreeMap::new(), Vec::new()));
        };
        let item = self.item(target)?;
        let manifest = &self.package.manifest;
        let (mut all, mut meant) = (BTreeMap::new(), Vec::new());
        for asked in questions {
            let Some(tested) = link(asked) else {
                continue;
            };
            let Some(own) = item.links.iter().find(|one| one.link == tested.link) else {
                continue;
            };
            // The meaning is asked from the word, or the word from the meaning.
            let is_word_asked = asked.question.direction == ReviewDirection::Focused;
            let mut ends = own.ends.iter();
            let word = ends.find(|(end, _)| (**end == tested.end) == is_word_asked);
            let Some((end, word)) = word else { continue };
            let same = item.links.iter().filter(|one| {
                let other = one.ends.get(end);
                one.kind == own.kind && other.is_some_and(|other| other.dot == word.dot)
            });
            let links: Vec<_> = same
                .map(|one| {
                    meant.push(one.definition(&manifest.id, &manifest.version));
                    LinkEnd {
                        link: one.link.clone(),
                        end: tested.end.clone(),
                    }
                })
                .collect();
            all.insert(tested.clone(), links);
        }
        Ok((all, meant))
    }

    /// One answer for each copied review, and what the links they name mean. A card that leaves
    /// nothing to ask has none. `read` names this reading of the reviews. `is_vague`: the card is
    /// about this word, but nobody can tell about which of its meanings.
    pub(crate) fn copied_answers(
        &self,
        material: &Material,
        reviews: &[(String, String, ImportedReview)],
        read: Option<&Understood>,
        is_vague: bool,
    ) -> Result<(Vec<Answer>, Vec<Event>), Failure> {
        let has_sound = |review: &ImportedReview| {
            let mut front = review.front.iter().flatten();
            front.any(|shown| shown.ch == "sound")
        };
        let recording = reviews.iter().any(|(_, _, review)| has_sound(review));
        let asked = self.own_questions(material, recording.then_some(RECORDING))?;
        let (alike, others) = if is_vague {
            self.alike(material, &asked)?
        } else {
            (BTreeMap::new(), Vec::new())
        };
        let questions = Questions { all: &asked, alike };
        let manifest = &self.package.manifest;
        let answers = reviews.iter().filter_map(|(origin, id, review)| {
            let Tested {
                asked,
                need,
                scaffolds,
            } = questions.tested(material, review.front.as_deref())?;
            let mut raw = serde_json::json!({
                "rating": review.rating, "days": review.interval_days,
            });
            // Not every source numbers its cards, and the history keeps no empty places.
            if let Some(card) = review.card {
                raw["card"] = card.into();
            }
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
                    read: read.cloned(),
                }),
                environment: Environment::Outside.into(),
                rel: [(manifest.id.clone(), manifest.version.clone())].into(),
                task: Some(asked.question.id.clone()),
                session: None,
                cue: review.front.clone().unwrap_or_default(),
                scaffolds,
                cut_short: false,
                resp: None,
                ms: (review.duration_ms > 0).then_some(Timing {
                    answered: review.duration_ms,
                    submitted: None,
                }),
                away: None,
                parts: vec![part],
                item: Some(ItemQuestion {
                    item: material.id.0.clone(),
                    question: asked.question.id.clone(),
                }),
                pick: None,
                about: None,
            })
        });
        let answers: Vec<_> = answers.collect();
        let parts = answers.iter().flat_map(|answer| &answer.parts);
        let uses = parts.flat_map(|part| part.need.uses());
        let named: BTreeSet<_> = uses.map(|link| &link.of.link).collect();
        let meant = asked.iter().flat_map(|one| &one.meant).chain(&others);
        let meant = meant.filter(|event| match event {
            Event::Def(def) => named.contains(&def.link),
            _ => false,
        });
        let meant = meant.cloned().collect();
        Ok((answers, meant))
    }
}
