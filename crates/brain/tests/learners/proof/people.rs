//! The learners and worlds are what their descriptions say.
use super::{mean, of_kind};
use crate::{
    bench::Learner,
    learners::{Again, Bent, Contact, DAY, Dice, Kind, Player, Trace, USUAL, World, probes},
};
use mlearn_brain::Moment;
use mlearn_core::{
    Environment,
    history::{Event, Got, Judge, Response},
};
use std::collections::BTreeSet;

#[test]
fn twins_differ_only_in_luck() {
    for &world in Kind::TwinOne.worlds() {
        let mut one = Player::new(world, Kind::TwinOne, 3, USUAL);
        let mut other = Player::new(world, Kind::TwinOther, 3, USUAL);
        assert_eq!(one.nature(), other.nature());
        assert_eq!(one.map(), other.map());
        assert!(one.past() != other.past());
    }
}

#[test]
fn the_same_past_ends_differently_abroad() {
    for &world in Kind::Stopped.worlds() {
        let real = |kind| {
            let mut player = Player::new(world, kind, 2, USUAL);
            let past = player.past();
            let links = player.map().links.keys();
            let now = player.start();
            let real = mean(links.map(|link| player.truth(link, now)));
            (past, player.nature(), real)
        };
        let (stopped, abroad) = (real(Kind::Stopped), real(Kind::Abroad));
        assert!(stopped.0 == abroad.0);
        assert_eq!(stopped.1, abroad.1);
        assert!(abroad.2 > stopped.2 + 0.15, "{world:?}");
    }
}

#[test]
fn the_ear_learner_cannot_read() {
    for &world in Kind::Ear.worlds() {
        let mut player = Player::new(world, Kind::Ear, 1, USUAL);
        player.past();
        let start = player.start();
        let check = Moment {
            environment: Environment::Assessment,
            interruption: 0.0,
        };
        let share = |kinds: &[&str]| {
            let right = of_kind(&player, kinds).into_iter().map(|link| {
                let probe = probes::typed(player.map(), &link);
                let (record, _) = player.clone().answer(&[&probe], &check, start);
                let Event::Answer(answer) = record.event else {
                    panic!("an encounter gives an answer")
                };
                f64::from(u8::from(answer.parts[0].got == Got::Right))
            });
            mean(right)
        };
        let (heard, read) = (share(&["heard"]), share(&["read", "voiced"]));
        assert!(heard > 0.45 && read < 0.15, "{world:?}: {heard} {read}");
    }
}

#[test]
fn rushed_ratings_say_known_when_it_is_not() {
    let mut player = Player::new(World::Dune, Kind::Rushed, 1, USUAL);
    let (mut rated, mut checked) = (Vec::new(), Vec::new());
    for record in player.past() {
        let Event::Answer(answer) = &record.event else {
            continue;
        };
        let [part] = answer.parts.as_slice() else {
            continue;
        };
        let right = f64::from(u8::from(part.got == Got::Right));
        match part.judge {
            Judge::Learner => {
                assert_eq!(answer.ms.as_ref().map(|ms| ms.answered), Some(300));
                rated.push(right);
            }
            Judge::Check => checked.push(right),
            Judge::Outside => {}
        }
    }
    // The slips are not yet corrected here.
    assert!(mean(rated) > 0.95);
    assert!(mean(checked) < 0.8);
}

#[test]
fn the_signer_neither_reads_nor_hears() {
    let player = Player::new(World::Amber, Kind::Signer, 1, USUAL);
    let kinds: BTreeSet<_> = player
        .map()
        .links
        .values()
        .map(|link| &*link.kind)
        .collect();
    assert!(kinds.is_disjoint(&BTreeSet::from([
        "heard", "said", "read", "voiced", "piece"
    ])));
    let mut player = player;
    let at_once = player.past().into_iter().any(|record| {
        let Event::Answer(answer) = record.event else {
            return false;
        };
        let Some(Response::Made(made)) = answer.resp else {
            return false;
        };
        let channels: BTreeSet<_> = made.iter().map(|shown| &shown.ch).collect();
        channels.len() > 1 && made.iter().all(|shown| shown.span == made[0].span)
    });
    assert!(at_once);
}

#[test]
fn worlds_forget_differently() {
    let bent = Bent {
        learn: 1.0,
        fade: 1.0,
        soon: 0.0,
    };
    // The mean chance some days after five successes on the given days.
    let left = |world: World, on: [i64; 5], after: i64, crowd: f64| {
        mean((0..200).map(|seed| {
            let (mut trace, mut dice) = (Trace::default(), Dice::new(seed, "test"));
            world.contact(
                &mut trace,
                bent,
                Contact::Shown,
                (0.0, on[0] * DAY),
                &mut dice,
            );
            for day in on {
                let when = (0.0, day * DAY + DAY / 4);
                world.contact(&mut trace, bent, Contact::Managed, when, &mut dice);
            }
            let now = (on[4] + after) * DAY + DAY / 4;
            world.remembers(&trace, bent, crowd, now)
        }))
    };
    let (massed, spaced) = ([100; 5], [70, 72, 77, 85, 100]);
    for world in World::ALL {
        let fades = left(world, massed, 1, 0.0) - left(world, massed, 180, 0.0);
        let crowded_out = left(world, massed, 1, 0.0) - left(world, massed, 1, 40.0);
        if world == World::Cobalt {
            assert!(fades.abs() < 1e-9 && crowded_out > 0.3);
        } else {
            assert!(
                fades > 0.1 && crowded_out.abs() < 1e-9,
                "{world:?}: {fades}"
            );
        }
        let helps = left(world, spaced, 60, 0.0) - left(world, massed, 60, 0.0);
        let spacing_matters = matches!(world, World::Amber | World::Ember);
        assert_eq!(helps > 0.15, spacing_matters, "{world:?}: {helps}");
    }
    let years = |world| left(world, spaced, 5_000, 0.0);
    assert!(years(World::Amber) < 0.01);
    assert!(years(World::Birch) > 0.02 && years(World::Birch) < 0.5);
    assert!(years(World::Ember) > 0.5);
}

#[test]
fn another_try_on_the_same_day_does_what_the_world_says() {
    let left = |again: Again, kind: &str, half: usize, tries: i64| {
        let world = World::Spaced(again);
        let bent = Bent {
            learn: 1.0,
            fade: 1.0,
            soon: world.soon(kind)[half],
        };
        let (mut trace, mut dice) = (Trace::default(), Dice::new(1, "test"));
        let mut contact = |contact, minute: i64| {
            let when = (0.0, DAY / 2 + minute * 60_000);
            world.contact(&mut trace, bent, contact, when, &mut dice);
        };
        contact(Contact::Shown, 0);
        (1..=tries).for_each(|minute| contact(Contact::Managed, minute));
        world.remembers(&trace, bent, 0.0, 10 * DAY)
    };
    for again in Again::ALL {
        let gains = ["heard", "read"]
            .map(|kind| [0, 1].map(|half| left(again, kind, half, 1) - left(again, kind, half, 0)));
        let much = |gain: f64| gain > 0.08;
        let is_as_said = match again {
            Again::Flint => gains.as_flattened().iter().all(|gain| much(*gain)),
            Again::Gneiss => gains
                .as_flattened()
                .iter()
                .all(|gain| *gain > 0.02 && !much(*gain)),
            Again::Heath => gains.as_flattened().iter().all(|gain| gain.abs() < 0.001),
            Again::Islet => gains.as_flattened().iter().all(|gain| *gain < -0.02),
            Again::Jade => gains
                .iter()
                .all(|[early, late]| early.abs() < 0.001 && much(*late)),
            Again::Kelp => gains
                .iter()
                .all(|[early, late]| much(*early) && *late < -0.02),
            Again::Loam => much(gains[0][0]) && gains[1][0].abs() < 0.001,
        };
        assert!(is_as_said, "{again:?}: {gains:?}");
        let after = [0, 1, 2, 3, 4].map(|tries| left(again, "heard", 0, tries));
        let adds: Vec<f64> = after
            .windows(2)
            .map(|two| (two[1] - two[0]).abs())
            .collect();
        let is_less = adds.windows(2).all(|two| two[1] < two[0] || two[0] < 0.001);
        assert!(is_less, "{again:?}: every further try adds less: {adds:?}");
    }
}
