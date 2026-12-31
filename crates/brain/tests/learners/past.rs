//! Months of a made-up life with mLearn, day by day.
use super::{
    dice::Dice,
    pen::{OLD_RELEASE, PHONE, Pen, RELEASE, releases},
    person::Person,
    world::DAY,
};
use mlearn_brain::Probe;
use mlearn_core::{
    Environment,
    history::{Answer, Change, Correction, Event, EventId, Got, Judge, LinkEnd, Origin, Said},
};

pub const ORIGIN: i64 = 1_699_999_200_000 / DAY * DAY;
const HOUR: i64 = DAY / 24;

/// How long and how full the past is.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub words: usize,
    pub days: usize,
    pub answers: usize,
}

pub struct Story<'a> {
    pub person: &'a mut Person,
    pub pen: &'a mut Pen,
    /// What is studied and when. Apart from the person's own luck.
    pub dice: Dice,
    pub size: Size,
    pub(super) asked: Vec<i64>,
    done: usize,
    /// A slip that will be noticed a few answers later.
    slip: Option<(usize, EventId, Change)>,
}

impl<'a> Story<'a> {
    pub fn new(person: &'a mut Person, pen: &'a mut Pen, dice: Dice, size: Size) -> Self {
        let asked = vec![0; person.land.things.len()];
        Self {
            person,
            pen,
            dice,
            size,
            asked,
            done: 0,
            slip: None,
        }
    }

    pub fn live(&mut self) {
        let mut eager = 1.0;
        for day in 0..self.size.days {
            let left = self.size.answers - self.done;
            let days_left = self.size.days - day;
            if day % 14 == 0 {
                eager = self.dice.spread(0.5);
            }
            if days_left > 1 && !self.dice.chance((0.65 * eager).min(0.95)) {
                continue;
            }
            let usual = left as f64 / days_left as f64 / 0.65;
            let count = if days_left == 1 {
                left
            } else {
                ((usual * self.dice.spread(0.7)) as usize).min(left)
            };
            let mut now = ORIGIN + day as i64 * DAY + 7 * HOUR;
            now += (self.dice.unit() * 6.0 * HOUR as f64) as i64;
            for _ in 0..count {
                now += self.dice.between(6_000.0, 30_000.0) as i64;
                self.answer(now);
            }
            if self.dice.chance(0.6) {
                self.meet(ORIGIN + day as i64 * DAY + 20 * HOUR);
            }
        }
    }

    /// How many things have come up so far; new ones keep coming.
    pub(super) fn introduced(&self) -> usize {
        let part = (self.done + 1) as f64 / self.size.answers as f64;
        let all = self.person.land.things.len();
        ((all as f64 * part.powf(0.8)).ceil() as usize).clamp(all.min(6), all)
    }

    pub(super) fn thing(&mut self) -> usize {
        let known = self.introduced();
        if self.dice.chance(0.3) {
            return known - 1 - self.dice.below(known.min(6));
        }
        let (one, other) = (self.dice.below(known), self.dice.below(known));
        if self.asked[one] <= self.asked[other] {
            one
        } else {
            other
        }
    }

    fn answer(&mut self, now: i64) {
        let outside = self.done < self.size.answers / 8;
        let probes = self.probes(now, outside);
        let judge = if outside {
            Judge::Outside
        } else if probes.iter().any(|probe| probe.ask.options > 0) {
            Judge::Check
        } else if self.dice.chance(self.person.nature.rates) {
            Judge::Learner
        } else {
            Judge::Check
        };
        let origin = if outside {
            self.pen.import(now)
        } else {
            Origin::Device(self.pen.stamp(PHONE, now))
        };
        let release = if outside { OLD_RELEASE } else { RELEASE };
        let asked: Vec<&Probe> = probes.iter().collect();
        let how = (origin, judge);
        let (mut answer, _) = self
            .person
            .encounter(&asked, Environment::Review, now, how, release);
        self.done += 1;
        let links = |answer: &Answer| -> Vec<LinkEnd> {
            let uses = answer.parts.iter().flat_map(|part| part.need.uses());
            uses.map(|link| link.of.clone()).collect()
        };
        let links = links(&answer);
        self.pen.define(&self.person.land, &links);
        let slip = (!outside && self.slip.is_none())
            .then(|| self.slips(&mut answer))
            .flatten();
        let id = self.pen.write(Event::Answer(answer));
        if let Some(change) = slip {
            self.slip = Some((self.done + 1 + self.dice.below(6), id, change));
        } else if self.slip.as_ref().is_some_and(|(at, ..)| *at <= self.done) {
            let (_, of, change) = self.slip.take().expect("just seen");
            self.pen.edit(now + 2_000, of, change);
        } else if self.dice.chance(0.01) {
            let link = links[0].clone();
            let known = self.dice.chance(self.person.truth(&link, now));
            let said = if known {
                Said::Known(link)
            } else {
                Said::Unknown(link)
            };
            self.pen.say(now + 2_000, said);
        }
    }

    /// Now and then something else is saved than what the learner meant.
    fn slips(&mut self, answer: &mut Answer) -> Option<Change> {
        let throw = self.dice.unit();
        if throw < 0.007 {
            return Some(Change::Undo);
        }
        if throw > 0.02 || answer.parts.iter().any(|part| part.judge == Judge::Check) {
            return None;
        }
        let meant = |(at, part): (usize, &mlearn_core::history::Part)| Correction {
            was: at + 1,
            need: part.need.clone(),
            got: part.got,
            judge: part.judge,
            how: part.how.clone(),
            free: part.free,
            raw: part.raw.clone(),
        };
        let parts = answer.parts.iter().enumerate().map(meant).collect();
        for part in &mut answer.parts {
            part.how = None;
            part.got = if part.got == Got::Right {
                Got::Wrong
            } else {
                Got::Right
            };
        }
        Some(Change::Replace {
            rel: releases(RELEASE),
            parts,
        })
    }
}
