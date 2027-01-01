//! The yardstick of the worlds of [`Again`](crate::learners::Again): it reads every memory as it really
//! is and plans until the last day that counts. Nobody who only sees answers can be expected to reach it.
//! It does not know that a learner will change, and it leaves out that one link helps another.
use super::{Aim, Desk, Planner, seat::Seat};
use crate::{
    bench::Chooser,
    learners::{Bent, DAY, Mind},
};
use mlearn_brain::{Goal, Moment, Probe};
use mlearn_core::history::{LinkEnd, Record};
use std::{collections::HashMap, rc::Rc};

/// The plan decides again after so many days, and its table knows memories of these ages.
const STEPS: [f64; 14] = [
    0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 18.0, 27.0, 40.0, 60.0, 90.0, 130.0, 180.0,
];
const AGES: [f64; 15] = [
    0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 18.0, 27.0, 40.0, 60.0, 90.0, 130.0, 180.0, 400.0,
];
/// The sizes it knows: from a fifth of a day on, each step longer by the same share.
const SIZES: usize = 22;
const SMALLEST: f64 = -1.6;
const STEP: f64 = 0.43;
/// How often the price of a question is worked out again on a day.
const ROUNDS: usize = 3;

fn remembers(bent: Bent, size: f64, gone: f64) -> f64 {
    0.97 * (1.0 + gone * bent.fade / size).powf(-0.8)
}

/// The sum of that over some days.
fn holds(bent: Bent, size: f64, from: f64, to: f64) -> f64 {
    let (size, root) = (size / bent.fade, |x: f64| (1.0 + x).powf(0.2));
    0.97 * size / 0.2 * (root(to / size) - root(from / size))
}

fn answered(bent: Bent, size: Option<f64>, chance: f64, is_managed: bool) -> f64 {
    let first = 1.5 * bent.learn;
    let Some(size) = size else { return first };
    let next = if is_managed {
        size * (1.1 + 2.2 * bent.learn * (1.0 - chance)) + 0.2 * first
    } else {
        (0.5 * size).max(first)
    };
    next.min(1500.0)
}

fn retried(bent: Bent, size: f64, missed: bool, before: f64) -> f64 {
    let share = if missed { 1.0 } else { 0.3 };
    size * (1.0 + bent.soon * share / (before + 1.0))
}

/// What a memory of one kind is worth from today on.
struct Plan {
    bent: Bent,
    price: f64,
    only_the_end: bool,
    study: f64,
    starts: Vec<f64>,
    values: Vec<Vec<f64>>,
}

impl Plan {
    fn new(bent: Bent, price: f64, (study, end): (f64, f64), only_the_end: bool) -> Self {
        let steps = STEPS.into_iter().filter(|day| *day < end);
        let mut starts: Vec<f64> = steps.chain([study.min(end), end]).collect();
        starts.sort_by(f64::total_cmp);
        starts.dedup();
        let mut plan = Self {
            bent,
            price,
            only_the_end,
            study,
            values: vec![Vec::new(); starts.len()],
            starts,
        };
        for start in (0..plan.starts.len() - 1).rev() {
            let is_open = plan.starts[start] < study;
            let sizes = (0..SIZES).map(|at| (SMALLEST + STEP * at as f64).exp());
            let each = sizes.flat_map(|size| AGES.map(|age| (size, age)));
            let value = |(size, age)| {
                let left = plan.rest(start, size, age);
                if is_open {
                    left.max(plan.asked(start, Some(size), age, 0.0) - price)
                } else {
                    left
                }
            };
            plan.values[start] = each.map(value).collect();
        }
        plan
    }

    /// From a start on, if it is not asked before the next one.
    fn rest(&self, start: usize, size: f64, age: f64) -> f64 {
        let gap = self.starts[start + 1] - self.starts[start];
        let is_last = start + 2 == self.starts.len();
        let held = match (self.only_the_end, is_last) {
            (true, true) => remembers(self.bent, size, age + gap),
            (true, false) => 0.0,
            // Every day counts before its own study.
            (false, _) => holds(self.bent, size, age + 0.5, age + gap + 0.5),
        };
        held + self.value(start + 1, size, age + gap)
    }

    fn value(&self, start: usize, size: f64, age: f64) -> f64 {
        let values = &self.values[start];
        if values.is_empty() {
            return 0.0;
        }
        let place = ((size.ln() - SMALLEST) / STEP).clamp(0.0, SIZES as f64 - 1.001);
        let (low, part) = (place as usize, place.fract());
        let next = AGES.iter().position(|other| *other > age);
        let young = next.unwrap_or(AGES.len() - 1).max(1) - 1;
        let old = ((age - AGES[young]) / (AGES[young + 1] - AGES[young])).clamp(0.0, 1.0);
        let row = |at: usize| {
            let at = at * AGES.len() + young;
            values[at] * (1.0 - old) + values[at + 1] * old
        };
        row(low) * (1.0 - part) + row(low + 1) * part
    }

    /// Once it was asked on a day, with the choice to try it again.
    fn settled(&self, start: usize, size: f64, missed: bool) -> f64 {
        let again = self.rest(start, retried(self.bent, size, missed, 0.0), 0.0) - self.price;
        self.rest(start, size, 0.0).max(again)
    }

    fn asked(&self, start: usize, size: Option<f64>, age: f64, works_out: f64) -> f64 {
        let chance = size.map_or(0.0, |size| remembers(self.bent, size, age));
        let manages = chance + (1.0 - chance) * works_out;
        let after = |is_managed: bool| {
            let size = answered(self.bent, size, chance, is_managed);
            self.settled(start, size, !is_managed)
        };
        manages * after(true) + (1.0 - manages) * after(false)
    }

    /// What one question brings now. What can be worked out is there without it.
    fn gain(&self, mind: &Mind) -> f64 {
        let left = mind.size.map_or(0.0, |size| self.rest(0, size, mind.gone));
        let then = match mind.size {
            Some(size) if mind.is_today => {
                let size = retried(self.bent, size, mind.missed, mind.again);
                self.rest(0, size, 0.0)
            }
            size => self.asked(0, size, mind.gone, mind.works_out),
        };
        (1.0 - mind.works_out) * (then - left)
    }

    /// What another try today would bring once it was asked, and how likely that start is.
    fn retries(&self, mind: &Mind) -> [(f64, f64); 2] {
        let chance = mind
            .size
            .map_or(0.0, |size| remembers(self.bent, size, mind.gone));
        let manages = chance + (1.0 - chance) * mind.works_out;
        [(true, manages), (false, 1.0 - manages)].map(|(is_managed, often)| {
            let size = answered(self.bent, mind.size, chance, is_managed);
            let again = retried(self.bent, size, !is_managed, 0.0);
            let gain = self.rest(0, again, 0.0) - self.rest(0, size, 0.0);
            ((1.0 - mind.works_out) * gain, often)
        })
    }
}

struct Insight {
    mind: Rc<dyn Fn(&LinkEnd, i64) -> Option<Mind>>,
    slow: f64,
    start: i64,
    aim: Aim,
    day: i64,
    price: f64,
    plans: HashMap<usize, Plan>,
}

impl Insight {
    fn plan(&mut self, minds: &[Mind]) {
        let (days, _, counted) = self.aim.plan();
        let left = |of: usize| of as f64 - self.day as f64;
        let span = (left(days).max(1.0), left(counted).max(1.0));
        self.plans.clear();
        for mind in minds {
            self.plans
                .entry(mind.kind)
                .or_insert_with(|| Plan::new(mind.bent, self.price, span, self.aim == Aim::Test));
        }
    }

    /// A question costs what the last one brings that there is time for today.
    fn open_day(&mut self, minds: &[Mind], minutes: f64) {
        let (_, daily, _) = self.aim.plan();
        let fits = (daily / (minutes * self.slow)).max(1.0);
        for _ in 0..ROUNDS {
            self.plan(minds);
            let mut gains: Vec<(f64, f64)> = Vec::new();
            for mind in minds {
                let plan = &self.plans[&mind.kind];
                gains.push((plan.gain(mind), 1.0));
                gains.extend(plan.retries(mind));
            }
            gains.retain(|(gain, _)| *gain > 0.0);
            gains.sort_by(|one, other| other.0.total_cmp(&one.0));
            let (mut count, mut last) = (0.0, 0.0);
            for (gain, often) in gains {
                count += often;
                last = gain;
                if count >= fits {
                    break;
                }
            }
            let next: f64 = if count < fits { 0.3 * last } else { last };
            self.price = (self.price.max(1e-3) * next.max(1e-3)).sqrt();
        }
        self.plan(minds);
    }
}

impl Chooser for Insight {
    fn name(&self) -> &str {
        "insight"
    }

    fn take(&mut self, _: &Record) {}

    fn choose(&mut self, probes: &[Probe], _: &[Goal], _: &Moment, now: i64) -> Vec<usize> {
        let minds = probes.iter().map(|probe| {
            let link = &probe.ask.need.uses()[0].of;
            (self.mind)(link, now).expect("a link of this learner")
        });
        let minds: Vec<Mind> = minds.collect();
        let day = (now - self.start).div_euclid(DAY);
        if day != self.day || self.plans.is_empty() {
            self.day = day;
            self.open_day(&minds, probes[0].minutes);
        }
        let gains = minds.iter().map(|mind| self.plans[&mind.kind].gain(mind));
        let best = gains
            .enumerate()
            .max_by(|one, other| one.1.total_cmp(&other.1));
        let best = best.filter(|(_, gain)| *gain > 0.0);
        best.map(|(at, _)| at).into_iter().collect()
    }
}

/// The yardstick for one aim.
pub fn insight(aim: Aim) -> Planner {
    Planner::knowing("insight", move |seat: &Seat| Desk {
        chooser: Box::new(Insight {
            mind: seat.mind.clone(),
            slow: seat.slow,
            start: seat.start,
            aim,
            day: 0,
            price: 3.0,
            plans: HashMap::new(),
        }),
        right: None,
    })
}
