//! Where our guess keeps being wrong, and the likeliest reason.
use crate::brain::Brain;
use crate::index::LinkId;
use crate::math::{exp, ln};
use crate::mix_up::MixUp;
use mlearn_core::history::LinkEnd;

/// How likely a question is bad before anything was seen.
const RARELY_BAD: f64 = 0.005;

/// Why a link does not stick. The first one that fits counts.
#[derive(Clone, Debug, PartialEq)]
pub enum LeechReason {
    /// This question goes wrong for other links as well, or the learner called it bad.
    BadQuestion {
        task: String,
    },
    MixUp {
        with: LinkEnd,
    },
    /// Nothing holds it in place. A hook may help.
    NothingHolds,
}

/// A link that is missed more often than expected.
#[derive(Clone, Debug, PartialEq)]
pub struct Leech {
    pub link: LinkEnd,
    pub misses: f64,
    /// How many misses were to be expected.
    pub expected: f64,
    /// How surprising the difference is. Only for the order.
    pub surprise: f64,
    pub reason: LeechReason,
}

/// How surprising so many misses are where so many were expected.
fn surprise(misses: f64, expected: f64) -> f64 {
    if misses > expected && expected > 0.0 {
        misses * ln(misses / expected) - (misses - expected)
    } else {
        0.0
    }
}

impl Brain {
    /// Links that go wrong more often than expected, the most surprising first.
    #[must_use]
    pub fn leeches(&self) -> Vec<Leech> {
        let mix_ups = self.mix_ups();
        let mut list: Vec<Leech> = Vec::new();
        for (link, own) in self.state.own.iter().enumerate() {
            let Some(own) = own else { continue };
            let surprise = surprise(own.recent.misses, own.recent.expected);
            if surprise > 0.0 {
                list.push(Leech {
                    link: self.index.links[link].name.clone(),
                    misses: own.recent.misses,
                    expected: own.recent.expected,
                    surprise,
                    reason: self.reason(link, &mix_ups),
                });
            }
        }
        list.sort_by(|a, b| {
            b.surprise
                .total_cmp(&a.surprise)
                .then_with(|| a.link.cmp(&b.link))
        });
        list
    }

    fn reason(&self, link: LinkId, mix_ups: &[MixUp]) -> LeechReason {
        let task = self.state.last_task.get(&link);
        if let Some(task) = task.filter(|task| self.is_bad(task)) {
            return LeechReason::BadQuestion { task: task.clone() };
        }
        let name = &self.index.links[link].name;
        let likely = |mix: &&MixUp| mix.chance > 0.5 && (mix.one == *name || mix.other == *name);
        if let Some(mix) = mix_ups.iter().find(likely) {
            let with = if mix.one == *name {
                &mix.other
            } else {
                &mix.one
            };
            return LeechReason::MixUp { with: with.clone() };
        }
        LeechReason::NothingHolds
    }

    /// Said to be bad, or wrong so often across links that the question is the likelier reason.
    fn is_bad(&self, task: &str) -> bool {
        let usual = self.state.tasks.get(task);
        self.state.bad_tasks.contains(task)
            || usual.is_some_and(|tally| {
                let odds = surprise(tally.misses, tally.expected);
                tally.links.len() > 1 && RARELY_BAD * exp(odds.min(50.0)) > 1.0
            })
    }
}
