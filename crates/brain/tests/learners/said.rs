//! What the learner really typed, signed or picked.
use super::{
    land::Land,
    person::{Leaf, Person},
    reply::{Fate, Outcome},
};
use mlearn_brain::Probe;
use mlearn_core::history::{Choice, Response, Shown};
use std::num::NonZeroU32;

fn garble(ch: &str, number: usize) -> Shown {
    Shown {
        ch: ch.to_owned(),
        v: format!("~{number}"),
        span: None,
        writing: None,
    }
}

impl Person {
    pub(super) fn response(
        &mut self,
        probe: &Probe,
        leaves: &[Leaf],
        outcome: &Outcome,
        ms: u32,
    ) -> Response {
        let land = self.land.clone();
        if probe.ask.options > 0 {
            return self.choose(&land, probe, leaves, outcome);
        }
        let mut made = Vec::new();
        for (leaf, fate) in leaves.iter().zip(&outcome.fates) {
            let Some(at) = leaf.at else { continue };
            let ch = &land.spots[at].shown.ch;
            let said = match *fate {
                Fate::TakenFor(other) => Some(land.spots[other].shown.clone()),
                Fate::Missed => match self.dice.unit() {
                    ..0.15 => {
                        let other = land.neighbour(at, self.dice.below(9));
                        Some(land.spots[other].shown.clone())
                    }
                    ..0.55 => Some(garble(ch, self.dice.below(1000))),
                    _ => None,
                },
                Fate::Remembered | Fate::WorkedOut | Fate::Helped => {
                    Some(land.spots[at].shown.clone())
                }
            };
            made.extend(said);
        }
        // What was done together happened at the same time.
        if made.len() > 1 {
            for shown in &mut made {
                shown.span = Some((0, i64::from(ms)));
            }
        }
        Response::Made(made)
    }

    fn choose(
        &mut self,
        land: &Land,
        probe: &Probe,
        leaves: &[Leaf],
        outcome: &Outcome,
    ) -> Response {
        let count = probe.ask.options as usize;
        let target = leaves.first().and_then(|leaf| leaf.at);
        let ch = target.map_or("text", |at| &land.spots[at].shown.ch);
        let mut wrong: Vec<Choice> = probe
            .ask
            .lures
            .iter()
            .take(count - 1)
            .map(|link| Choice {
                shown: land
                    .find(link)
                    .map_or_else(|| garble(ch, 0), |at| land.spots[at].shown.clone()),
                link: Some(link.clone()),
            })
            .collect();
        while wrong.len() + 1 < count {
            wrong.push(Choice {
                shown: garble(ch, wrong.len() + 1),
                link: None,
            });
        }
        let taken = match outcome.fates.as_slice() {
            [Fate::TakenFor(other)] => wrong.iter().position(|choice| {
                let link = choice.link.as_ref();
                link.and_then(|link| land.find(link)) == Some(*other)
            }),
            _ => None,
        };
        let right_at = self.dice.below(count);
        let miss = taken.unwrap_or_else(|| self.dice.below(count.max(2) - 1));
        let chosen = if outcome.right {
            Some(right_at)
        } else if taken.is_none() && self.dice.chance(0.1) {
            None
        } else {
            Some(if miss < right_at { miss } else { miss + 1 })
        };
        let right = Choice {
            shown: target.map_or_else(|| garble(ch, 0), |at| land.spots[at].shown.clone()),
            link: leaves.first().map(|leaf| leaf.link.clone()),
        };
        wrong.insert(right_at, right);
        Response::Chose {
            options: wrong,
            chosen: chosen.and_then(|at| NonZeroU32::new(at as u32 + 1)),
        }
    }
}
