//! An evening of watching, and a deadline that goes away again.
use super::{Case, Planner, asks};
use crate::{
    bench::Chooser,
    learners::{DAY, Dice, probes},
};
use mlearn_brain::{Counts, Goal, Map, Moment, Probe};
use mlearn_core::{
    Environment,
    history::{LinkEnd, Share},
};

const MOMENTS: usize = 300;
const APART: i64 = 24 * 60_000 / MOMENTS as i64;
const MENUS: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    pub planner: String,
    pub moments: usize,
    /// Moments at which something was asked.
    pub asked: usize,
    /// Answering and being interrupted.
    pub minutes: f64,
}

impl Episode {
    pub fn quiet(&self) -> f64 {
        1.0 - self.asked as f64 / self.moments as f64
    }
}

/// What the chooser wants to ask of the menu, each once.
pub fn chosen<'a>(
    chooser: &mut dyn Chooser,
    menu: &'a [Probe],
    goals: &[Goal],
    at: &Moment,
    now: i64,
) -> Vec<&'a Probe> {
    let mut positions = chooser.choose(menu, goals, at, now);
    positions.sort_unstable();
    positions.dedup();
    let count = menu.len();
    let probe = |at| {
        let who = chooser.name();
        menu.get(at)
            .unwrap_or_else(|| panic!("{who} chose {at} of {count}"))
    };
    positions.into_iter().map(probe).collect()
}

fn goal(links: &[LinkEnd], by: Option<i64>) -> [Goal; 1] {
    [Goal {
        name: "goal".to_owned(),
        links: links.iter().take(30).cloned().collect(),
        weight: 1.0,
        counts: by.map_or(Counts::Lasting, Counts::At),
    }]
}

fn moment(map: &Map, asked: &[LinkEnd], all: &[LinkEnd], dice: &mut Dice) -> Vec<Probe> {
    let count = 1 + dice.below(3);
    let probe = |_| {
        let from = if dice.chance(0.7) { asked } else { all };
        let link = asks::pick(dice, from).clone();
        match dice.unit() {
            ..0.4 => probes::typed(map, &link),
            ..0.7 => asks::choice(map, &link, dice),
            _ => probes::with_help(probes::typed(map, &link), &link, Share::Part),
        }
    };
    (0..count).map(probe).collect()
}

pub fn episode(planner: &Planner, case: &Case, seed: u64) -> Episode {
    let mut seat = (case.make)(seed);
    let map = seat.learner.map().clone();
    let mut desk = (planner.make)(&seat);
    let past = seat.learner.past();
    past.iter().for_each(|record| desk.chooser.take(record));
    let asked = asks::asked(&map, &past);
    let all: Vec<LinkEnd> = map.links.keys().cloned().collect();
    let mut dice = Dice::new(seed, "episode");
    let goals = goal(&all, None);
    let watching = Moment {
        environment: Environment::Watch,
        interruption: 0.5,
    };
    let mut result = Episode {
        planner: planner.name.clone(),
        moments: MOMENTS,
        asked: 0,
        minutes: 0.0,
    };
    let mut now = seat.start;
    for _ in 0..MOMENTS {
        now += APART;
        let menu = moment(&map, &asked, &all, &mut dice);
        let probes = chosen(desk.chooser.as_mut(), &menu, &goals, &watching, now);
        if probes.is_empty() {
            continue;
        }
        let (record, minutes) = seat.learner.answer(&probes, &watching, now);
        desk.chooser.take(&record);
        result.asked += 1;
        result.minutes += minutes + watching.interruption;
        now += (minutes * 60_000.0) as i64;
    }
    result
}

/// What differs once a deadline is gone again. No changes: nothing was left behind.
#[derive(Clone, Debug, PartialEq)]
pub struct Deadline {
    pub planner: String,
    pub choices_changed: usize,
    pub forecasts_changed: usize,
    /// For information: choices that the deadline itself changed.
    pub choices_moved: usize,
}

/// Choices per menu, and the exact bits of every forecast.
type Round = (Vec<Vec<usize>>, Vec<u64>);

pub fn deadline(planner: &Planner, case: &Case, seed: u64) -> Deadline {
    let mut seat = (case.make)(seed);
    let map = seat.learner.map().clone();
    let past = seat.learner.past();
    let mut desks = [(planner.make)(&seat), (planner.make)(&seat)];
    for record in &past {
        let each = desks.iter_mut();
        each.for_each(|desk| desk.chooser.take(record));
    }
    let asked = asks::asked(&map, &past);
    let mut dice = Dice::new(seed, "deadline");
    let mut menu = || -> Vec<Probe> {
        let each = (0..12).map(|_| asks::check(&map, &asked, &asked, &mut dice));
        each.collect()
    };
    let menus: Vec<_> = (0..MENUS).map(|_| menu()).collect();
    let review = Moment {
        environment: Environment::Review,
        interruption: 0.0,
    };
    let start = seat.start;
    let mut round = |desk: usize, by: Option<i64>| -> Round {
        let desk = &mut desks[desk];
        let goals = goal(&asked, by);
        let (mut choices, mut forecasts) = (Vec::new(), Vec::new());
        for (at, menu) in menus.iter().enumerate() {
            let now = start + at as i64 * 60_000;
            choices.push(desk.chooser.choose(menu, &goals, &review, now));
            if let Some(right) = &desk.right {
                forecasts.extend(menu.iter().map(|probe| right(&probe.ask, now).to_bits()));
            }
        }
        (choices, forecasts)
    };
    let before = round(0, None);
    let during = round(0, Some(start + 7 * DAY));
    let after = round(0, None);
    let never = round(1, None);
    Deadline {
        planner: planner.name.clone(),
        choices_changed: differ(&before.0, &after.0) + differ(&never.0, &after.0),
        forecasts_changed: differ(&before.1, &after.1) + differ(&never.1, &after.1),
        choices_moved: differ(&before.0, &during.0),
    }
}

fn differ<T: PartialEq>(one: &[T], other: &[T]) -> usize {
    let pairs = one.iter().zip(other);
    pairs.filter(|(one, other)| one != other).count()
}
