//! Puts events in order, and works everything out again from where something changed.
use crate::evidence::{Evidence, read};
use crate::given::{Ask, Map};
use crate::index::{Index, LinkId, UNHEARD};
use crate::math::{chance, days, logit};
use crate::meeting::Meetings;
use crate::state::{LINKED, PERSONAL, PLAIN, State};
use crate::view::known;
use mlearn_core::history::{Def, Event, EventId, LinkEnd, Record, Said};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How many events lie between two saved copies of the state.
const STEP: usize = 256;

type Key = (i64, String, u64, EventId);

/// Where an event belongs among the others, whatever order they arrive in.
#[must_use]
pub fn order(record: &Record) -> (i64, String, u64, EventId) {
    let stamp = record.event.stamp();
    let (by, count) = stamp.map_or((String::new(), 0), |stamp| (stamp.by.clone(), stamp.c));
    (record.event.moment(|_| true), by, count, record.id.clone())
}

struct Entry {
    key: Key,
    record: Record,
    evidence: Evidence,
}

/// The learner as mLearn sees them. It can always be thrown away and built again.
pub struct Brain {
    pub(crate) index: Index,
    log: Vec<Entry>,
    places: HashMap<EventId, Key>,
    /// What the learner said about each link: known, unknown, or taken back.
    said: HashMap<LinkEnd, BTreeSet<Key>>,
    edits: HashMap<EventId, Vec<Record>>,
    /// What was shown for each link, to recognise a typed answer that belongs to another.
    pub(crate) shapes: BTreeMap<(String, String), BTreeSet<LinkEnd>>,
    /// How easily the package says two links are mixed up, the smaller name first.
    pub(crate) confuses: HashMap<(LinkEnd, LinkEnd), f64>,
    pub(crate) state: State,
    pub(crate) meetings: Meetings,
    /// How many events of the log the state holds.
    done: usize,
    /// The state as it was before the event at that position.
    copies: Vec<(usize, State)>,
}

/// How likely a link is managed now, from the answers about it and how this learner learns.
#[derive(Clone, Debug, PartialEq)]
pub struct Chance {
    pub manages: f64,
    /// Where the chance would lie two times out of three.
    pub between: (f64, f64),
    /// How likely it could be worked out from other links if it does not come. It explains
    /// and helps to choose, and is no part of the chance.
    pub works_out: f64,
    pub why: Why,
}

/// What the chance rests on, and what could lead to the link.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    /// How many whole answers about this very link. 0: only what is usual for the learner.
    pub answers: f64,
    pub misses: f64,
    /// The answered links it could be worked out from. No part of the chance.
    pub through: Vec<LinkEnd>,
    /// How much the plain curve and the personal numbers count.
    pub trust: [f64; 2],
}

impl Brain {
    #[must_use]
    pub fn new(map: &Map) -> Self {
        let index = Index::new(map);
        let state = State::new(&index);
        let confusions = map.confusions.iter().filter_map(|confusion| {
            let (one, other) = (
                index.names.same(&confusion.one),
                index.names.same(&confusion.other),
            );
            let key = (one.min(other).clone(), one.max(other).clone());
            Some((key, confusion.confuses?.clamp(0.0, 0.9)))
        });
        Self {
            confuses: confusions.collect(),
            index,
            log: Vec::new(),
            places: HashMap::new(),
            said: HashMap::new(),
            edits: HashMap::new(),
            shapes: BTreeMap::new(),
            state,
            meetings: Meetings::default(),
            done: 0,
            copies: Vec::new(),
        }
    }

    /// Adds one event. Where it belongs earlier, everything after it is worked out again.
    pub fn take(&mut self, record: &Record) {
        if let Some(from) = self.add(record) {
            self.work_out(from);
        }
    }

    /// Adds many events and works everything out once.
    pub fn take_all<'a>(&mut self, records: impl IntoIterator<Item = &'a Record>) {
        let first = records
            .into_iter()
            .filter_map(|record| self.add(record))
            .min();
        if let Some(from) = first {
            self.work_out(from);
        }
    }

    /// The position from which the state is no longer right.
    fn add(&mut self, record: &Record) -> Option<usize> {
        match &record.event {
            Event::Answer(_) | Event::Say(_) => self.insert(record),
            Event::Edit(edit) => {
                let edits = self.edits.entry(edit.of.clone()).or_default();
                if edits.iter().any(|known| known.id == record.id) {
                    return None;
                }
                edits.push(record.clone());
                self.meetings.change(&edit.of, edits);
                let at = self.position(self.places.get(&edit.of)?).ok()?;
                let edits = &self.edits[&edit.of];
                self.log[at].evidence = read(&self.log[at].record, edits, &mut self.index);
                Some(self.take_back(at).unwrap_or(at))
            }
            Event::Def(def) => {
                self.define(def);
                None
            }
            Event::Meeting(met) => {
                let edits = self.edits.get(&record.id).map_or(&[][..], Vec::as_slice);
                let at = record.event.moment(|_| true);
                self.meetings.take(&record.id, met, at, edits);
                None
            }
            Event::Pick(_) | Event::Sync(_) => None,
        }
    }

    /// For how many days the learner has been learning: since the first answer that counts or
    /// the first thing they met.
    pub(crate) fn learning_for(&self, now: i64) -> f64 {
        let counts = |entry: &&Entry| !entry.evidence.is_void && !entry.evidence.trials.is_empty();
        let answered = self.log.iter().find(counts).map(|entry| entry.key.0);
        let first = answered.into_iter().chain(self.meetings.first()).min();
        first.map_or(0.0, |first| days(first, now))
    }

    fn position(&self, key: &Key) -> Result<usize, usize> {
        self.log.binary_search_by(|entry| entry.key.cmp(key))
    }

    fn insert(&mut self, record: &Record) -> Option<usize> {
        if self.places.contains_key(&record.id) {
            return None;
        }
        let key = order(record);
        let at = self.position(&key).unwrap_or_else(|at| at);
        let edits = self.edits.get(&record.id).map_or(&[][..], Vec::as_slice);
        let evidence = read(record, edits, &mut self.index);
        self.places.insert(record.id.clone(), key.clone());
        let entry = Entry {
            key,
            record: record.clone(),
            evidence,
        };
        self.log.insert(at, entry);
        Some(self.take_back(at).unwrap_or(at))
    }

    /// What the learner said about a link counts until they take it back. Returns the first
    /// position from there on where that changed, if it is before `at`.
    fn take_back(&mut self, at: usize) -> Option<usize> {
        let Event::Say(say) = &self.log[at].record.event else {
            return None;
        };
        let (Said::Known(link) | Said::Unknown(link) | Said::Withdraw(link)) = &say.said else {
            return None;
        };
        let link = self.index.names.same(link).clone();
        let keys = self.said.entry(link.clone()).or_default();
        keys.insert(self.log[at].key.clone());
        let (mut first, mut is_taken_back) = (at, false);
        for key in self.said[&link].iter().rev() {
            let Ok(at) = self.position(key) else { continue };
            let evidence = &mut self.log[at].evidence;
            if evidence.withdraws {
                is_taken_back = true;
            } else if evidence.is_void != is_taken_back {
                evidence.is_void = is_taken_back;
                first = first.min(at);
            }
        }
        Some(first)
    }

    fn define(&mut self, def: &Def) {
        for (end, meaning) in &def.ends {
            let link = LinkEnd {
                link: def.link.clone(),
                end: end.clone(),
            };
            for shown in &meaning.shown {
                let shape = (shown.ch.clone(), shown.v.clone());
                self.shapes.entry(shape).or_default().insert(link.clone());
            }
        }
    }

    fn work_out(&mut self, from: usize) {
        if from < self.done {
            self.copies.retain(|(copy, _)| *copy <= from);
            let copy = self.copies.last().cloned();
            (self.done, self.state) = copy.unwrap_or_else(|| (0, State::new(&self.index)));
        }
        while let Some(entry) = self.log.get(self.done) {
            let last = self.copies.last().map_or(0, |(copy, _)| *copy);
            if self.done.is_multiple_of(STEP) && self.done > last {
                self.copies.push((self.done, self.state.clone()));
                // Close together near the end, far apart before it.
                let reach = |copy: usize| 4_usize << copy.trailing_zeros();
                self.copies
                    .retain(|(copy, _)| self.done - copy <= reach(*copy));
            }
            self.state.take(&self.index, &entry.evidence);
            self.done += 1;
        }
    }

    /// The chance that a checked answer is right: the same as if no link between items were known.
    #[must_use]
    pub fn right(&self, ask: &Ask, now: i64) -> f64 {
        let trust = self.state.trust();
        self.each(ask, now)
            .iter()
            .zip(trust)
            .map(|(chance, trust)| chance * trust)
            .sum()
    }

    /// The same under the plain curve, under the personal numbers, and with links between items
    /// added to those. The last one is for comparing only.
    #[must_use]
    pub fn each(&self, ask: &Ask, now: i64) -> [f64; 3] {
        let tree = self.index.tree(ask);
        let views = self.state.views(&self.index, &tree, now);
        [PLAIN, PERSONAL, LINKED].map(|model| {
            let manages = |link| known(&views, link, model);
            self.state.right(&tree, ask.options, &manages)
        })
    }

    /// How likely one link is managed without any help, and why.
    #[must_use]
    pub fn chance(&self, link: &LinkEnd, now: i64) -> Chance {
        let id = self.index.find(link).unwrap_or(UNHEARD);
        let view = self.state.view(&self.index, id, now);
        let trust = self.state.trust();
        let own = self.state.record(id);
        let answers = own.map_or(0.0, |own| own.weight);
        let manages = trust[PLAIN] * view.plain + trust[PERSONAL] * view.remembers;
        let error = libm::sqrt(view.doubt + view.pause_doubt() + 1.0 / (1.0 + answers));
        let shifted = |by: f64| chance(logit(manages) + by);
        Chance {
            manages,
            between: (shifted(-error), shifted(error)),
            works_out: view.works_out,
            why: Why {
                answers,
                misses: own.map_or(0.0, |own| own.misses),
                through: self.through(id),
                trust,
            },
        }
    }

    /// What one more try right after a miss adds for this learner to knowing a kind of link on a later day,
    /// in log-odds, with its standard error.
    #[must_use]
    pub fn soon(&self, kind: &str) -> (f64, f64) {
        let at = self.index.kinds.iter().position(|known| known == kind);
        self.state.habits.soon(at.unwrap_or(0), true)
    }

    fn through(&self, link: LinkId) -> Vec<LinkEnd> {
        let Some(info) = self.index.links.get(link) else {
            return Vec::new();
        };
        let inferences = info.inferences.iter().map(|&at| &self.index.inferences[at]);
        let ready = inferences.filter(|inference| {
            let mut from = inference.from.iter();
            from.all(|&from| self.state.record(from).is_some_and(|own| own.weight > 0.0))
        });
        let links: BTreeSet<_> = ready.flat_map(|inference| &inference.from).collect();
        links
            .into_iter()
            .map(|&from| self.index.links[from].name.clone())
            .collect()
    }
}
