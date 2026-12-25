//! How many checks tell the one who stopped from the one who lived abroad.
use super::{
    Case, Entrant, asks,
    table::{mean, or_never, table},
};
use crate::learners::{Dice, probes};

const CHECKS: usize = 40;
const REST: usize = 60;
const SHARE: f64 = 0.9;

#[derive(Clone, Debug, PartialEq)]
pub struct Pause {
    pub world: String,
    pub entrant: String,
    /// Checks needed for the one who stopped and the one abroad. `None`: not within 40.
    pub needed: [Option<usize>; 2],
    /// The share of seeds on the right side after 0, 1, 2... checks.
    pub shares: [Vec<f64>; 2],
    /// The real means over the unchecked links before the first check, over all seeds.
    pub real: [f64; 2],
}

/// Per learner of the two, how many seeds were on the right side after each check.
type Near = [Vec<usize>; 2];

pub fn pause(entrants: &[Entrant], stopped: &Case, abroad: &Case, seeds: &[u64]) -> Vec<Pause> {
    let mut near: Vec<Near> = vec![[vec![0; CHECKS + 1], vec![0; CHECKS + 1]]; entrants.len()];
    let mut real = [Vec::new(), Vec::new()];
    for &seed in seeds {
        run(entrants, [stopped, abroad], seed, &mut near, &mut real);
    }
    let real = real.map(|means| mean(&means));
    let result = |(entrant, near): (&Entrant, Near)| {
        let share = |count: usize| count as f64 / seeds.len() as f64;
        let shares = near.map(|counts| counts.into_iter().map(share).collect::<Vec<_>>());
        let first = |shares: &Vec<f64>| {
            let low = shares.iter().rposition(|share| *share < SHARE - 1e-9);
            low.map_or(Some(0), |at| (at < CHECKS).then_some(at + 1))
        };
        Pause {
            world: stopped.world.clone(),
            entrant: entrant.name.clone(),
            needed: [first(&shares[0]), first(&shares[1])],
            shares,
            real,
        }
    };
    entrants.iter().zip(near).map(result).collect()
}

fn run(
    entrants: &[Entrant],
    cases: [&Case; 2],
    seed: u64,
    near: &mut [Near],
    real: &mut [Vec<f64>; 2],
) {
    let mut seats = cases.map(|case| (case.make)(seed));
    let mut models = seats.each_ref().map(|seat| {
        let made = entrants.iter().map(|entrant| (entrant.make)(seat));
        made.collect::<Vec<_>>()
    });
    let pasts = seats.each_mut().map(|seat| seat.learner.past());
    assert!(pasts[0] == pasts[1], "both must have the same past");
    for record in &pasts[0] {
        let each = models.iter_mut().flatten();
        each.for_each(|model| model.take(record));
    }
    let map = seats[0].learner.map().clone();
    let mut links = asks::asked(&map, &pasts[0]);
    Dice::new(seed, "pause").shuffle(&mut links);
    assert!(links.len() >= CHECKS + REST, "the past is too short");
    let probes: Vec<_> = links.iter().map(|link| probes::typed(&map, link)).collect();
    let (checks, rest) = (&probes[..CHECKS], CHECKS..CHECKS + REST);
    for done in 0..=CHECKS {
        let now = seats[0].start + done as i64 * 30_000;
        let truths = seats.each_ref().map(|seat| {
            let each = links[rest.clone()].iter();
            let each = each.map(|link| seat.learner.truth(link, now));
            mean(&each.collect::<Vec<_>>())
        });
        for side in 0..2 {
            if done == 0 {
                real[side].push(truths[side]);
            }
            for (model, near) in models[side].iter().zip(near.iter_mut()) {
                let each = probes[rest.clone()].iter();
                let each = each.map(|probe| model.right(&probe.ask, now));
                let guess = mean(&each.collect::<Vec<_>>());
                let is_near = (guess - truths[side]).abs() < (guess - truths[1 - side]).abs();
                near[side][done] += usize::from(is_near);
            }
            if let Some(probe) = checks.get(done) {
                let (record, _) = seats[side].learner.answer(&[probe], &asks::checked(), now);
                let each = models[side].iter_mut();
                each.for_each(|model| model.take(&record));
            }
        }
    }
}

pub fn pauses_table(rows: &[Pause]) -> String {
    let row = |row: &Pause| {
        vec![
            row.world.clone(),
            row.entrant.clone(),
            or_never(row.needed[0]),
            or_never(row.needed[1]),
            format!("{:.2}", row.real[0]),
            format!("{:.2}", row.real[1]),
        ]
    };
    let rows: Vec<_> = rows.iter().map(row).collect();
    let head = [
        "world",
        "entrant",
        "checks: stopped",
        "checks: abroad",
        "real: stopped",
        "real: abroad",
    ];
    table(&head, &rows)
}
