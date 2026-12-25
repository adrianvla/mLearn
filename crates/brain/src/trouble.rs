//! Where the learner fails again and again, and the likeliest reason.
use crate::brain::Brain;
use crate::evidence::Slip;
use crate::index::LinkId;
use crate::math::{chance, exp, ln, logit};
use mlearn_core::history::LinkEnd;
use std::collections::{BTreeMap, BTreeSet};

/// How often a real mix-up shows itself when the link is missed.
const SHOWS: f64 = 0.6;
/// How likely any two links are mixed up before anything was seen.
const RARE: f64 = 0.005;

/// What a miss says for a mix-up with something that could have been given instead.
pub(crate) fn weight(given: bool, luck: f64) -> f64 {
    let luck = luck.min(0.5);
    if given {
        ln(SHOWS / luck)
    } else {
        ln((1.0 - SHOWS) / (1.0 - luck))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixUp {
    pub one: LinkEnd,
    pub other: LinkEnd,
    /// How likely it is more than bad luck.
    pub chance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cause {
    /// This question goes wrong for other links as well, or the learner called it bad.
    Question {
        task: String,
    },
    MixUp {
        with: LinkEnd,
    },
    /// Nothing the learner knows leads to it. A hook may help.
    NothingHolds,
    /// It could be worked out, but it does not stay.
    Fades,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub link: LinkEnd,
    pub misses: f64,
    /// How many misses were to be expected.
    pub expected: f64,
    /// How surprising the difference is. Only for the order.
    pub surprise: f64,
    pub cause: Cause,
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
    /// Things the learner takes for each other, the surest first.
    #[must_use]
    pub fn mix_ups(&self) -> Vec<MixUp> {
        let name = |link: LinkId| &self.index.links[link].name;
        // A link counts whether or not it was ever heard of, so that the order of arrival,
        // which decides that, changes nothing.
        let kind = |link: &LinkEnd| {
            let known = self.index.find(link);
            known.map_or(0, |link| self.index.links[link].kind)
        };
        let mut pairs: Vec<(&LinkEnd, &LinkEnd, f64)> = Vec::new();
        for ((asked, slip), weight) in &self.state.swaps {
            let asked = name(*asked);
            match slip {
                Slip::Link(other) => pairs.push((asked, name(*other), *weight)),
                Slip::Made(channel, value) => {
                    let links = self.shapes.get(&(channel.clone(), value.clone()));
                    let links = links.into_iter().flatten();
                    let links = links.map(|link| self.index.names.same(link));
                    let alike: BTreeSet<_> = links.filter(|l| kind(l) == kind(asked)).collect();
                    pairs.extend(alike.into_iter().map(|link| (asked, link, *weight)));
                }
            }
        }
        for (one, other) in &self.state.told_mixed {
            pairs.push((name(*one), name(*other), logit(0.99) - logit(RARE)));
        }
        let mut found: BTreeMap<(&LinkEnd, &LinkEnd), f64> = BTreeMap::new();
        for (one, other, weight) in pairs {
            if one != other {
                *found.entry((one.min(other), one.max(other))).or_default() += weight;
            }
        }
        let mut list: Vec<MixUp> = found
            .into_iter()
            .map(|((one, other), weight)| MixUp {
                chance: chance(logit(self.confusing(one, other)) + weight),
                one: one.clone(),
                other: other.clone(),
            })
            .collect();
        list.sort_by(|a, b| {
            b.chance
                .total_cmp(&a.chance)
                .then_with(|| a.one.cmp(&b.one))
        });
        list
    }

    /// The package's warning that two links are easily mixed up.
    fn confusing(&self, one: &LinkEnd, other: &LinkEnd) -> f64 {
        let key = (one.clone(), other.clone());
        self.confuses.get(&key).copied().unwrap_or(0.0).max(RARE)
    }

    /// Links that go wrong more often than expected, the most surprising first.
    #[must_use]
    pub fn troubles(&self, now: i64) -> Vec<Trouble> {
        let mix_ups = self.mix_ups();
        let mut list: Vec<Trouble> = Vec::new();
        for (link, own) in self.state.own.iter().enumerate() {
            let Some(own) = own else { continue };
            let surprise = surprise(own.recent.misses, own.recent.expected);
            if surprise > 0.0 {
                list.push(Trouble {
                    link: self.index.links[link].name.clone(),
                    misses: own.recent.misses,
                    expected: own.recent.expected,
                    surprise,
                    cause: self.cause(link, &mix_ups, now),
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

    fn cause(&self, link: LinkId, mix_ups: &[MixUp], now: i64) -> Cause {
        let task = self.state.last_task.get(&link);
        if let Some(task) = task.filter(|task| self.is_bad(task)) {
            return Cause::Question { task: task.clone() };
        }
        let name = &self.index.links[link].name;
        let likely = |mix: &&MixUp| mix.chance > 0.5 && (mix.one == *name || mix.other == *name);
        if let Some(mix) = mix_ups.iter().find(likely) {
            let with = if mix.one == *name {
                &mix.other
            } else {
                &mix.one
            };
            return Cause::MixUp { with: with.clone() };
        }
        let view = self.state.view(&self.index, link, now);
        if view.works_out > 0.5 {
            Cause::Fades
        } else {
            Cause::NothingHolds
        }
    }

    /// Said to be bad, or wrong so often across links that the question is the likelier reason.
    fn is_bad(&self, task: &str) -> bool {
        let usual = self.state.tasks.get(task);
        self.state.bad_tasks.contains(task)
            || usual.is_some_and(|tally| {
                let odds = surprise(tally.misses, tally.expected);
                tally.links.len() > 1 && RARE * exp(odds.min(50.0)) > 1.0
            })
    }
}
