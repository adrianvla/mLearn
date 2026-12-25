//! How soon a planted mix-up is named, and what is named without reason.
use super::{
    Case, Entrant, asks,
    table::{mean, or_never, table},
};
use crate::{
    bench::Forecaster,
    learners::{Dice, probes},
};
use mlearn_core::history::{Event, Got, LinkEnd, Record};

const LIVE: usize = 40;
type Two = (LinkEnd, LinkEnd);

#[derive(Clone, Debug, PartialEq)]
pub struct MixUp {
    pub world: String,
    pub learner: String,
    pub entrant: String,
    /// Per seed, the misses until the planted pair was named. Empty: none was planted.
    pub misses: Vec<Option<usize>>,
    /// Wrong pairs named at the end, on average per learner.
    pub wrong: f64,
}

impl MixUp {
    pub fn found(&self) -> f64 {
        let found = self.misses.iter().flatten().count();
        found as f64 / self.misses.len().max(1) as f64
    }

    /// `None`: not found in half of the seeds.
    pub fn median(&self) -> Option<usize> {
        let each = self.misses.iter().map(|n| n.unwrap_or(usize::MAX));
        let mut all: Vec<usize> = each.collect();
        all.sort_unstable();
        let middle = all.get(all.len() / 2).copied();
        middle.filter(|&count| count < usize::MAX)
    }
}

fn is_same(one: &Two, other: &Two) -> bool {
    one == other || (one.0 == other.1 && one.1 == other.0)
}

fn is_miss(record: &Record, pair: &Two) -> bool {
    let Event::Answer(answer) = &record.event else {
        return false;
    };
    let about = |link: &LinkEnd| *link == pair.0 || *link == pair.1;
    let mut wrong = answer.parts.iter().filter(|part| part.got == Got::Wrong);
    wrong.any(|part| part.need.uses().iter().any(|link| about(&link.of)))
}

struct Watch {
    model: Box<dyn Forecaster>,
    planted: Option<Two>,
    seen: usize,
    found: Option<usize>,
}

impl Watch {
    fn take(&mut self, record: &Record, now: i64) {
        self.model.take(record);
        let Some(pair) = &self.planted else { return };
        if self.found.is_none() && is_miss(record, pair) {
            self.seen += 1;
            let named = self.model.mix_ups(now);
            if named.iter().any(|named| is_same(named, pair)) {
                self.found = Some(self.seen);
            }
        }
    }
}

pub fn mix_ups(entrant: &Entrant, case: &Case, seeds: &[u64]) -> MixUp {
    let (mut misses, mut wrong) = (Vec::new(), Vec::new());
    for &seed in seeds {
        let (found, false_alarms) = run(entrant, case, seed);
        misses.extend(found);
        wrong.push(false_alarms as f64);
    }
    MixUp {
        world: case.world.clone(),
        learner: case.learner.clone(),
        entrant: entrant.name.clone(),
        misses,
        wrong: mean(&wrong),
    }
}

/// The misses until it was named, if a pair was planted, and the wrong pairs named.
fn run(entrant: &Entrant, case: &Case, seed: u64) -> (Option<Option<usize>>, usize) {
    let mut seat = (case.make)(seed);
    let mut watch = Watch {
        model: (entrant.make)(&seat),
        planted: seat.planted.clone(),
        seen: 0,
        found: None,
    };
    let past = seat.learner.past();
    for record in &past {
        watch.take(record, record.event.moment(|_| false));
    }
    let map = seat.learner.map().clone();
    let known = asks::asked(&map, &past);
    let mut dice = Dice::new(seed, "mix-ups");
    let mut now = seat.start;
    for turn in 0..LIVE {
        if watch.found.is_some() {
            break;
        }
        let probe = match &watch.planted {
            Some((one, other)) => {
                let is_even = turn % 2 == 0;
                let (link, lure) = if is_even { (one, other) } else { (other, one) };
                if turn % 4 < 2 {
                    probes::typed(&map, link)
                } else {
                    probes::choice(&map, link, 4, vec![lure.clone()])
                }
            }
            None => asks::check(&map, &known, &known, &mut dice),
        };
        let (record, minutes) = seat.learner.answer(&[&probe], &asks::checked(), now);
        watch.take(&record, now);
        now += (minutes * 60_000.0) as i64 + 1_000;
    }
    let named = watch.model.mix_ups(now);
    let is_real = |pair: &Two| seat.mixed.iter().any(|mixed| is_same(mixed, pair));
    let wrong = named.iter().filter(|pair| !is_real(pair)).count();
    (seat.planted.is_some().then_some(watch.found), wrong)
}

pub fn mix_ups_table(rows: &[MixUp]) -> String {
    let row = |row: &MixUp| {
        let planted = !row.misses.is_empty();
        let or_none = |text: String| if planted { text } else { "-".to_owned() };
        vec![
            row.world.clone(),
            row.learner.clone(),
            row.entrant.clone(),
            or_none(format!("{:.2}", row.found())),
            or_none(or_never(row.median())),
            format!("{:.2}", row.wrong),
        ]
    };
    let rows: Vec<_> = rows.iter().map(row).collect();
    let head = [
        "world",
        "learner",
        "entrant",
        "found",
        "after misses",
        "wrong pairs",
    ];
    table(&head, &rows)
}
