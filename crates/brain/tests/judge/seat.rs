//! Who is judged, and on whom.
use super::simple::{Constant, Oracle};
use crate::{
    bench::{Chooser, Forecaster, Learner},
    learners::{Kind, Mind, Player, Size, World, cast},
};
use mlearn_brain::{Ask, Map};
use mlearn_core::history::LinkEnd;
use std::rc::Rc;

/// The real chance of a right checked answer.
pub type Real = Rc<dyn Fn(&Ask, i64) -> f64>;

/// A learner ready to be judged, and what only the judge may know.
pub struct Seat {
    pub learner: Box<dyn Learner>,
    pub real: Real,
    /// Every memory as it really is.
    pub mind: Rc<dyn Fn(&LinkEnd, i64) -> Option<Mind>>,
    /// How long this learner takes, against what is usual.
    pub slow: f64,
    /// The first moment after the past, and after the break if there is one.
    pub start: i64,
    /// Halfway through the past.
    pub turn: i64,
    pub has_break: bool,
    pub planted: Option<(LinkEnd, LinkEnd)>,
    /// All pairs this learner really mixes up, planted or not.
    pub mixed: Vec<(LinkEnd, LinkEnd)>,
}

impl Seat {
    pub fn new(player: Player) -> Self {
        let (known, seen) = (player.clone(), player.clone());
        Self {
            mind: Rc::new(move |link, now| seen.mind(link, now)),
            slow: player.nature().slow,
            real: Rc::new(move |ask, now| known.real(ask, now)),
            start: player.start(),
            turn: player.turn(),
            has_break: player.kind.has_break(),
            planted: player.planted(),
            mixed: player.mixed(),
            learner: Box::new(player),
        }
    }
}

/// One learner in one world, for any seed.
pub struct Case {
    pub world: String,
    pub learner: String,
    pub make: Box<dyn Fn(u64) -> Seat>,
}

/// The ten learners in their worlds.
pub fn cases(size: Size) -> Vec<Case> {
    let case = |(world, kind): (World, Kind)| Case {
        world: world.name().to_owned(),
        learner: kind.name().to_owned(),
        make: Box::new(move |seed| Seat::new(Player::new(world, kind, seed, size))),
    };
    cast().into_iter().map(case).collect()
}

/// The cases of two learners, in each world that has both.
pub fn both<'a>(cases: &'a [Case], one: &str, other: &str) -> Vec<(&'a Case, &'a Case)> {
    let firsts = cases.iter().filter(|case| case.learner == one);
    let pair = |first: &'a Case| {
        let same = |case: &&Case| case.learner == other && case.world == first.world;
        Some((first, cases.iter().find(same)?))
    };
    firsts.filter_map(pair).collect()
}

type Make = Box<dyn Fn(&Seat) -> Box<dyn Forecaster>>;

/// Makes a new forecaster for every learner.
pub struct Entrant {
    pub name: String,
    pub(super) make: Make,
}

impl Entrant {
    pub fn new(name: &str, make: impl Fn(&Map) -> Box<dyn Forecaster> + 'static) -> Self {
        Self {
            name: name.to_owned(),
            make: Box::new(move |seat| make(seat.learner.map())),
        }
    }

    /// Always the same chance.
    pub fn constant(chance: f64) -> Self {
        let name = format!("always {chance}");
        Self::new(&name, move |_| Box::new(Constant(chance)))
    }

    /// Reads the real chance. No model can be expected to reach it.
    pub fn oracle() -> Self {
        Self {
            name: "oracle".to_owned(),
            make: Box::new(|seat| Box::new(Oracle(seat.real.clone()))),
        }
    }
}

/// A chooser, with the forecast it works from if it has one.
pub struct Desk {
    pub chooser: Box<dyn Chooser>,
    pub right: Option<Real>,
}

/// Makes a new chooser for every learner.
pub struct Planner {
    pub name: String,
    pub(super) make: Box<dyn Fn(&Seat) -> Desk>,
}

impl Planner {
    pub fn new(name: &str, make: impl Fn(&Map) -> Desk + 'static) -> Self {
        Self::knowing(name, move |seat| make(seat.learner.map()))
    }

    /// One that may know the truth. Nobody who is judged is made like this.
    pub(super) fn knowing(name: &str, make: impl Fn(&Seat) -> Desk + 'static) -> Self {
        Self {
            name: name.to_owned(),
            make: Box::new(make),
        }
    }
}
