//! Lets every entrant forecast the same checks.
use super::{Case, Entrant, asks};
use crate::learners::{DAY, Dice};
use mlearn_core::history::LinkEnd;

const DAYS: [i64; 6] = [0, 1, 3, 7, 14, 30];
const EACH: usize = 20;
/// This many checks count as "after the break".
const BACK: usize = 30;

/// One check, with the forecast of each entrant from before the answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub world: String,
    pub learner: String,
    pub seed: u64,
    pub right: bool,
    /// Among the first after a six-month break.
    pub back: bool,
    pub forecasts: Vec<f64>,
}

pub fn course(entrants: &[Entrant], cases: &[Case], seeds: &[u64]) -> Vec<Checked> {
    let mut found = Vec::new();
    for case in cases {
        for &seed in seeds {
            run(entrants, case, seed, &mut found);
        }
    }
    found
}

fn run(entrants: &[Entrant], case: &Case, seed: u64, found: &mut Vec<Checked>) {
    let mut seat = (case.make)(seed);
    let made = entrants.iter().map(|entrant| (entrant.make)(&seat));
    let mut models: Vec<_> = made.collect();
    let past = seat.learner.past();
    for record in &past {
        models.iter_mut().for_each(|model| model.take(record));
    }
    let map = seat.learner.map().clone();
    let asked = asks::asked(&map, &past);
    let all: Vec<LinkEnd> = map.links.keys().cloned().collect();
    let mut dice = Dice::new(seed, &format!("course {} {}", case.world, case.learner));
    let mut done = 0;
    for day in DAYS {
        let mut now = seat.start + day * DAY;
        for _ in 0..EACH {
            let probe = asks::check(&map, &asked, &all, &mut dice);
            let mut forecasts = Vec::new();
            for model in &models {
                let chance = model.right(&probe.ask, now);
                let is_chance = (0.0..=1.0).contains(&chance);
                let (who, whom) = (model.name(), seat.learner.name());
                assert!(is_chance, "{who} forecast {chance} for {whom}");
                forecasts.push(chance);
            }
            let (record, minutes) = seat.learner.answer(&[&probe], &asks::checked(), now);
            models.iter_mut().for_each(|model| model.take(&record));
            now += (minutes * 60_000.0) as i64 + 1_000;
            if let Some(right) = asks::right(&record) {
                found.push(Checked {
                    world: case.world.clone(),
                    learner: case.learner.clone(),
                    seed,
                    right,
                    back: seat.has_break && done < BACK,
                    forecasts,
                });
            }
            done += 1;
        }
    }
}
