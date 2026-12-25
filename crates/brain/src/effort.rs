//! How many encounters a link still needs before it lasts long enough. It follows from the
//! memory curve alone: every review comes when the chance has fallen to 90%, one in ten
//! fails, and a failed one starts lower.
use crate::curve::{Curve, Grade};
use crate::math::{exp, ln};

const POINTS: usize = 96;
const SHORTEST: f64 = 0.02;
const LONGEST: f64 = 36_500.0;
const USUAL_DIFFICULTY: f64 = 5.0;
const RIGHT: f64 = 0.9;

pub(crate) struct Effort {
    left: Vec<f64>,
}

#[expect(clippy::cast_precision_loss, reason = "a small grid")]
fn stability(point: usize) -> f64 {
    let share = point as f64 / (POINTS - 1) as f64;
    exp(ln(SHORTEST) + share * (ln(LONGEST) - ln(SHORTEST)))
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a small grid, and the position is inside it"
)]
fn read(left: &[f64], stability: f64) -> f64 {
    let share = (ln(stability) - ln(SHORTEST)) / (ln(LONGEST) - ln(SHORTEST));
    let at = share.clamp(0.0, 1.0) * (POINTS - 1) as f64;
    let below = (at as usize).min(POINTS - 2);
    let part = at - below as f64;
    left[below] + part * (left[below + 1] - left[below])
}

impl Effort {
    /// For a link that must last so many days.
    pub fn until(days: f64) -> Self {
        let next: Vec<Option<(f64, f64)>> = (0..POINTS)
            .map(|point| {
                let curve = Curve {
                    stability: stability(point),
                    difficulty: USUAL_DIFFICULTY,
                };
                let wait = curve.stability.max(1.0);
                let after = |grade| curve.answered(grade, wait).stability;
                (curve.stability < days).then(|| (after(Grade::Good), after(Grade::Miss)))
            })
            .collect();
        let mut left = vec![0.0; POINTS];
        for _ in 0..200 {
            let each = next.iter().map(|next| {
                next.map_or(0.0, |(good, miss)| {
                    1.0 + RIGHT * read(&left, good) + (1.0 - RIGHT) * read(&left, miss)
                })
            });
            left = each.collect();
        }
        Self { left }
    }

    /// Encounters still needed from here.
    pub fn left(&self, curve: Curve) -> f64 {
        read(&self.left, curve.stability)
    }

    /// Encounters needed for something that is not known at all.
    pub fn unknown(&self) -> f64 {
        1.0 + self.left(Curve::first(Grade::Miss))
    }
}

#[cfg(test)]
mod tests {
    use super::Effort;
    use crate::curve::{Curve, Grade};

    #[test]
    fn less_is_left_the_better_it_holds_and_the_sooner_it_is_needed() {
        let (year, week) = (Effort::until(365.0), Effort::until(7.0));
        let (weak, strong) = (Curve::first(Grade::Miss), Curve::first(Grade::Good));
        assert!(year.left(strong) < year.left(weak));
        assert!(week.left(weak) < year.left(weak));
        assert!(year.unknown() > year.left(weak));
        assert!(Effort::until(0.0).left(weak).abs() < 1e-9);
    }
}
