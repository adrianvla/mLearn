//! Which of very many questions have to be compared in full. The brain names the best few of
//! every block, and everything equally good. What is best overall, or as good as that, is also
//! that in its own block, so the choice among the named is the choice among all.
use mlearn_brain::{Choice, Probe};
use std::hash::{DefaultHasher, Hash, Hasher};

/// How many questions are compared at once.
const BLOCK: usize = 64;
/// So many are kept: what was answered waits, so each answer takes one off the list, and it has to
/// last until the next one is made. These few blocks are compared after every answer. More equally
/// good questions than this are represented by a draw.
pub(super) const MOST: usize = 4 * BLOCK;

/// The questions that can still be chosen, each in the old order.
#[derive(Clone, Default)]
pub(super) struct Short {
    /// The five best there are at this moment, and the five best of each block behind them.
    pub first: Vec<usize>,
    /// Those and many more, for whoever is through with the first ones before the next list is made.
    /// It takes a small part of the time that looking at everything takes.
    pub spare: Vec<usize>,
}

/// Finds them among `questions`. `best` asks the brain about one block, so nobody else has to wait
/// for more than that. Nothing: it gave up.
pub(super) fn shortlist(
    questions: Vec<usize>,
    seed: u64,
    best: &mut dyn FnMut(&[usize]) -> Option<Vec<usize>>,
) -> Option<Short> {
    let mut spare = None;
    let mut left = questions;
    while left.len() > MOST {
        let mut named = Vec::new();
        for block in left.chunks(BLOCK) {
            named.extend(best(block)?);
        }
        // Equally good questions do not get fewer.
        if named.len() == left.len() {
            break;
        }
        let wider = std::mem::replace(&mut left, named);
        // Everything is no spare: it was looked at just now.
        spare = Some(if spare.is_none() { left.clone() } else { wider });
    }
    let spare = spare.unwrap_or_else(|| left.clone());
    if left.len() > MOST {
        left = best(&left)?;
    }
    if left.len() > MOST {
        left.sort_by_cached_key(|at| {
            let mut hash = DefaultHasher::new();
            (seed, at).hash(&mut hash);
            hash.finish()
        });
        left.truncate(MOST);
        left.sort_unstable();
    }
    Some(Short { first: left, spare })
}

/// The questions behind the options of a choice. `places` says for every probe which question it
/// belongs to.
pub(super) fn named(choice: &Choice, probes: &[Probe], places: &[(usize, usize)]) -> Vec<usize> {
    let is_named = |about: &str| {
        let mut options = choice.options.iter();
        options.any(|option| {
            let rest = option.name.strip_prefix(about);
            rest.is_some_and(|rest| rest.starts_with(": "))
        })
    };
    let mut found: Vec<usize> = Vec::new();
    for (probe, (question, _)) in probes.iter().zip(places) {
        if found.last() != Some(question) && is_named(probe.about.as_str()) {
            found.push(*question);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_brain::{AbilityFacts, Ask, Brain, Counts, Goal, Map, Moment};
    use mlearn_core::{
        Environment,
        history::{Dot, Event, EventId, LinkEnd, LinkUse, Need, Record},
    };
    use serde_json::json;

    const DAY: i64 = 86_400_000;
    const NOW: i64 = 1_800_000_000_000;
    const PARTS: [&str; 2] = ["sense", "sound"];

    fn link(number: usize, part: &str) -> LinkEnd {
        LinkEnd::parse(&format!("x:{number}/{part}>end")).unwrap()
    }

    fn word(number: usize) -> Dot {
        Dot::parse(&format!("x:{number}")).unwrap()
    }

    fn answer(number: usize, days_ago: i64, got: &str) -> Record {
        let event = json!({"k": "answer/1", "environment": "review", "rel": {"x": "1"}, "cue": [],
            "scaffolds": [], "task": "asked",
            "origin": {"by": "here", "c": number + 1, "t": NOW - days_ago * DAY, "z": 0},
            "parts": [{"need": link(number, "sense"), "got": got, "judge": "self"}]});
        Record {
            id: EventId::of("test", &[&number.to_string()]),
            event: Event::parse(&event.to_string()).unwrap(),
        }
    }

    fn probe(number: usize, part: &str) -> Probe {
        Probe {
            task: part.into(),
            about: word(number),
            ask: Ask {
                need: Need::Link(LinkUse {
                    of: link(number, part),
                    number: None,
                }),
                scaffolds: Vec::new(),
                options: 0,
                lures: Vec::new(),
            },
            shows: Vec::new(),
            seen: std::collections::BTreeMap::new(),
            minutes: 0.1,
        }
    }

    fn probes(questions: &[usize]) -> (Vec<Probe>, Vec<(usize, usize)>) {
        let each = questions
            .iter()
            .flat_map(|&at| [0, 1].map(|part| (probe(at, PARTS[part]), (at, part))));
        each.unzip()
    }

    #[test]
    fn the_shortlist_leads_to_the_same_choice_as_everything() {
        let words = 700;
        let abilities = (0..words).flat_map(|number| {
            PARTS.map(|part| {
                let ability = AbilityFacts {
                    kind: part.into(),
                    about: word(number),
                    rank: None,
                    // Some words have no number, and the others are far apart.
                    frequency: (number % 3 > 0).then(|| 1.0 / (10.0 + (number * 37 % 997) as f64)),
                };
                (link(number, part), ability)
            })
        });
        let map = Map {
            links: abilities.collect(),
            ..Map::default()
        };
        let mut brain = Brain::new(&map);
        let answers: Vec<_> = (0..words)
            .filter(|number| number % 4 > 0)
            .map(|number| {
                let got = if number % 5 == 0 { "wrong" } else { "right" };
                answer(number, (number * 13 % 400) as i64, got)
            })
            .collect();
        brain.take_all(&answers);
        let everything: Vec<_> = (0..words).collect();
        let (all_probes, all_places) = probes(&everything);
        let goal = Goal {
            name: "some".into(),
            links: (0..words / 2).map(|number| link(number, "sense")).collect(),
            weight: 1.0,
            counts: Counts::At(NOW + 30 * DAY),
        };
        for goals in [vec![], vec![goal]] {
            for interruption in [0.0, 0.2] {
                let moment = Moment {
                    environment: Environment::Review,
                    interruption,
                };
                let short = shortlist((0..words).collect(), 0, &mut |block| {
                    let (probes, places) = probes(block);
                    let choice = brain.next(&probes, &goals, &moment, NOW, 0);
                    Some(named(&choice, &probes, &places))
                });
                let short = short.unwrap().first;
                assert!(short.len() < words / 2);
                let (few, places) = probes(&short);
                for seed in 0..20 {
                    let all = brain.next(&all_probes, &goals, &moment, NOW, seed);
                    let fewer = brain.next(&few, &goals, &moment, NOW, seed);
                    let asked = |choice: &Choice, places: &[(usize, usize)]| -> Vec<_> {
                        choice.ask.iter().map(|&at| places[at]).collect()
                    };
                    assert_eq!(asked(&fewer, &places), asked(&all, &all_places));
                    assert_eq!(fewer.options, all.options);
                    assert_eq!((fewer.took, fewer.draw), (all.took, all.draw));
                }
            }
        }
    }

    /// Whoever answers fast is further than the list that is being made. What was answered waits,
    /// so each answer takes something off it.
    #[test]
    fn a_shortlist_lasts_for_many_answers_in_a_row() {
        let words = 700;
        let everything: Vec<_> = (0..words).collect();
        let abilities = everything.iter().flat_map(|&number| {
            PARTS.map(|part| {
                let ability = AbilityFacts {
                    kind: part.into(),
                    about: word(number),
                    rank: None,
                    frequency: Some(1.0 / (10.0 + (number * 37 % 997) as f64)),
                };
                (link(number, part), ability)
            })
        });
        let mut brain = Brain::new(&Map {
            links: abilities.collect(),
            ..Map::default()
        });
        let old = everything.iter().filter(|&&number| number % 4 > 0);
        let old = old.map(|&number| answer(number, 1 + (number * 13 % 400) as i64, "right"));
        brain.take_all(&old.collect::<Vec<_>>());
        let moment = Moment {
            environment: Environment::Review,
            interruption: 0.0,
        };
        let asked = |brain: &Brain, questions: &[usize]| {
            let (probes, places) = probes(questions);
            let choice = brain.next(&probes, &[], &moment, NOW, 0);
            choice.ask.first().map(|&at| places[at].0)
        };
        let short = shortlist(everything.clone(), 0, &mut |block| {
            let (probes, places) = probes(block);
            let choice = brain.next(&probes, &[], &moment, NOW, 0);
            Some(named(&choice, &probes, &places))
        });
        let short = short.unwrap();
        for turn in 0..12 {
            let best = asked(&brain, &everything);
            assert!(best.is_some());
            assert_eq!(asked(&brain, &short.first), best, "after {turn} answers");
            assert_eq!(asked(&brain, &short.spare), best, "after {turn} answers");
            let now = PARTS.map(|part| {
                let record = answer(best.unwrap(), 0, "right").event;
                let text = record
                    .to_text()
                    .unwrap()
                    .replace("/sense>", &format!("/{part}>"));
                Record {
                    id: EventId::of("now", &[&turn.to_string(), part]),
                    event: Event::parse(&text).unwrap(),
                }
            });
            brain.take_all(&now);
        }
    }

    #[test]
    fn where_nothing_helps_nothing_is_left_to_look_at() {
        let short = shortlist((0..5_000).collect(), 0, &mut |_| Some(Vec::new())).unwrap();
        assert!(short.first.is_empty() && short.spare.is_empty());
    }

    #[test]
    fn very_many_equally_good_questions_are_drawn_from_and_not_cut() {
        let draw = |seed| {
            let short = shortlist((0..5_000).collect(), seed, &mut |block| {
                Some(block.to_vec())
            });
            short.unwrap().first
        };
        assert_eq!(draw(1).len(), MOST);
        assert_eq!(draw(1), draw(1));
        assert_ne!(draw(1), draw(2));
        assert!(draw(1).last() > Some(&4_000));
    }
}
