//! How this learner learns, and how that is changing. Numbers from answers, never a type.
use crate::brain::Brain;
use crate::habits::Number;
use crate::index::Index;

/// What a personal number is about. All are on the scale of log-odds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Trait {
    /// How likely links of this kind are known before they were ever asked.
    KnownBefore,
    /// How much that depends on how early people usually meet them.
    OrderMatters,
    /// Remembers this kind better or worse than the default curve.
    Remembers,
    /// How strongly time and record count. 1 is the default curve.
    RecordCounts,
    /// How much less the learner's own rating is worth than a checked answer.
    OwnRatingWeaker,
    /// How much less an unusually fast answer is worth.
    HasteWeaker,
    /// How much more often the learner says "right" than is right.
    RatesHigh,
    /// How often help that gives part of a link away is enough.
    PartHelpEnough,
    /// How often this kind of route works.
    WorksOut,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Habit {
    pub about: Trait,
    /// The kind of link or route, by the package's name. Empty: all kinds.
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

pub(crate) fn numbers(index: &Index) -> Vec<(Trait, String, Number)> {
    let mut all = Vec::new();
    for (at, kind) in index.kinds.iter().enumerate() {
        let each = [
            (Trait::KnownBefore, Number::Level(at)),
            (Trait::OrderMatters, Number::Order(at)),
            (Trait::Remembers, Number::Memory(at)),
            (Trait::RecordCounts, Number::Slope(at)),
        ];
        all.extend(each.map(|(about, number)| (about, kind.clone(), number)));
    }
    let shared = [
        (Trait::OwnRatingWeaker, Number::OwnWord),
        (Trait::HasteWeaker, Number::Haste),
        (Trait::RatesHigh, Number::Generous),
        (Trait::PartHelpEnough, Number::PartHelp),
    ];
    all.extend(shared.map(|(about, number)| (about, String::new(), number)));
    for (at, kind) in index.route_kinds.iter().enumerate() {
        all.push((Trait::WorksOut, kind.name.clone(), Number::Route(at)));
    }
    all
}

impl Brain {
    #[must_use]
    pub fn learning(&self) -> Learning {
        let named = numbers(&self.index);
        let list = |of: &dyn Fn(Number) -> (f64, f64)| {
            let habits = named.iter().map(|(about, kind, number)| {
                let (value, error) = of(*number);
                Habit {
                    about: *about,
                    kind: kind.clone(),
                    value,
                    error,
                }
            });
            habits.collect()
        };
        let habits = &self.state.habits;
        let before = self.state.earlier.iter().map(|(at, saved)| {
            let habits = list(&|number| saved[habits.at(number)]);
            (*at, habits)
        });
        Learning {
            now: list(&|number| (habits.get(number), habits.error(number))),
            before: before.collect(),
            pause: self.state.pauses.longest(),
        }
    }
}
