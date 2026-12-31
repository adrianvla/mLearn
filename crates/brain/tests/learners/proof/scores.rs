//! The judge of forecasts, with entrants too simple to be models.
use super::{find, spread};
use crate::{
    bench::{Forecaster, Learner},
    judge::{
        self, Checked, Entrant, both, cases, chances, change, course, identical, mix_ups,
        mix_ups_table, pause, pauses_table, quality, quality_table,
    },
    learners::{Kind, Player, USUAL, World, cast},
};
use mlearn_brain::Ask;
use mlearn_core::history::{Event, Got, LinkEnd, Need, Record, Response};
use std::collections::BTreeMap;

/// Every learner in every world, with an entrant that knows nothing and one that knows all.
fn all_checks() -> (Vec<Entrant>, Vec<Checked>) {
    let entrants = || vec![Entrant::constant(0.5), Entrant::oracle()];
    let found = spread(cast().len(), |at| {
        let case = cases(USUAL).swap_remove(at);
        course(&entrants(), &[case], &[1, 2, 3])
    });
    (entrants(), found.into_iter().flatten().collect())
}

#[test]
fn the_oracle_is_honest_and_the_constant_loses() {
    let (entrants, checks) = all_checks();
    assert_eq!(checks.len(), cast().len() * 3 * 120);
    let honest = chances(&checks, 1, |_| true);
    println!("{}", honest.table());
    assert!(honest.gap <= judge::HONEST);
    for world in World::ALL {
        let here = chances(&checks, 1, |check| check.world == world.name());
        assert!(here.gap <= judge::HONEST_WORLD, "{}", here.table());
    }
    let back = chances(&checks, 1, |check| check.back);
    assert_eq!(
        back.bins.iter().map(|bin| bin.count).sum::<usize>(),
        8 * 3 * 30
    );
    assert!(back.gap <= judge::HONEST_BACK, "{}", back.table());
    assert!(chances(&checks, 0, |_| true).gap > judge::HONEST);

    let rows = quality(&checks, &entrants, "oracle");
    println!("{}", quality_table(&rows));
    for row in rows.iter().filter(|row| row.learner == "all") {
        assert_eq!(row.is_worse(), row.entrant != "oracle", "{}", row.world);
        assert!(!row.is_better());
        assert_eq!(row.brier_gap.0 > 0.0, row.entrant != "oracle");
    }
    let rows = quality(&checks, &entrants, "always 0.5");
    let mut oracles = rows
        .iter()
        .filter(|row| row.entrant == "oracle" && row.learner == "all");
    assert!(oracles.all(judge::Quality::is_better));
}

#[test]
fn only_the_oracle_tells_the_break_apart() {
    let worlds = Kind::Stopped.worlds();
    let rows = spread(worlds.len(), |at| {
        let cases = cases(USUAL);
        let pairs = both(&cases, "stopped", "abroad");
        let entrants = [Entrant::constant(0.5), Entrant::oracle()];
        pause(&entrants, pairs[at].0, pairs[at].1, &[1, 2, 3])
    });
    let rows: Vec<_> = rows.into_iter().flatten().collect();
    println!("{}", pauses_table(&rows));
    for row in rows {
        let is_oracle = row.entrant == "oracle";
        let told = row.needed.iter().flatten().count() == 2;
        assert_eq!(told, is_oracle, "{}", row.world);
        assert!(!is_oracle || row.needed == [Some(0); 2]);
    }
}

/// Names whatever wrong option was picked, and keeps one number that moves and one that does not.
#[derive(Default)]
struct Noticer {
    taken: f64,
    pairs: Vec<(LinkEnd, LinkEnd)>,
}

impl Forecaster for Noticer {
    fn name(&self) -> &str {
        "noticer"
    }
    fn take(&mut self, record: &Record) {
        self.taken += 1.0;
        let Event::Answer(answer) = &record.event else {
            return;
        };
        let (Some(Response::Chose { options, chosen }), [part]) =
            (&answer.resp, answer.parts.as_slice())
        else {
            return;
        };
        let picked = chosen.and_then(|at| options[at.get() as usize - 1].link.clone());
        if let (Got::Wrong, Need::Link(asked), Some(picked)) = (part.got, &part.need, picked) {
            self.pairs.push((asked.of.clone(), picked));
        }
    }
    fn right(&self, _ask: &Ask, _now: i64) -> f64 {
        0.5
    }
    fn numbers(&self, _now: i64) -> BTreeMap<String, (f64, f64)> {
        let numbers = [("fixed", (1.0, 0.1)), ("taken", (self.taken, 0.1))];
        numbers
            .map(|(name, number)| (name.to_owned(), number))
            .into()
    }
    fn mix_ups(&self, _now: i64) -> Vec<(LinkEnd, LinkEnd)> {
        self.pairs.clone()
    }
}

fn noticer() -> Entrant {
    Entrant::new("noticer", |_| Box::new(Noticer::default()))
}

#[test]
fn a_planted_mix_up_shows_and_is_found() {
    let seeds = [1, 2, 3];
    for &world in Kind::MixedUp.worlds() {
        let player = Player::new(world, Kind::MixedUp, 1, USUAL);
        let (one, other) = player.planted().expect("a pair is planted");
        let listed = |confusion: &mlearn_brain::Confusion| {
            let links = [&confusion.one, &confusion.other];
            links.contains(&&one) || links.contains(&&other)
        };
        assert!(!player.map().confusions.iter().any(listed));
    }
    let cases = cases(USUAL);
    let planted = find(&cases, "amber", "mixed up");
    let found = mix_ups(&noticer(), planted, &seeds);
    let blind = mix_ups(&Entrant::constant(0.5), planted, &seeds);
    let without = mix_ups(&noticer(), find(&cases, "amber", "twin one"), &seeds);
    println!(
        "{}",
        mix_ups_table(&[found.clone(), blind.clone(), without.clone()])
    );
    assert_eq!((found.misses.len(), found.found()), (3, 1.0));
    assert!(found.median().is_some_and(|misses| misses > 0));
    assert_eq!(
        (blind.found(), blind.median(), blind.wrong),
        (0.0, None, 0.0)
    );
    // Naming every wrong pick finds the pair and pays for it with false alarms.
    assert!(without.misses.is_empty() && without.wrong > 1.0);
}

#[test]
fn numbers_are_compared_within_their_errors() {
    let cases = cases(USUAL);
    let twins = both(&cases, "twin one", "twin other");
    let (one, other) = twins[0];
    let moved = change(&noticer(), one, &[1, 2]);
    assert_eq!((moved.share(), moved.seeds_differing), (Some(0.5), 2));
    let same = identical(&noticer(), one, one, &[1, 2]);
    assert_eq!((same.compared, same.differing), (4, 0));
    let apart = identical(&noticer(), one, other, &[1, 2]);
    assert!(apart.differing <= 2);
    let silent = identical(&Entrant::constant(0.5), one, other, &[1]);
    assert_eq!(silent.share(), None);
}
