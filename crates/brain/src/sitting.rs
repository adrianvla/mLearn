//! What was asked in this sitting, and whether it may be asked once more. An answer a moment after
//! the solution proves nothing, so none of this changes what is believed: it only says what is over.
use crate::index::LinkId;
use crate::math::days;
use std::collections::HashMap;

/// About two misses are the sign of a leech. This is one try more, and then it rests until another
/// day, so that nobody is stuck on one word.
const TRIES: u32 = 3;
/// So long without it, and it is another sitting. A night always is, also for somebody who sits down
/// a little earlier each day.
const APART: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
struct Asked {
    /// Tries in a row that did not go well. None: the last one did.
    missed: u32,
    at: i64,
    turn: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Sitting {
    asked: HashMap<LinkId, Asked>,
    /// How many answers there were.
    turn: u64,
    last: i64,
}

impl Sitting {
    /// `tried`: each link of one answer, and whether it was answered well.
    pub fn answered(&mut self, tried: &[(LinkId, bool)], at: i64) {
        if tried.is_empty() {
            return;
        }
        // A long history keeps nothing of old sittings. A device whose clock runs a day ahead ends none.
        if days(self.last, at) >= 1.0 {
            self.asked.retain(|_, asked| days(asked.at, at) < 2.0);
        }
        self.turn += 1;
        self.last = at;
        for &(link, is_well) in tried {
            let before = self.of(link, at).map_or(0, |asked| asked.missed);
            let asked = Asked {
                missed: if is_well { 0 } else { before + 1 },
                at,
                turn: self.turn,
            };
            self.asked.insert(link, asked);
        }
    }

    fn of(&self, link: LinkId, now: i64) -> Option<&Asked> {
        let asked = self.asked.get(&link);
        asked.filter(|asked| days(asked.at, now) < APART)
    }

    /// Missed, and not answered well since.
    pub fn is_missed(&self, link: LinkId, now: i64) -> bool {
        self.of(link, now).is_some_and(|asked| asked.missed > 0)
    }

    /// Whether it may come again in this sitting. None: it was not missed, or answered well since.
    pub fn has_tries(&self, link: LinkId, now: i64) -> Option<bool> {
        let asked = self.of(link, now).filter(|asked| asked.missed > 0)?;
        Some(asked.missed < TRIES)
    }

    pub fn is_tried(&self, link: LinkId, now: i64) -> bool {
        self.of(link, now).is_some()
    }

    /// When its next try comes: fewer tries first, and then what was tried longest ago. None: it
    /// is over for this sitting, or nothing else was asked since.
    pub fn next_try(&self, link: LinkId, now: i64) -> Option<(u32, u64)> {
        let asked = self.of(link, now)?;
        let may_return = (1..TRIES).contains(&asked.missed) && asked.turn < self.turn;
        may_return.then_some((asked.missed, asked.turn))
    }
}
