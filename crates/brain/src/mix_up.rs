//! What the learner takes for each other.
use crate::brain::Brain;
use crate::evidence::Slip;
use crate::index::LinkId;
use crate::math::{chance, ln, logit};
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
}
