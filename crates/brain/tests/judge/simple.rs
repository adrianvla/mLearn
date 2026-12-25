//! Entrants that know nothing, or everything.
use super::{Desk, Planner, Real};
use crate::{
    bench::{Chooser, Forecaster},
    learners::Dice,
};
use mlearn_brain::{Ask, Goal, Probe, Setting};
use mlearn_core::history::Record;

pub struct Constant(pub f64);

impl Forecaster for Constant {
    fn name(&self) -> &str {
        "constant"
    }
    fn take(&mut self, _record: &Record) {}
    fn right(&self, _ask: &Ask, _now: i64) -> f64 {
        self.0
    }
}

pub struct Oracle(pub Real);

impl Forecaster for Oracle {
    fn name(&self) -> &str {
        "oracle"
    }
    fn take(&mut self, _record: &Record) {}
    fn right(&self, ask: &Ask, now: i64) -> f64 {
        (self.0)(ask, now)
    }
}

struct Random(u64);

impl Chooser for Random {
    fn name(&self) -> &str {
        "random"
    }
    fn take(&mut self, _record: &Record) {}
    /// Depends only on the seed and the moment, so asking twice gives the same.
    fn choose(&mut self, probes: &[Probe], _: &[Goal], _: &Setting, now: i64) -> Vec<usize> {
        if probes.is_empty() {
            return Vec::new();
        }
        let mut dice = Dice::new(self.0 ^ now.unsigned_abs(), "random chooser");
        vec![dice.below(probes.len())]
    }
}

/// Always asks one of the probes, each as likely.
pub fn random_chooser(seed: u64) -> Planner {
    Planner::new("random", move |_| Desk {
        chooser: Box::new(Random(seed)),
        right: None,
    })
}
