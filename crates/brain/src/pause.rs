//! What happened while nothing was answered is unknown: the learner may have forgotten, or
//! lived with the language. How much of that time counted is one unknown for all links,
//! and the first answers afterwards settle it.
use crate::math::{days, exp, ln};

/// How much faster than the clock time may have counted.
const PACES: [f64; 8] = [0.0, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
/// Pauses remembered one by one, the longest. The time in all others counts as it is.
const KEPT: usize = 4;

pub(crate) type Shares = [f64; PACES.len()];

#[derive(Clone, Debug)]
struct Pause {
    from: i64,
    to: i64,
    shares: Shares,
}

/// The longer the pause, the less is known about it. There is no length where that starts.
fn before(days: f64) -> Shares {
    let width = 0.02 + 1.5 * days / (days + 60.0);
    let mut shares = PACES.map(|pace| {
        let steps = if pace == 0.0 {
            -4.0
        } else {
            ln(pace) / std::f64::consts::LN_2
        };
        exp(-0.5 * (steps / width) * (steps / width))
    });
    let total: f64 = shares.iter().sum();
    shares.iter_mut().for_each(|share| *share /= total);
    shares
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Pauses {
    last: Option<i64>,
    kept: Vec<Pause>,
}

/// The days that may have counted between two moments, with how likely each is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Elapsed {
    pub shares: Shares,
    pub days: Shares,
    /// Which pause it depends on.
    pause: Option<i64>,
}

impl Elapsed {
    pub fn average(&self) -> f64 {
        let each = self.shares.iter().zip(self.days);
        each.map(|(share, days)| share * days).sum()
    }
}

impl Pauses {
    pub fn last(&self) -> Option<i64> {
        self.last
    }

    /// Something was answered.
    pub fn answered(&mut self, at: i64) {
        if let Some(from) = self.last.filter(|last| *last < at) {
            self.kept.push(Pause {
                from,
                to: at,
                shares: before(days(from, at)),
            });
            if self.kept.len() > KEPT {
                let length = |pause: &Pause| (pause.to - pause.from, pause.from);
                let shortest = (0..self.kept.len()).min_by_key(|&at| length(&self.kept[at]));
                self.kept.remove(shortest.unwrap_or(0));
            }
        }
        self.last = self.last.max(Some(at));
    }

    pub fn between(&self, from: i64, to: i64) -> Elapsed {
        let open = self.last.filter(|last| *last < to).map(|last| Pause {
            from: last,
            to,
            shares: before(days(last, to)),
        });
        let inside = |pause: &&Pause| pause.from >= from && pause.to <= to;
        let pauses: Vec<&Pause> = self.kept.iter().chain(&open).filter(inside).collect();
        let longest = pauses
            .iter()
            .max_by_key(|pause| (pause.to - pause.from, pause.from));
        let mut rest = days(from, to);
        for pause in &pauses {
            rest -= days(pause.from, pause.to);
            if Some(pause.from) != longest.map(|longest| longest.from) {
                let shares = pause.shares.iter().zip(PACES);
                let pace: f64 = shares.map(|(share, pace)| share * pace).sum();
                rest += pace * days(pause.from, pause.to);
            }
        }
        let rest = rest.max(0.0);
        match longest {
            Some(pause) => Elapsed {
                shares: pause.shares,
                days: PACES.map(|pace| rest + pace * days(pause.from, pause.to)),
                pause: Some(pause.from),
            },
            None => Elapsed {
                shares: before(0.0),
                days: [rest; PACES.len()],
                pause: None,
            },
        }
    }

    /// An answer had these chances, one for each pace.
    pub fn learn(&mut self, elapsed: &Elapsed, chances: Shares) {
        let found = |pause: &&mut Pause| Some(pause.from) == elapsed.pause;
        let Some(pause) = self.kept.iter_mut().find(found) else {
            return;
        };
        for (share, chance) in pause.shares.iter_mut().zip(chances) {
            *share = (*share * chance).max(1e-9);
        }
        let total: f64 = pause.shares.iter().sum();
        pause.shares.iter_mut().for_each(|share| *share /= total);
    }

    /// The longest pause: when it began, how long it was in days, and the days that counted.
    pub fn longest(&self) -> Option<(i64, f64, f64)> {
        let longest = self
            .kept
            .iter()
            .max_by_key(|pause| (pause.to - pause.from, pause.from))?;
        let length = days(longest.from, longest.to);
        let shares = longest.shares.iter().zip(PACES);
        let pace: f64 = shares.map(|(share, pace)| share * pace).sum();
        Some((longest.from, length, pace * length))
    }
}
