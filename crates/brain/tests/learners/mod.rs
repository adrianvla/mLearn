//! Ten made-up learners in five made-up worlds. Written without seeing any model.
//!
//! What is true in a world is said on [`World`], and about a learner on [`Kind`].
//! A person starts with what they learned earlier, then lives through a [`Story`].
//! Everything follows from the seed: the person, their luck, and what they are asked.
#![allow(
    dead_code,
    unused_imports,
    reason = "each test program uses another part of this"
)]
mod asking;
mod dice;
mod land;
mod meeting;
mod nature;
mod past;
mod pen;
mod person;
pub mod probes;
mod reply;
mod said;
mod world;

pub use dice::Dice;
pub use nature::{Kind, Nature};
pub use past::{ORIGIN, Size};
pub use world::{Again, Bent, Contact, DAY, Mind, Trace, World};

use crate::bench::Learner;
use land::Land;
use mlearn_brain::{Ask, Map, Moment, Probe};
use mlearn_core::{
    Environment,
    history::{Event, Judge, LinkEnd, Origin, Record},
};
use past::Story;
use pen::{PHONE, Pen, RELEASE};
use person::Person;
use std::{cell::RefCell, rc::Rc};

/// How long `Stopped` and `Abroad` are away, in days.
pub const BREAK: i64 = 182;
/// So many days after the past the people of a world that turns change.
pub const LATER: i64 = 90;
/// Answers given in this environment are always checked.
pub const CHECKED: Environment = Environment::Assessment;
pub const USUAL: Size = Size {
    words: 45,
    days: 240,
    answers: 1_100,
};

struct Life {
    person: Person,
    pen: Pen,
    lived: bool,
}

/// A learner to test with. Clones are the same learner, not a copy.
#[derive(Clone)]
pub struct Player {
    pub kind: Kind,
    pub world: World,
    land: Rc<Land>,
    life: Rc<RefCell<Life>>,
    size: Size,
    seed: u64,
}

impl Player {
    pub fn new(world: World, kind: Kind, seed: u64, size: Size) -> Self {
        let land = Rc::new(if kind == Kind::Signer {
            Land::signed(size.words)
        } else {
            Land::spoken(size.words)
        });
        let who = format!("{} {}", world.name(), kind.person());
        let nature = kind.nature(&land, &mut Dice::new(seed, &who));
        let turn = if kind == Kind::Changing {
            ORIGIN + size.days as i64 / 2 * DAY
        } else if world.turns() {
            ORIGIN + size.days as i64 * DAY + LATER * DAY
        } else {
            i64::MAX
        };
        let luck = Dice::new(seed, &format!("{who} luck {}", kind == Kind::TwinOther));
        let youth = Dice::new(seed, &format!("{who} youth"));
        let person = Person::new(world, nature, land.clone(), (youth, luck), (ORIGIN, turn));
        let life = Life {
            person,
            pen: Pen::default(),
            lived: false,
        };
        Self {
            kind,
            world,
            land,
            life: Rc::new(RefCell::new(life)),
            size,
            seed,
        }
    }

    /// The first moment after the past, and after the break if there is one.
    pub fn start(&self) -> i64 {
        let away = if self.kind.has_break() { BREAK } else { 0 };
        ORIGIN + (self.size.days as i64 + away) * DAY + DAY / 2
    }

    /// Halfway through the past. Only `Changing` really changes there.
    pub fn turn(&self) -> i64 {
        ORIGIN + self.size.days as i64 / 2 * DAY
    }

    pub fn nature(&self) -> Nature {
        self.life.borrow().person.nature.clone()
    }

    /// The real chance of a right checked answer, for the judge and its oracle.
    pub fn real(&self, ask: &Ask, now: i64) -> f64 {
        self.life.borrow().person.real(ask, now)
    }

    /// One memory as it really is, for the judge and its yardstick.
    pub fn mind(&self, link: &LinkEnd, now: i64) -> Option<Mind> {
        self.life.borrow().person.mind(link, now)
    }

    /// The mix-up nobody told the package about.
    pub fn planted(&self) -> Option<(LinkEnd, LinkEnd)> {
        let mix_up = self.life.borrow().person.nature.mix_up;
        mix_up.map(|(one, other, _)| {
            let link = |at: usize| self.land.spots[at].link.clone();
            (link(one), link(other))
        })
    }

    /// Every pair this learner really takes for each other.
    pub fn mixed(&self) -> Vec<(LinkEnd, LinkEnd)> {
        let listed = self.land.map.confusions.iter();
        let listed = listed.filter(|_| self.world.listed_confusion() > 0.0);
        let listed = listed.map(|confusion| (confusion.one.clone(), confusion.other.clone()));
        self.planted().into_iter().chain(listed).collect()
    }
}

impl Learner for Player {
    fn name(&self) -> &str {
        self.kind.name()
    }

    fn map(&self) -> &Map {
        &self.land.map
    }

    fn past(&mut self) -> Vec<Record> {
        let mut life = self.life.borrow_mut();
        let Life { person, pen, lived } = &mut *life;
        assert!(!*lived, "a life is lived once");
        *lived = true;
        let days = format!("{} {} days", self.world.name(), self.kind.person());
        let other = self.kind == Kind::TwinOther;
        let dice = Dice::new(self.seed, &format!("{days} {other}"));
        Story::new(person, pen, dice, self.size).live();
        if self.kind == Kind::Abroad {
            let home = ORIGIN + self.size.days as i64 * DAY;
            person.live_abroad(home, home + BREAK * DAY);
        }
        std::mem::take(&mut pen.written)
    }

    fn answer(&mut self, probes: &[&Probe], at: &Moment, now: i64) -> (Record, f64) {
        assert!(!probes.is_empty(), "an encounter asks something");
        let mut life = self.life.borrow_mut();
        let Life { person, pen, .. } = &mut *life;
        let has_options = probes.iter().any(|probe| probe.ask.options > 0);
        let rates = person.nature.rates;
        let judge = if at.environment == CHECKED || has_options || !person.dice.chance(rates) {
            Judge::Check
        } else {
            Judge::Learner
        };
        let origin = Origin::Device(pen.stamp(PHONE, now));
        let (answer, minutes) =
            person.encounter(probes, at.environment, now, (origin, judge), RELEASE);
        (Pen::record(Event::Answer(answer)), minutes)
    }

    fn truth(&self, link: &LinkEnd, now: i64) -> f64 {
        self.life.borrow().person.truth(link, now)
    }
}

/// Every learner in every world it makes sense in.
pub fn cast() -> Vec<(World, Kind)> {
    let each = |kind: Kind| kind.worlds().iter().map(move |&world| (world, kind));
    Kind::ALL.into_iter().flat_map(each).collect()
}

/// 140,000 answers over about 20,000 links, for speed tests only.
pub fn big(seed: u64) -> (Map, Vec<Record>) {
    let size = Size {
        words: 4_650,
        days: 900,
        answers: 140_000,
    };
    let mut player = Player::new(World::Amber, Kind::TwinOne, seed, size);
    let past = player.past();
    (player.map().clone(), past)
}
