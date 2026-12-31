//! How this learner learns, and how that is changing. Numbers from answers, never a type.
use crate::brain::Brain;
use crate::habits::{Habits, Number, Pull};
use crate::index::Index;
use std::collections::BTreeMap;

/// What a personal number is about. All are on the scale of log-odds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Trait {
    /// How likely links of this kind are known before they were ever asked.
    KnownBefore,
    /// How much that depends on how early people usually meet them.
    OrderMatters,
    /// How well an ordinary link of this kind is remembered a week after a right answer.
    /// Kind empty: the average over all kinds.
    Holds,
    /// How much less the learner's own rating is worth than a checked answer.
    OwnRatingWeaker,
    /// How much less an unusually fast answer is worth.
    HasteWeaker,
    /// How much more often the learner says "right" than is right.
    RatesHigh,
    /// How often help that gives part of a link away is enough.
    PartHelpEnough,
    /// How often this kind of inference works.
    WorksOut,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Habit {
    pub about: Trait,
    /// The kind of link or inference, by the package's name. Empty: all kinds.
    pub kind: String,
    pub value: f64,
    /// The standard error. As large as at the start: nothing is known yet.
    pub error: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Learning {
    pub now: Vec<Habit>,
    /// The same numbers as they were earlier, oldest first.
    pub before: Vec<(i64, Vec<Habit>)>,
    /// The longest pause: when it began, its days, and how many of them counted as forgetting.
    pub pause: Option<(i64, f64, f64)>,
}

/// Each number that is shown, as a sum of the numbers it is made of.
fn numbers(index: &Index, habits: &Habits) -> Vec<(Trait, String, Pull)> {
    let one = |number| vec![(habits.at(number), 1.0)];
    let mut all = Vec::new();
    let mut whole: BTreeMap<usize, f64> = BTreeMap::new();
    // The first kind stands for links the package does not list.
    let listed = index.kinds.iter().enumerate().skip(1);
    let share = 1.0 / f64::from(u32::try_from(index.kinds.len() - 1).unwrap_or(1).max(1));
    for (at, kind) in listed {
        all.push((Trait::KnownBefore, kind.clone(), one(Number::Level(at))));
        all.push((Trait::OrderMatters, kind.clone(), one(Number::Order(at))));
        let holds = habits.after_a_week(at);
        for (number, x) in &holds {
            *whole.entry(*number).or_default() += share * x;
        }
        all.push((Trait::Holds, kind.clone(), holds));
    }
    if !whole.is_empty() {
        all.push((Trait::Holds, String::new(), whole.into_iter().collect()));
    }
    let shared = [
        (Trait::OwnRatingWeaker, Number::OwnWord),
        (Trait::HasteWeaker, Number::Haste),
        (Trait::RatesHigh, Number::Generous),
        (Trait::PartHelpEnough, Number::PartHelp),
    ];
    all.extend(shared.map(|(about, number)| (about, String::new(), one(number))));
    for (at, kind) in index.inference_kinds.iter().enumerate() {
        all.push((
            Trait::WorksOut,
            kind.name.clone(),
            one(Number::Inference(at)),
        ));
    }
    all
}

impl Brain {
    #[must_use]
    pub fn learning(&self) -> Learning {
        let list = |habits: &Habits| -> Vec<Habit> {
            let named = numbers(&self.index, habits).into_iter();
            named
                .map(|(about, kind, pull)| Habit {
                    about,
                    kind,
                    value: habits.sum(&pull),
                    error: libm::sqrt(habits.doubt(&pull)),
                })
                .collect()
        };
        let earlier = self.state.earlier.iter();
        Learning {
            now: list(&self.state.habits),
            before: earlier.map(|(at, habits)| (*at, list(habits))).collect(),
            pause: self.state.pauses.longest(),
        }
    }
}
