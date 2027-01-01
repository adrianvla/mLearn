//! The published FSRS-6 memory curve with its default settings, for one link.
//! <https://github.com/open-spaced-repetition/awesome-fsrs/wiki/The-Algorithm>
use crate::math::{exp, ln, pow};
use std::sync::LazyLock;

const W: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Grade {
    Miss,
    Hard,
    Good,
}

impl Grade {
    const fn number(self) -> f64 {
        match self {
            Self::Miss => 1.0,
            Self::Hard => 2.0,
            Self::Good => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Curve {
    /// Days until the chance has fallen to 90%.
    pub stability: f64,
    pub difficulty: f64,
}

fn first_difficulty(grade: f64) -> f64 {
    W[4] - exp(W[5] * (grade - 1.0)) + 1.0
}

impl Curve {
    pub fn first(grade: Grade) -> Self {
        let stability = match grade {
            Grade::Miss => W[0],
            Grade::Hard => W[1],
            Grade::Good => W[2],
        };
        Self {
            stability,
            difficulty: first_difficulty(grade.number()).clamp(1.0, 10.0),
        }
    }

    /// The chance of remembering after so many days.
    pub fn after(self, days: f64) -> f64 {
        static FACTOR: LazyLock<f64> = LazyLock::new(|| pow(0.9, -1.0 / W[20]) - 1.0);
        pow(1.0 + *FACTOR * days / self.stability, -W[20])
    }

    /// After one more answer, as the published curve has it for everyone.
    pub fn answered(self, grade: Grade, days: f64) -> Self {
        if days >= 1.0 {
            return self.spaced(grade, days);
        }
        let s = self.stability;
        let change = exp(W[17] * (grade.number() - 3.0 + W[18])) * pow(s, -W[19]);
        let least = if grade == Grade::Good { 1.0 } else { 0.0 };
        self.moved(s * change.max(least), grade)
    }

    /// After one more answer, as far as that follows from how much had faded. What a try adds only
    /// because it comes soon is not in here: that is learned for each learner.
    pub fn spaced(self, grade: Grade, days: f64) -> Self {
        let Self {
            stability: s,
            difficulty: d,
        } = self;
        let left = self.after(days);
        let next = if grade == Grade::Miss {
            let fallen =
                W[11] * pow(d, -W[12]) * (pow(s + 1.0, W[13]) - 1.0) * exp(W[14] * (1.0 - left));
            fallen.min(s / exp(W[17] * W[18]))
        } else {
            let hard = if grade == Grade::Hard { W[15] } else { 1.0 };
            let growth =
                exp(W[8]) * (11.0 - d) * pow(s, -W[9]) * (exp(W[10] * (1.0 - left)) - 1.0) * hard;
            s * (1.0 + growth)
        };
        self.moved(next, grade)
    }

    fn moved(self, stability: f64, grade: Grade) -> Self {
        let d = self.difficulty;
        let moved = d - W[6] * (grade.number() - 3.0) * (10.0 - d) / 9.0;
        Self {
            stability: stability.clamp(0.001, 36_500.0),
            difficulty: (W[7] * first_difficulty(4.0) + (1.0 - W[7]) * moved).clamp(1.0, 10.0),
        }
    }

    /// Only part of the way to `other`, when an answer proves only part.
    pub fn towards(self, other: Self, share: f64) -> Self {
        let mix = |from: f64, to: f64| from + share * (to - from);
        Self {
            stability: exp(mix(ln(self.stability), ln(other.stability))),
            difficulty: mix(self.difficulty, other.difficulty),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Curve, Grade};

    #[test]
    fn stability_is_the_days_until_ninety_percent() {
        for grade in [Grade::Miss, Grade::Hard, Grade::Good] {
            let curve = Curve::first(grade);
            assert!((curve.after(curve.stability) - 0.9).abs() < 1e-9);
        }
    }

    #[test]
    fn a_success_after_a_longer_gap_makes_the_next_drop_slower() {
        let curve = Curve::first(Grade::Good);
        let (soon, late) = (
            curve.answered(Grade::Good, 1.0),
            curve.answered(Grade::Good, 20.0),
        );
        assert!(late.stability > soon.stability && soon.stability > curve.stability);
        assert!(curve.answered(Grade::Miss, 20.0).stability < curve.stability);
    }
}
