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
const MOST: usize = 4 * BLOCK;

/// The questions that can still be chosen, in their old order. They hold the five best there are
/// at this moment, and the five best of each block behind them. `best` asks the brain about one
/// block, so nobody else has to wait for more than that. Nothing: it gave up.
pub(super) fn shortlist(
    questions: usize,
    seed: u64,
    best: &mut dyn FnMut(&[usize]) -> Option<Vec<usize>>,
) -> Option<Vec<usize>> {
    let mut left: Vec<usize> = (0..questions).collect();
    while left.len() > MOST {
        let before = left.len();
        let mut named = Vec::new();
        for block in left.chunks(BLOCK) {
            named.extend(best(block)?);
        }
        left = named;
        // Equally good questions do not get fewer.
        if left.len() == before {
            break;
        }
    }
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
    Some(left)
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
    use mlearn_brain::{Ability, Ask, Brain, Goal, Map, Setting};
    use mlearn_core::history::{Dot, Event, EventId, LinkEnd, LinkUse, Need, Record};
    use serde_json::json;
    use std::collections::BTreeMap;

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
        let event = json!({"k": "answer/1", "at": "review", "rel": {"x": "1"}, "cue": [],
            "aid": [], "task": "asked",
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
                gives: BTreeMap::new(),
                options: 0,
                lures: Vec::new(),
            },
            shows: Vec::new(),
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
                let ability = Ability {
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
            by: Some(NOW + 30 * DAY),
        };
        for goals in [vec![], vec![goal]] {
            for interruption in [0.0, 0.2] {
                let setting = Setting {
                    at: "review".into(),
                    interruption,
                };
                let short = shortlist(words, 0, &mut |block| {
                    let (probes, places) = probes(block);
                    let choice = brain.next(&probes, &goals, &setting, NOW, 0);
                    Some(named(&choice, &probes, &places))
                });
                let short = short.unwrap();
                assert!(short.len() < words / 2);
                let (few, places) = probes(&short);
                for seed in 0..20 {
                    let all = brain.next(&all_probes, &goals, &setting, NOW, seed);
                    let fewer = brain.next(&few, &goals, &setting, NOW, seed);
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
                let ability = Ability {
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
        let setting = Setting {
            at: "review".into(),
            interruption: 0.0,
        };
        let asked = |brain: &Brain, questions: &[usize]| {
            let (probes, places) = probes(questions);
            let choice = brain.next(&probes, &[], &setting, NOW, 0);
            choice.ask.first().map(|&at| places[at].0)
        };
        let short = shortlist(words, 0, &mut |block| {
            let (probes, places) = probes(block);
            let choice = brain.next(&probes, &[], &setting, NOW, 0);
            Some(named(&choice, &probes, &places))
        });
        let short = short.unwrap();
        for turn in 0..12 {
            let best = asked(&brain, &everything);
            assert!(best.is_some());
            assert_eq!(asked(&brain, &short), best, "after {turn} answers");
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
    fn very_many_equally_good_questions_are_drawn_from_and_not_cut() {
        let draw = |seed| shortlist(5_000, seed, &mut |block| Some(block.to_vec())).unwrap();
        assert_eq!(draw(1).len(), MOST);
        assert_eq!(draw(1), draw(1));
        assert_ne!(draw(1), draw(2));
        assert!(draw(1).last() > Some(&4_000));
    }
}
