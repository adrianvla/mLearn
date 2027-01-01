//! What made-up learners, the models and the judge agree on. The learners are written
//! without seeing a model; the models are written without seeing the hidden worlds.
#[allow(dead_code, reason = "each program compares its own choice of them")]
pub mod models;
#[allow(dead_code, reason = "each program compares its own choice of them")]
pub mod rules;
mod spread;

pub use spread::spread;

use mlearn_brain::{Ask, Goal, Map, Moment, Probe};
use mlearn_core::history::{LinkEnd, Record};
use std::collections::BTreeMap;

/// Something that forecasts answers. It sees every event once, in the order it is given.
pub trait Forecaster {
    fn name(&self) -> &str;
    fn take(&mut self, record: &Record);
    /// The chance that a *checked* answer to `ask` is right at `now` (milliseconds).
    fn right(&self, ask: &Ask, now: i64) -> f64;
    /// What it has learned about how this learner learns, by name: the number and its
    /// standard error. Empty: it keeps none.
    fn numbers(&self, _now: i64) -> BTreeMap<String, (f64, f64)> {
        BTreeMap::new()
    }
    /// The links it says this learner takes for each other, the surest first.
    fn mix_ups(&self, _now: i64) -> Vec<(LinkEnd, LinkEnd)> {
        Vec::new()
    }
}

/// Something that decides what to ask.
pub trait Chooser {
    fn name(&self) -> &str;
    fn take(&mut self, record: &Record);
    /// Positions in `probes` to ask together as one encounter. Empty: ask nothing.
    fn choose(&mut self, probes: &[Probe], goals: &[Goal], at: &Moment, now: i64) -> Vec<usize>;
    /// What it has found out about soon tries for a kind of link, if it learns that: by how much one
    /// makes a memory last longer, in steps of e, with its standard error.
    fn soon(&self, _kind: &str) -> Option<(f64, f64)> {
        None
    }
}

/// A made-up learner in a made-up world.
pub trait Learner {
    fn name(&self) -> &str;
    /// What the package would say. It may be incomplete or wrong about this learner.
    fn map(&self) -> &Map;
    /// Everything that happened before `answer` is first called, oldest first.
    fn past(&mut self) -> Vec<Record>;
    /// Asks these probes as one encounter. Returns the saved answer and the minutes it took,
    /// and changes the learner as a real encounter would.
    fn answer(&mut self, probes: &[&Probe], at: &Moment, now: i64) -> (Record, f64);
    /// The real chance of managing the link without help. Only the judge may call this.
    fn truth(&self, link: &LinkEnd, now: i64) -> f64;
}
