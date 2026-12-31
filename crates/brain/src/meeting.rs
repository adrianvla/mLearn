//! How often a link is expected to come up: as often as the learner's own films, books and
//! conversations brought up what it belongs to. It decides what is worth asking and never what
//! is believed.
use crate::evidence::{ordered, undone};
use mlearn_core::history::{Change, Dot, EventId, Meeting, Occurrence, Record};
use std::collections::{BTreeSet, HashMap};

struct Counted {
    at: i64,
    entries: Vec<Occurrence>,
    is_undone: bool,
}

/// Everything that was in front of the learner, counted. The order it arrived in is lost.
#[derive(Default)]
pub(crate) struct Meetings {
    each: HashMap<EventId, Counted>,
    times: HashMap<Dot, u32>,
    all: u32,
}

impl Meetings {
    pub fn take(&mut self, id: &EventId, met: &Meeting, at: i64, edits: &[Record]) {
        if self.each.contains_key(id) {
            return;
        }
        let meeting = Counted {
            at,
            entries: met.occ.clone(),
            is_undone: false,
        };
        self.each.insert(id.clone(), meeting);
        self.count(id, edits, u32::saturating_add);
    }

    /// One more change to an event, the last in `edits`.
    pub fn change(&mut self, id: &EventId, edits: &[Record]) {
        let before = edits.split_last().map_or(edits, |(_, before)| before);
        self.count(id, before, u32::saturating_sub);
        self.count(id, edits, u32::saturating_add);
    }

    fn count(&mut self, id: &EventId, edits: &[Record], with: fn(u32, u32) -> u32) {
        let Some(meeting) = self.each.get_mut(id) else {
            return;
        };
        meeting.is_undone = undone(id, edits);
        if meeting.is_undone {
            return;
        }
        let changes = ordered(id, edits);
        for (at, entry) in meeting.entries.iter().enumerate() {
            let chosen = changes.iter().rev().find_map(|change| match change {
                Change::Choose { entry, on } if *entry == at => Some(on.as_slice()),
                _ => None,
            });
            let chosen = chosen.unwrap_or_default().iter();
            let chosen = chosen.filter_map(|&at| entry.cand.get(at)).flatten();
            let dots: BTreeSet<&Dot> = entry.dots.iter().chain(chosen).collect();
            self.all = with(self.all, 1);
            for dot in dots {
                let times = self.times.entry(dot.clone()).or_default();
                *times = with(*times, 1);
            }
        }
    }

    /// The first moment something was in front of the learner.
    pub fn first(&self) -> Option<i64> {
        let counted = self.each.values().filter(|meeting| !meeting.is_undone);
        counted.map(|meeting| meeting.at).min()
    }

    /// How often something will come up while the learner meets as much again as so far: as
    /// often as it did, and once more, because what was never met may still come. `share` is
    /// how often the package says it comes up, and `usual` the same for its usual link: that
    /// decides until enough was met to know better.
    pub fn expected(&self, about: Option<&Dot>, share: Option<f64>, usual: Option<f64>) -> f64 {
        let times = about.and_then(|about| self.times.get(about)).copied();
        let again = f64::from(times.unwrap_or(0)) + 1.0;
        let all = f64::from(self.all);
        match (share, usual) {
            (Some(share), Some(usual)) => again * (all + 1.0 / usual) / (all + 1.0 / share),
            _ => again,
        }
    }
}
