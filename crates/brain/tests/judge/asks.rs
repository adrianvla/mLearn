//! What the judge asks, built only from the map and the past.
use crate::learners::{CHECKED, Dice, probes};
use mlearn_brain::{Map, Probe, Setting};
use mlearn_core::history::{Event, Got, Judge, LinkEnd, Record, Share};
use std::collections::BTreeSet;

pub fn checked() -> Setting {
    Setting {
        at: CHECKED.to_owned(),
        interruption: 0.0,
    }
}

/// Links the learner was asked about, by their present name.
pub fn asked(map: &Map, past: &[Record]) -> Vec<LinkEnd> {
    let mut found = BTreeSet::new();
    for record in past {
        if let Event::Answer(answer) = &record.event {
            for link in answer.parts.iter().flat_map(|part| part.need.uses()) {
                if map.links.contains_key(&link.of) {
                    found.insert(link.of.clone());
                }
            }
        }
    }
    found.into_iter().collect()
}

/// Whether a checked answer was right. `None`: it does not score.
pub fn right(record: &Record) -> Option<bool> {
    let Event::Answer(answer) = &record.event else {
        return None;
    };
    let scores = |got| matches!(got, Got::Right | Got::Part | Got::Wrong);
    let mut parts = answer.parts.iter();
    let all_score = parts.all(|part| part.judge == Judge::Check && scores(part.got));
    let all_right = answer.parts.iter().all(|part| part.got == Got::Right);
    (all_score && !answer.parts.is_empty()).then_some(all_right)
}

pub fn pick<'a, T>(dice: &mut Dice, items: &'a [T]) -> &'a T {
    &items[dice.below(items.len())]
}

/// Four options; the wrong ones are of the same kind.
pub fn choice(map: &Map, link: &LinkEnd, dice: &mut Dice) -> Probe {
    let kind = &map.links[link].kind;
    let same = map.links.iter();
    let same = same.filter(|(other, ability)| *other != link && ability.kind == *kind);
    let mut lures: Vec<_> = same.map(|(other, _)| other.clone()).collect();
    dice.shuffle(&mut lures);
    lures.truncate(3);
    probes::choice(map, link, 4, lures)
}

/// The mix of question types described at the top of the judge.
pub fn check(map: &Map, asked: &[LinkEnd], all: &[LinkEnd], dice: &mut Dice) -> Probe {
    let from = if dice.chance(0.8) { asked } else { all };
    let link = pick(dice, from).clone();
    match dice.unit() {
        ..0.55 => probes::typed(map, &link),
        ..0.75 => choice(map, &link, dice),
        ..0.85 => probes::with_help(probes::typed(map, &link), &link, Share::Part),
        ..0.95 => {
            let other = pick(dice, asked).clone();
            if other == link {
                return probes::typed(map, &link);
            }
            probes::joint(map, &[link, other])
        }
        _ => probes::either(map, pick(dice, &map.inferences)),
    }
}
