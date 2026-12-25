//! The personal numbers: one small set for each kind of link, the same start for everyone,
//! moved only by answers. Each is known with a standard error.
use crate::index::Index;
use crate::math::logit;

/// How much of the starting doubt comes back with every answer, so that nothing is final.
const FADE: f64 = 2e-6;
const PER_KIND: usize = 4;
const SHARED: usize = 4;

/// One personal number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Number {
    /// How likely a link of this kind is known that was never asked.
    Level(usize),
    /// How much of that depends on how early people usually meet it.
    Order(usize),
    /// Better or worse than the plain curve says.
    Memory(usize),
    /// How strongly time and record count, 1 being the plain curve.
    Slope(usize),
    /// What the learner's own rating is worth less than a checked answer.
    OwnWord,
    /// What an answer much faster than usual is worth less.
    Haste,
    /// How much more often the learner rates "right" than is right.
    Generous,
    /// How often help that gives part of a link away is enough.
    PartHelp,
    /// How often a kind of route works for this learner.
    Route(usize),
}

/// How a chance changes with each number.
pub(crate) type Pull = Vec<(usize, f64)>;

#[derive(Clone, Debug)]
pub(crate) struct Habits {
    kinds: usize,
    mean: Vec<f64>,
    doubt: Vec<f64>,
    /// The covariance, row after row.
    spread: Vec<f64>,
}

impl Habits {
    pub fn new(index: &Index) -> Self {
        let mut start = Vec::new();
        for _ in &index.kinds {
            start.extend([(0.0, 2.0), (2.0, 2.0), (0.0, 0.5), (1.0, 0.1)]);
        }
        start.extend([(0.0, 0.5), (0.0, 0.25), (0.3, 1.0), (0.0, 1.0)]);
        for kind in &index.route_kinds {
            start.push((logit(kind.helps.clamp(0.02, 0.98)), 1.0));
        }
        let size = start.len();
        let mut spread = vec![0.0; size * size];
        for (at, (_, doubt)) in start.iter().enumerate() {
            spread[at * size + at] = *doubt;
        }
        Self {
            kinds: index.kinds.len(),
            mean: start.iter().map(|(mean, _)| *mean).collect(),
            doubt: start.iter().map(|(_, doubt)| *doubt).collect(),
            spread,
        }
    }

    pub fn at(&self, number: Number) -> usize {
        let shared = self.kinds * PER_KIND;
        match number {
            Number::Level(kind) => kind * PER_KIND,
            Number::Order(kind) => kind * PER_KIND + 1,
            Number::Memory(kind) => kind * PER_KIND + 2,
            Number::Slope(kind) => kind * PER_KIND + 3,
            Number::OwnWord => shared,
            Number::Haste => shared + 1,
            Number::Generous => shared + 2,
            Number::PartHelp => shared + 3,
            Number::Route(kind) => shared + SHARED + kind,
        }
    }

    pub fn get(&self, number: Number) -> f64 {
        self.mean[self.at(number)]
    }

    pub fn error(&self, number: Number) -> f64 {
        let at = self.at(number);
        libm::sqrt(self.spread[at * self.mean.len() + at])
    }

    /// Every number with its standard error, by position.
    pub fn saved(&self) -> Vec<(f64, f64)> {
        let size = self.mean.len();
        let each = self.mean.iter().enumerate();
        each.map(|(at, mean)| (*mean, libm::sqrt(self.spread[at * size + at])))
            .collect()
    }

    pub fn sum(&self, pull: &Pull) -> f64 {
        pull.iter().map(|(at, x)| self.mean[*at] * x).sum()
    }

    pub fn doubt(&self, pull: &Pull) -> f64 {
        let size = self.mean.len();
        let row = |at: usize| -> f64 {
            let cells = pull.iter();
            cells.map(|(to, x)| self.spread[at * size + to] * x).sum()
        };
        pull.iter()
            .map(|(at, x)| x * row(*at))
            .sum::<f64>()
            .max(0.0)
    }

    /// Moves every number by how much it had to do with the surprise.
    pub fn learn(&mut self, pull: &Pull, expected: f64, right: f64) {
        let size = self.mean.len();
        for at in 0..size {
            let cell = &mut self.spread[at * size + at];
            *cell = (*cell + FADE * self.doubt[at]).min(self.doubt[at].max(*cell));
        }
        let shared: Vec<f64> = (0..size)
            .map(|at| {
                let cells = pull.iter();
                cells.map(|(to, x)| self.spread[at * size + to] * x).sum()
            })
            .collect();
        let noise = expected * (1.0 - expected);
        let total = noise + pull.iter().map(|(at, x)| shared[*at] * x).sum::<f64>();
        for at in 0..size {
            let gain = shared[at] / total;
            self.mean[at] += gain * (right - expected);
            let row = &mut self.spread[at * size..(at + 1) * size];
            for (cell, shared) in row.iter_mut().zip(&shared) {
                *cell -= gain * shared;
            }
        }
    }
}
