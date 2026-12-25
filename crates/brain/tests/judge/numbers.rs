//! What a forecaster says about how someone learns.
use super::{Case, Entrant};
use std::collections::BTreeMap;

type Numbers = BTreeMap<String, (f64, f64)>;

/// How many shared numbers differ by more than two combined standard errors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moved {
    pub compared: usize,
    pub differing: usize,
    /// How many seeds were run, and in how many at least one number differs.
    pub seeds: usize,
    pub seeds_differing: usize,
}

impl Moved {
    /// `None`: the forecaster keeps no numbers.
    pub fn share(&self) -> Option<f64> {
        (self.compared > 0).then(|| self.differing as f64 / self.compared as f64)
    }

    fn add(&mut self, one: &Numbers, other: &Numbers) {
        let before = self.differing;
        for (name, (value, error)) in one {
            let Some((other, other_error)) = other.get(name) else {
                continue;
            };
            self.compared += 1;
            let is_far = (value - other).abs() > 2.0 * error.hypot(*other_error);
            self.differing += usize::from(is_far);
        }
        self.seeds += 1;
        self.seeds_differing += usize::from(self.differing > before);
    }
}

/// The numbers halfway through the past and at its end.
fn numbers(entrant: &Entrant, case: &Case, seed: u64) -> (Numbers, Numbers) {
    let mut seat = (case.make)(seed);
    let mut model = (entrant.make)(&seat);
    let mut before = None;
    for record in seat.learner.past() {
        if before.is_none() && record.event.moment(|_| false) >= seat.turn {
            before = Some(model.numbers(seat.turn));
        }
        model.take(&record);
    }
    (before.unwrap_or_default(), model.numbers(seat.start))
}

/// Two people who are the same but for their luck.
pub fn identical(entrant: &Entrant, one: &Case, other: &Case, seeds: &[u64]) -> Moved {
    let mut moved = Moved::default();
    for &seed in seeds {
        let (_, one) = numbers(entrant, one, seed);
        let (_, other) = numbers(entrant, other, seed);
        moved.add(&one, &other);
    }
    moved
}

/// One person, halfway through the past and at its end.
pub fn change(entrant: &Entrant, case: &Case, seeds: &[u64]) -> Moved {
    let mut moved = Moved::default();
    for &seed in seeds {
        let (before, after) = numbers(entrant, case, seed);
        moved.add(&before, &after);
    }
    moved
}
