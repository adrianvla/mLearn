//! The histories: readable, ordered, complete, and decided by the seed alone.
use super::spread;
use crate::{
    bench::Learner,
    learners::{self, Kind, Player, USUAL, World, cast, probes},
};
use mlearn_brain::Moment;
use mlearn_core::{
    Environment,
    history::{Act, Change, Event, Judge, Need, Record, Response, Share, Way},
};
use std::collections::{BTreeMap, BTreeSet};

/// What a history contains, by name.
fn contents(past: &[Record]) -> BTreeSet<&'static str> {
    let mut found = BTreeSet::new();
    for record in past {
        match &record.event {
            Event::Answer(answer) => {
                for share in answer
                    .aid
                    .iter()
                    .flatten()
                    .flat_map(|aid| aid.gives.values())
                {
                    found.insert(match share {
                        Share::Part => "half a hint",
                        Share::All => "given away",
                    });
                }
                if answer.parts.len() > 1 {
                    found.insert("several parts");
                }
                for part in &answer.parts {
                    found.insert(match part.need {
                        Need::Link(_) => "one link",
                        Need::All(_) => "joint",
                        Need::Any(_) => "alternatives",
                    });
                    found.insert(match part.judge {
                        Judge::Check => "checked",
                        Judge::Learner => "self-rated",
                        Judge::Outside => "outside",
                    });
                    match part.how.as_ref().map(|how| how.way) {
                        Some(Way::WorkedOut) => found.insert("worked out"),
                        Some(Way::Lucky) => found.insert("lucky"),
                        Some(Way::Remembered) | None => false,
                    };
                }
                if let Some(Response::Chose { options, .. }) = &answer.resp {
                    let with_link = options.iter().filter(|option| option.link.is_some());
                    if with_link.count() > 1 {
                        found.insert("lures");
                    }
                }
            }
            Event::Met(met) => {
                for act in &met.acts {
                    match act {
                        Act::Hover { .. } => found.insert("hover"),
                        Act::Open { .. } => found.insert("look-up"),
                        Act::Replay { .. } => false,
                    };
                }
            }
            Event::Edit(edit) => {
                match edit.change {
                    Change::Undo => found.insert("undone"),
                    Change::Replace { .. } => found.insert("corrected"),
                    Change::Choose { .. } | Change::Erase => false,
                };
            }
            Event::Say(_) | Event::Pick(_) | Event::Sync(_) | Event::Def(_) => {}
        }
    }
    found
}

fn check_records<'a>(past: impl Iterator<Item = &'a Record>) {
    for record in past {
        let text = record.event.to_text().expect("it can be stored");
        assert_eq!(Event::parse(&text).as_ref(), Ok(&record.event));
    }
}

/// Ids are unique, moments never go back, and every device counts up.
fn check_order(past: &[Record]) {
    let ids: BTreeSet<_> = past.iter().map(|record| &record.id).collect();
    assert_eq!(ids.len(), past.len());
    let (mut counts, mut last) = (BTreeMap::new(), 0);
    for record in past {
        if let Some(stamp) = record.event.stamp() {
            let before = counts.insert(stamp.by.clone(), stamp.c).unwrap_or(0);
            assert!(stamp.c > before);
        }
        if !matches!(record.event, Event::Def(_)) {
            let moment = record.event.moment(|_| false);
            assert!(moment >= last);
            last = moment;
        }
    }
}

#[test]
fn every_history_is_readable_and_full_of_life() {
    let kinds: BTreeSet<Kind> = cast().into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(kinds, BTreeSet::from(Kind::ALL));
    let found = spread(cast().len(), |at| {
        let (world, kind) = cast()[at];
        let mut player = Player::new(world, kind, 1, USUAL);
        assert_eq!(player.name(), kind.name());
        let past = player.past();
        check_records(past.iter());
        check_order(&past);
        let probe = probes::typed(player.map(), &player.map().inferences[0].to);
        let review = Moment {
            environment: Environment::Review,
            interruption: 0.0,
        };
        let (record, minutes) = player.answer(&[&probe], &review, player.start());
        check_records([&record].into_iter());
        assert!(minutes > 0.0);
        contents(&past)
    });
    let wanted = [
        "alternatives",
        "checked",
        "corrected",
        "given away",
        "half a hint",
        "hover",
        "joint",
        "look-up",
        "lucky",
        "lures",
        "one link",
        "outside",
        "self-rated",
        "several parts",
        "undone",
        "worked out",
    ];
    for ((world, kind), found) in cast().into_iter().zip(&found) {
        // Little of this can be expected in one life where it never works.
        let rare = ["worked out", "undone", "corrected"];
        let missing = wanted.iter().filter(|thing| !found.contains(*thing));
        let missing: Vec<_> = missing.filter(|thing| !rare.contains(thing)).collect();
        assert!(missing.is_empty(), "{world:?} {kind:?} lacks {missing:?}");
    }
    let all: BTreeSet<&str> = found.into_iter().flatten().collect();
    assert_eq!(all, BTreeSet::from(wanted));
}

#[test]
fn the_seed_decides_everything() {
    let past = |kind, seed| Player::new(World::Dune, kind, seed, USUAL).past();
    assert!(past(Kind::Rushed, 1) == past(Kind::Rushed, 1));
    assert!(past(Kind::Rushed, 1) != past(Kind::Rushed, 2));
}

#[test]
fn the_big_history_is_big() {
    let (map, past) = learners::big(1);
    let answers = past
        .iter()
        .filter(|record| matches!(record.event, Event::Answer(_)));
    assert_eq!(answers.count(), 140_000);
    assert!((19_000..21_000).contains(&map.links.len()));
    check_order(&past);
    check_records(past.iter().step_by(100));
}
