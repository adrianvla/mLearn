//! What asking something saves later. Whenever a wanted link is needed and does not come, it
//! costs about as long as the question itself. Asking pays by how much less often that happens.
use crate::curve::{Curve, Grade};
use crate::index::{Index, LinkId, Tree};
use crate::math::exp;
use crate::pause::Elapsed;
use crate::state::{LINKED, Own, State, Tally};

/// The time until then in four stretches: the middle of each, and its share.
const STRETCHES: [(f64, f64); 4] = [(0.025, 0.05), (0.125, 0.15), (0.35, 0.3), (0.75, 0.5)];

/// How much a link is wanted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Want {
    /// For how many days it must last, at least one.
    pub days: f64,
    /// How often it is needed in that time.
    pub needed: f64,
}

/// In questions, each as long as the one that is asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Worth {
    /// Saved until the goal, against never asking.
    pub saves: f64,
    /// Lost by asking a day later.
    pub waiting: f64,
}

impl Own {
    /// This link after one more answer. Who will judge it is not known, so it is taken to be judged
    /// like the ones before: otherwise a learner who rates themselves would seem to gain from any
    /// question, only because a checked answer says more.
    fn after(own: Option<&Self>, grade: Grade, elapsed: f64, now: i64) -> Self {
        match own.filter(|own| own.weight > 0.0) {
            Some(own) => Self {
                curve: own.curve.answered(grade, elapsed),
                last: now,
                weight: own.weight + 1.0,
                ..*own
            },
            None => Self {
                plain: Curve::first(grade),
                plain_last: now,
                curve: Curve::first(grade),
                last: now,
                weight: 1.0,
                misses: 0.0,
                recent: Tally::default(),
                said: 0.0,
                haste: 0.0,
            },
        }
    }
}

impl State {
    /// For each link of a question that is wanted. The same learner is compared
    /// with and without the question. What they manage now, it only makes last longer. What
    /// they do not manage would not have come back by itself, so the answer is all they get.
    /// Something hard pays only after a few answers, so a question is worth the best average
    /// of the short plan it starts.
    ///
    /// An answer can only gain what is not there: what has faded since the last one, and what never
    /// sat, unless that was shown a moment ago. As long as this is less than what the question is
    /// worth by the curve, waiting makes it worth more, so it is not asked yet. How long that takes
    /// follows from how fast this learner forgets this link.
    ///
    /// `is_last`: it was just shown and comes last. What was missed in this sitting is tried again
    /// then, without waiting until it has faded.
    pub fn worth(
        &self,
        index: &Index,
        tree: &Tree,
        now: i64,
        is_last: bool,
        want: &dyn Fn(LinkId) -> Option<Want>,
    ) -> Vec<(LinkId, Worth)> {
        let views = self.views(index, tree, now);
        let each = views.iter().filter_map(|(link, view)| {
            let Want { days: span, needed } = want(*link)?;
            let own = self.record(*link);
            let elapsed = own.map(|own| self.pauses.between(own.last, now));
            let since = elapsed.as_ref().map_or(0.0, Elapsed::average);
            // This answer, and two more right ones after a day and three.
            let [good, miss] = [Grade::Good, Grade::Miss].map(|grade| {
                let first = Own::after(own, grade, since, now);
                let second = Own::after(Some(&first), Grade::Good, 1.0, now);
                let third = Own::after(Some(&second), Grade::Good, 3.0, now);
                [first, second, third]
            });
            let remembers = |own: Option<&Own>, elapsed: Option<Elapsed>| {
                self.remembers(index, *link, own, elapsed).0
            };
            // Links between items count here: what can be worked out needs asking less.
            let manages = view.manages(LINKED);
            // What was shown a moment ago is not gained again by asking once more.
            let fresh = own.map_or(0.0, |_| exp(-since));
            let unasked = |days: f64| {
                let later = elapsed.as_ref().map(|elapsed| elapsed.later(days));
                remembers(own, later)
            };
            let better = |step: usize, days: f64, without: f64| -> f64 {
                let lasts = (without / view.remembers).min(1.0);
                let taught = fresh * without;
                let days = Some(Elapsed::known(days));
                let right = remembers(Some(&good[step]), days) - lasts;
                let wrong = remembers(Some(&miss[step]), days) - taught;
                manages * right.max(0.0) + (1.0 - manages) * wrong.max(0.0)
            };
            let stretches = STRETCHES.map(|(middle, share)| {
                let days = middle * span;
                (days, share, unasked(days))
            });
            let after = |step: usize| -> f64 {
                let each = stretches.iter();
                each.map(|(days, share, without)| share * better(step, *days, *without))
                    .sum()
            };
            let first = after(0);
            let missing = own.map_or(1.0, |own| {
                let sat = remembers(Some(own), Some(Elapsed::known(0.0)));
                sat - view.remembers + (1.0 - fresh) * (1.0 - sat)
            });
            // The later answers of the plan do not need this one if it adds nothing itself.
            let plan = if first > 0.0 {
                first.max(after(1) / 2.0).max(after(2) / 3.0)
            } else {
                0.0
            };
            let is_again = is_last && self.sitting.is_missed(*link, now);
            let saves = if is_again || plan <= missing {
                plan
            } else {
                0.0
            };
            let worth = Worth {
                saves: needed * saves,
                waiting: needed / span * better(0, 0.5, unasked(0.5)),
            };
            Some((*link, worth))
        });
        each.collect()
    }
}
