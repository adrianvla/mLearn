//! The personal numbers: one small set for each kind of link, the same start for everyone,
//! moved only by answers. Each is known with a standard error.
use crate::curve::{Curve, Grade};
use crate::index::Index;
use crate::math::{ln, logit};

/// How much of the starting doubt comes back with every answer, so that nothing is final.
const FADE: f64 = 5e-4;
/// The same for the numbers about soon tries, which only some answers say something about.
const SELDOM: f64 = 0.1;
/// What a try after a miss is expected to add for most people, in log-odds, and with which doubt about one
/// kind of link.
pub(crate) const USUAL_HELP: f64 = 0.1;
pub(crate) const USUAL_DOUBT: f64 = 0.39;
/// How much of what a soon try brings after a miss is expected after a right answer, until the learner's own
/// answers say more.
const AFTER_RIGHT: f64 = 0.5;
const PER_KIND: usize = 6;
const SHARED: usize = 8;

/// An ordinary record and an ordinary wait. Numbers measured from here say different things.
pub(crate) const USUAL_RECORD: f64 = 2.0;
pub(crate) const USUAL_FADED: f64 = 1.8;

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
    /// How much faster it fades than the plain curve says.
    Fading(usize),
    /// What one more try right after another adds to the log-odds of knowing it on a later day.
    Soon(usize),
    /// What the learner's own rating is worth less than a checked answer.
    OwnWord,
    /// What an answer much faster than usual is worth less.
    Haste,
    /// How much more often the learner rates "right" than is right.
    Generous,
    /// How often help that gives part of a link away is enough.
    PartHelp,
    /// Memory, fading and soon tries that all kinds share. The numbers per kind are what differs from it.
    AllMemory,
    AllFading,
    AllSoon,
    /// What differs in that when the day began with a right answer and not with a miss.
    SoonAfterRight,
    /// How often a kind of inference works for this learner.
    Inference(usize),
}

/// How a chance changes with each number.
pub(crate) type Pull = Vec<(usize, f64)>;

#[derive(Clone, Debug)]
pub(crate) struct Habits {
    kinds: usize,
    mean: Vec<f64>,
    doubt: Vec<f64>,
    /// How much doubt comes back to each number with every answer.
    back: Vec<f64>,
    /// The covariance, row after row.
    spread: Vec<f64>,
}

impl Habits {
    pub fn new(index: &Index) -> Self {
        let mut start = Vec::new();
        for _ in &index.kinds {
            start.extend([
                (0.0, 2.0),
                (2.0, 2.0),
                (0.0, 0.25),
                (1.0, 0.1),
                (0.0, 0.03),
                (0.0, 0.05),
            ]);
        }
        start.extend([
            (0.0, 0.5),
            (0.0, 0.25),
            (0.3, 1.0),
            (0.0, 1.0),
            (0.0, 0.25),
            (0.0, 0.1),
            // Most people gain a little from it. That it harms, or helps a lot, is left open.
            (USUAL_HELP, 0.1),
            // Repeating what was right a moment ago adds little for most people.
            (-0.05, 0.04),
        ]);
        for kind in &index.inference_kinds {
            start.push((logit(kind.helps.clamp(0.02, 0.98)), 1.0));
        }
        let size = start.len();
        let mut spread = vec![0.0; size * size];
        for (at, (_, doubt)) in start.iter().enumerate() {
            spread[at * size + at] = *doubt;
        }
        let mut habits = Self {
            kinds: index.kinds.len(),
            back: start.iter().map(|(_, doubt)| FADE * doubt).collect(),
            mean: start.iter().map(|(mean, _)| *mean).collect(),
            doubt: start.iter().map(|(_, doubt)| *doubt).collect(),
            spread,
        };
        // Few answers say something about these. If doubt came back with all of them, trying out would never
        // end.
        let kinds = (0..habits.kinds).map(Number::Soon);
        for number in kinds.chain([Number::AllSoon, Number::SoonAfterRight]) {
            let at = habits.at(number);
            habits.back[at] *= SELDOM;
        }
        habits
    }

    pub fn at(&self, number: Number) -> usize {
        let shared = self.kinds * PER_KIND;
        match number {
            Number::Level(kind) => kind * PER_KIND,
            Number::Order(kind) => kind * PER_KIND + 1,
            Number::Memory(kind) => kind * PER_KIND + 2,
            Number::Slope(kind) => kind * PER_KIND + 3,
            Number::Fading(kind) => kind * PER_KIND + 4,
            Number::Soon(kind) => kind * PER_KIND + 5,
            Number::OwnWord => shared,
            Number::Haste => shared + 1,
            Number::Generous => shared + 2,
            Number::PartHelp => shared + 3,
            Number::AllMemory => shared + 4,
            Number::AllFading => shared + 5,
            Number::AllSoon => shared + 6,
            Number::SoonAfterRight => shared + 7,
            Number::Inference(kind) => shared + SHARED + kind,
        }
    }

    pub fn get(&self, number: Number) -> f64 {
        self.mean[self.at(number)]
    }

    /// What the log-odds of remembering are made of, a week after one right answer.
    pub fn after_a_week(&self, kind: usize) -> Pull {
        let days = 7.0;
        let record = logit(Curve::first(Grade::Good).after(days)) - USUAL_RECORD;
        let faded = ln(1.0 + days) - USUAL_FADED;
        vec![
            (self.at(Number::Memory(kind)), 1.0),
            (self.at(Number::AllMemory), 1.0),
            (self.at(Number::Slope(kind)), record),
            (self.at(Number::Fading(kind)), -faded),
            (self.at(Number::AllFading), -faded),
        ]
    }

    pub fn sum(&self, pull: &Pull) -> f64 {
        pull.iter().map(|(at, x)| self.mean[*at] * x).sum()
    }

    pub fn doubt(&self, pull: &Pull) -> f64 {
        self.shared(pull, pull).max(0.0)
    }

    /// What a soon try for a kind of link changes, by the number it is made of.
    pub fn soon_pull(&self, kind: usize, missed: bool, moves: f64) -> Pull {
        let shared = if missed { moves } else { AFTER_RIGHT * moves };
        let mut pull = vec![
            (self.at(Number::Soon(kind)), shared),
            (self.at(Number::AllSoon), shared),
        ];
        if !missed {
            pull.push((self.at(Number::SoonAfterRight), moves));
        }
        pull
    }

    /// What one more try right after another adds for a kind of link, on a day that began with a miss or
    /// with a right answer, and how unsure that is, as a standard error.
    pub fn soon(&self, kind: usize, missed: bool) -> (f64, f64) {
        let pull = self.soon_pull(kind, missed, 1.0);
        (self.sum(&pull), libm::sqrt(self.doubt(&pull)))
    }

    /// How far the doubts of two sums go together.
    pub fn shared(&self, one: &Pull, other: &Pull) -> f64 {
        let size = self.mean.len();
        let cell = |at: usize, to: usize| self.spread[at * size + to];
        let rows = one.iter().map(|(at, x)| {
            let cells = other.iter().map(|(to, y)| cell(*at, *to) * y);
            x * cells.sum::<f64>()
        });
        rows.sum()
    }

    /// Moves only the numbers of the inferences. Nothing ever ties them to the others, so what is
    /// believed about memory stays exactly as it was. `unclear` as in `learn`.
    pub fn learn_inferences(&mut self, inferences: &Pull, expected: f64, right: f64, unclear: f64) {
        let first = self.at(Number::Inference(0));
        self.move_from(first, inferences, (expected, right), unclear);
    }

    /// Moves every number by how much it had to do with the surprise. What an unknown pause
    /// may explain as well (`unclear`, a variance) moves them less.
    pub fn learn(&mut self, pull: &Pull, expected: f64, right: f64, unclear: f64) {
        let size = self.mean.len();
        for at in 0..size {
            let cell = &mut self.spread[at * size + at];
            *cell = (*cell + self.back[at]).min(self.doubt[at].max(*cell));
        }
        self.move_from(0, pull, (expected, right), unclear);
    }

    /// Moves the numbers from one position on.
    fn move_from(
        &mut self,
        first: usize,
        pull: &Pull,
        (expected, right): (f64, f64),
        unclear: f64,
    ) {
        let size = self.mean.len();
        let shared: Vec<f64> = (0..size)
            .map(|at| {
                let cells = pull.iter();
                cells.map(|(to, x)| self.spread[at * size + to] * x).sum()
            })
            .collect();
        let noise = expected * (1.0 - expected) + unclear;
        let total = noise + pull.iter().map(|(at, x)| shared[*at] * x).sum::<f64>();
        for at in first..size {
            let gain = shared[at] / total;
            self.mean[at] += gain * (right - expected);
            let row = &mut self.spread[at * size..(at + 1) * size];
            for (cell, shared) in row.iter_mut().zip(&shared) {
                *cell -= gain * shared;
            }
        }
    }
}
