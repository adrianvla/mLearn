//! The forecasters and choosers that are compared.
use super::{Chooser, Forecaster};
use mlearn_brain::{Ask, Brain, Goal, Map, Moment, Probe};
use mlearn_core::history::{Event, Got, LinkEnd, Record};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// Right or wrong for every link an answer names, as it was saved.
pub fn results(record: &Record) -> Vec<(LinkEnd, f64)> {
    let Event::Answer(answer) = &record.event else {
        return Vec::new();
    };
    let judged = answer.parts.iter().filter_map(|part| {
        let right = match part.got {
            Got::Right | Got::Shaky => 1.0,
            Got::Wrong | Got::Part => 0.0,
            Got::Skip | Got::Unjudged => return None,
        };
        Some((part, right))
    });
    judged
        .flat_map(|(part, right)| {
            let links = part.need.uses();
            links.into_iter().map(move |link| (link.of.clone(), right))
        })
        .collect()
}

/// Always the share that was right so far.
pub struct Average {
    right: f64,
    all: f64,
}

impl Average {
    pub fn new(_: &Map) -> Self {
        Self {
            right: 1.0,
            all: 2.0,
        }
    }
}

impl Forecaster for Average {
    fn name(&self) -> &str {
        "average"
    }
    fn take(&mut self, record: &Record) {
        for (_, right) in results(record) {
            self.right += right;
            self.all += 1.0;
        }
    }
    fn right(&self, _: &Ask, _: i64) -> f64 {
        self.right / self.all
    }
}

/// Only the last answer of each link. How often such an answer repeats is counted.
pub struct LastAnswer {
    last: HashMap<LinkEnd, usize>,
    /// Right and all, after a miss, after a right answer, and for something new.
    after: [(f64, f64); 3],
}

impl LastAnswer {
    pub fn new(_: &Map) -> Self {
        Self {
            last: HashMap::new(),
            after: [(1.0, 2.0); 3],
        }
    }
}

impl Forecaster for LastAnswer {
    fn name(&self) -> &str {
        "last answer"
    }
    fn take(&mut self, record: &Record) {
        for (link, right) in results(record) {
            let before = self.last.get(&link).copied().unwrap_or(2);
            self.after[before].0 += right;
            self.after[before].1 += 1.0;
            self.last.insert(link, usize::from(right > 0.5));
        }
    }
    fn right(&self, ask: &Ask, _: i64) -> f64 {
        let chance = |link: &LinkEnd| {
            let (right, all) = self.after[self.last.get(link).copied().unwrap_or(2)];
            right / all
        };
        let uses = ask.need.uses();
        uses.iter().map(|link| chance(&link.of)).product()
    }
}

/// The three models inside the library, and the library itself.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Part {
    Curve,
    Personal,
    Linked,
    Whole,
}

pub struct Model {
    brain: Brain,
    part: Part,
}

impl Model {
    /// The one without links never learns from any either.
    pub fn new(map: &Map, part: Part) -> Self {
        let mut map = map.clone();
        if part == Part::Personal {
            map.inferences.clear();
        }
        Self {
            brain: Brain::new(&map),
            part,
        }
    }
}

impl Forecaster for Model {
    fn name(&self) -> &str {
        match self.part {
            Part::Curve => "plain curve",
            Part::Personal => "without links",
            Part::Linked => "with links",
            Part::Whole => "library",
        }
    }
    fn take(&mut self, record: &Record) {
        self.brain.take(record);
    }
    fn right(&self, ask: &Ask, now: i64) -> f64 {
        let each = self.brain.each(ask, now);
        match self.part {
            Part::Curve => each[0],
            Part::Personal => each[1],
            Part::Linked => each[2],
            Part::Whole => self.brain.right(ask, now),
        }
    }
    fn numbers(&self, _: i64) -> BTreeMap<String, (f64, f64)> {
        let habits = self.brain.learning().now.into_iter();
        habits
            .map(|habit| {
                let name = format!("{:?} {}", habit.about, habit.kind);
                (name, (habit.value, habit.error))
            })
            .collect()
    }
    fn mix_ups(&self, _: i64) -> Vec<(LinkEnd, LinkEnd)> {
        let likely = self.brain.mix_ups().into_iter();
        likely
            .take_while(|mix| mix.chance > 0.5)
            .map(|mix| (mix.one, mix.other))
            .collect()
    }
}

/// The chance of a right answer to a question at a moment.
type Forecast = Rc<dyn Fn(&Ask, i64) -> f64>;

pub struct Study {
    brain: Rc<RefCell<Brain>>,
    turn: u64,
}

impl Study {
    pub fn new(map: &Map) -> Self {
        Self {
            brain: Rc::new(RefCell::new(Brain::new(map))),
            turn: 0,
        }
    }

    /// The forecast it works from.
    pub fn right(&self) -> Forecast {
        let brain = Rc::clone(&self.brain);
        Rc::new(move |ask, now| brain.borrow().right(ask, now))
    }
}

impl Chooser for Study {
    fn name(&self) -> &str {
        "library"
    }
    fn take(&mut self, record: &Record) {
        self.brain.borrow_mut().take(record);
        self.turn += 1;
    }
    fn choose(&mut self, probes: &[Probe], goals: &[Goal], at: &Moment, now: i64) -> Vec<usize> {
        let brain = self.brain.borrow();
        brain.next(probes, goals, at, now, self.turn).ask
    }
    fn soon(&self, kind: &str) -> Option<(f64, f64)> {
        Some(self.brain.borrow().soon(kind))
    }
}

/// What a scheduler does: the most overdue first, then something new, one at a time.
pub struct Overdue {
    brain: Brain,
}

impl Overdue {
    pub fn new(map: &Map) -> Self {
        Self {
            brain: Brain::new(map),
        }
    }
}

impl Chooser for Overdue {
    fn name(&self) -> &str {
        "most overdue first"
    }
    fn take(&mut self, record: &Record) {
        self.brain.take(record);
    }
    fn choose(&mut self, probes: &[Probe], goals: &[Goal], _: &Moment, now: i64) -> Vec<usize> {
        let wanted =
            |link: &LinkEnd| goals.is_empty() || goals.iter().any(|goal| goal.links.contains(link));
        let (mut due, mut new) = (None, None);
        for (at, probe) in probes.iter().enumerate() {
            let uses = probe.ask.need.uses();
            if !uses.iter().any(|link| wanted(&link.of)) {
                continue;
            }
            let answers = |link: &LinkEnd| self.brain.chance(link, now).why.answers;
            if uses.iter().all(|link| answers(&link.of) == 0.0) {
                new = new.or(Some(at));
                continue;
            }
            let left = self.brain.each(&probe.ask, now)[0];
            if left < 0.9 && due.is_none_or(|(lowest, _)| left < lowest) {
                due = Some((left, at));
            }
        }
        due.map(|(_, at)| at).or(new).into_iter().collect()
    }
}
