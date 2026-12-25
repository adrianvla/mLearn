//! The system's own `exp` and `ln` differ between devices, so none of them is used here.
pub(crate) const DAY: f64 = 86_400_000.0;

pub(crate) fn exp(x: f64) -> f64 {
    libm::exp(x)
}

pub(crate) fn ln(x: f64) -> f64 {
    libm::log(x)
}

pub(crate) fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

pub(crate) fn chance(logit: f64) -> f64 {
    1.0 / (1.0 + exp(-logit))
}

pub(crate) fn logit(chance: f64) -> f64 {
    let chance = sane(chance);
    ln(chance / (1.0 - chance))
}

/// The same function of every value. Equal neighbours are worked out once.
pub(crate) fn each<const N: usize>(values: [f64; N], of: impl Fn(f64) -> f64) -> [f64; N] {
    let mut last = (f64::NAN, f64::NAN);
    values.map(|value| {
        if value.to_bits() != last.0.to_bits() {
            last = (value, of(value));
        }
        last.1
    })
}

/// Nothing is ever certain; it also keeps the logarithms finite.
pub(crate) fn sane(chance: f64) -> f64 {
    chance.clamp(1e-4, 1.0 - 1e-4)
}

/// Days from one moment to another, never negative.
#[expect(clippy::cast_precision_loss, reason = "dates stay far below 2^53 ms")]
pub(crate) fn days(from: i64, to: i64) -> f64 {
    to.saturating_sub(from).max(0) as f64 / DAY
}
