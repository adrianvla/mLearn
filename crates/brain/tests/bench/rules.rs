//! What fixed rules do with a word that was just asked. They are what the chooser is measured against.
use super::{Chooser, models::results};
use mlearn_brain::{Goal, Moment, Probe};
use mlearn_core::history::{LinkEnd, Record};
use std::collections::{BTreeSet, HashMap};

/// What was asked is left alone for so long: the rule of the app until now.
const REST: i64 = 3_600_000;
/// Two tries this far apart are not on the same day.
const SITTING: i64 = 6 * REST;
/// So many other questions come between two tries, if there are any.
const BETWEEN: usize = 2;

/// Which words come back on the same day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Back {
    Never,
    /// A missed word, once.
    Once,
    /// A missed word, until it was right.
    UntilRight,
    /// Every word, once, and a missed one until it was right.
    Everything,
}

struct Asked {
    at: i64,
    turn: usize,
    tries: usize,
    is_back: bool,
}

/// Which rule holds for a link at a moment.
pub type Rule = Box<dyn Fn(&LinkEnd, i64) -> Back>;

/// Any chooser, with a rule for what was asked before.
pub struct Ruled {
    inner: Box<dyn Chooser>,
    rule: Rule,
    asked: HashMap<LinkEnd, Asked>,
    turn: usize,
}

impl Ruled {
    pub fn new(inner: Box<dyn Chooser>, rule: Rule) -> Self {
        Self {
            inner,
            rule,
            asked: HashMap::new(),
            turn: 0,
        }
    }

    fn of(&self, probe: &Probe) -> Option<&Asked> {
        let links = probe.ask.need.uses().into_iter();
        let asked = links.filter_map(|link| self.asked.get(&link.of));
        asked.max_by_key(|asked| asked.at)
    }
}

impl Chooser for Ruled {
    fn name(&self) -> &str {
        "a fixed rule"
    }

    fn take(&mut self, record: &Record) {
        self.inner.take(record);
        self.turn += 1;
        let at = record.event.moment(|_| true);
        for (link, right) in results(record) {
            let before = self.asked.get(&link);
            let before = before.filter(|asked| at - asked.at < SITTING);
            let tries = before.map_or(0, |asked| asked.tries) + 1;
            let is_missed = right < 0.5;
            let is_back = match (self.rule)(&link, at) {
                Back::Never => false,
                Back::Once => is_missed && tries == 1,
                Back::UntilRight => is_missed,
                Back::Everything => is_missed || tries == 1,
            };
            let turn = self.turn;
            let asked = Asked {
                at,
                turn,
                tries,
                is_back,
            };
            self.asked.insert(link, asked);
        }
    }

    fn choose(&mut self, probes: &[Probe], goals: &[Goal], at: &Moment, now: i64) -> Vec<usize> {
        let (mut back, mut rest) = (Vec::new(), Vec::new());
        for (place, probe) in probes.iter().enumerate() {
            match self.of(probe).filter(|asked| now - asked.at < SITTING) {
                Some(asked) if asked.is_back => back.push((asked.turn, place)),
                Some(asked) if now - asked.at < REST => {}
                _ => rest.push(place),
            }
        }
        let first = back.into_iter().min();
        if let Some((_, place)) = first.filter(|(turn, _)| self.turn - turn >= BETWEEN) {
            return vec![place];
        }
        let others: Vec<Probe> = rest.iter().map(|&place| probes[place].clone()).collect();
        let chosen = self.inner.choose(&others, goals, at, now);
        if chosen.is_empty() {
            return first.into_iter().map(|(_, place)| place).collect();
        }
        chosen.into_iter().map(|at| rest[at]).collect()
    }
}

/// What a learner knows from Quizlet: the list is gone through until every word was answered right
/// since its last miss. Then it starts again.
#[derive(Default)]
pub struct Loop {
    known: BTreeSet<LinkEnd>,
    asked: HashMap<LinkEnd, usize>,
    turn: usize,
    has_begun: bool,
}

impl Chooser for Loop {
    fn name(&self) -> &str {
        "the list in a loop"
    }

    fn take(&mut self, record: &Record) {
        self.turn += 1;
        for (link, right) in results(record) {
            self.asked.insert(link.clone(), self.turn);
            if right < 0.5 {
                self.known.remove(&link);
            } else {
                self.known.insert(link);
            }
        }
    }

    fn choose(&mut self, probes: &[Probe], goals: &[Goal], _: &Moment, _: i64) -> Vec<usize> {
        if !self.has_begun {
            // It knows nothing of what was before the list.
            (self.known, self.asked, self.has_begun) = Default::default();
            self.has_begun = true;
        }
        let wanted = |link: &LinkEnd| goals.iter().any(|goal| goal.links.contains(link));
        let links = probes.iter().enumerate().filter_map(|(place, probe)| {
            let link = &probe.ask.need.uses().first()?.of;
            wanted(link).then_some((place, link))
        });
        let links: Vec<_> = links.collect();
        if links.iter().all(|(_, link)| self.known.contains(*link)) {
            self.known.clear();
        }
        let left = links.iter().filter(|(_, link)| !self.known.contains(*link));
        let first =
            left.min_by_key(|(place, link)| (self.asked.get(*link).copied().unwrap_or(0), *place));
        first.map(|(place, _)| *place).into_iter().collect()
    }
}
