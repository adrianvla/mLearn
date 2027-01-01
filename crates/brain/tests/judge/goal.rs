//! Study minutes until a goal is really reached.
use super::{
    CAP, Case, DAILY, DAYS, Planner, TARGET, asks,
    episode::chosen,
    table::{mean, mean_and_error, table},
};
use crate::{
    bench::Learner,
    learners::{DAY, Dice, probes},
};
use mlearn_brain::{Counts, Goal, Map, Moment, Probe};
use mlearn_core::{Environment, history::LinkEnd};

const LINKS: usize = 40;
const WEAK: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    pub world: String,
    pub learner: String,
    pub seed: u64,
    pub planner: String,
    pub minutes: f64,
    pub days: usize,
    pub encounters: usize,
    pub reached: bool,
}

/// Every chooser starts with its own copy of the same learner.
pub fn goal(planners: &[Planner], case: &Case, seeds: &[u64]) -> Vec<Study> {
    let mut studies = Vec::new();
    for &seed in seeds {
        studies.extend(planners.iter().map(|planner| study(planner, case, seed)));
    }
    studies
}

/// Every goal link, and a few others that a chooser may prefer or ignore.
fn menu(map: &Map, links: &[LinkEnd], all: &[LinkEnd], dice: &mut Dice) -> Vec<Probe> {
    let typed = links.iter().map(|link| probes::typed(map, link));
    let mut menu: Vec<Probe> = typed.collect();
    for link in links.iter().step_by(3) {
        menu.push(asks::choice(map, link, dice));
    }
    for _ in 0..5 {
        menu.push(probes::typed(map, asks::pick(dice, all)));
    }
    menu
}

/// Links not managed yet, at random; the next weakest if there are too few.
fn weak(learner: &dyn Learner, all: &[LinkEnd], at: i64, dice: &mut Dice) -> Vec<LinkEnd> {
    let mut links: Vec<(f64, LinkEnd)> = all
        .iter()
        .map(|link| (learner.truth(link, at).max(WEAK), link.clone()))
        .collect();
    dice.shuffle(&mut links);
    links.sort_by(|one, other| one.0.total_cmp(&other.0));
    links
        .into_iter()
        .take(LINKS)
        .map(|(_, link)| link)
        .collect()
}

fn average(learner: &dyn Learner, links: &[LinkEnd], at: i64) -> f64 {
    let each = links.iter().map(|link| learner.truth(link, at));
    mean(&each.collect::<Vec<_>>())
}

fn study(planner: &Planner, case: &Case, seed: u64) -> Study {
    let mut seat = (case.make)(seed);
    let map = seat.learner.map().clone();
    let mut desk = (planner.make)(&seat);
    for record in seat.learner.past() {
        desk.chooser.take(&record);
    }
    let mut dice = Dice::new(seed, "goal");
    let all: Vec<LinkEnd> = map.links.keys().cloned().collect();
    let links = weak(seat.learner.as_ref(), &all, seat.start + 7 * DAY, &mut dice);
    let goals = [Goal {
        name: "goal".to_owned(),
        links: links.clone(),
        weight: 1.0,
        counts: Counts::Lasting,
    }];
    let review = Moment {
        environment: Environment::Review,
        interruption: 0.0,
    };
    let mut result = Study {
        world: case.world.clone(),
        learner: case.learner.clone(),
        seed,
        planner: planner.name.clone(),
        minutes: 0.0,
        days: 0,
        encounters: 0,
        reached: false,
    };
    if average(seat.learner.as_ref(), &links, seat.start + 7 * DAY) >= TARGET {
        result.reached = true;
        return result;
    }
    for day in 0..DAYS {
        result.days = day + 1;
        let mut now = seat.start + day as i64 * DAY;
        let mut today = 0.0;
        while today < DAILY && result.minutes < CAP {
            let menu = menu(&map, &links, &all, &mut dice);
            let probes = chosen(desk.chooser.as_mut(), &menu, &goals, &review, now);
            if probes.is_empty() {
                break;
            }
            let (record, minutes) = seat.learner.answer(&probes, &review, now);
            desk.chooser.take(&record);
            result.encounters += 1;
            result.minutes += minutes;
            today += minutes;
            now += (minutes * 60_000.0) as i64 + 1_000;
            let later = now + 7 * DAY;
            if average(seat.learner.as_ref(), &links, later) >= TARGET {
                result.reached = true;
                return result;
            }
        }
        if result.minutes >= CAP {
            break;
        }
    }
    result.minutes = CAP;
    result
}

/// Minutes of `planner` minus those of `reference`, and the standard error over all runs given.
pub fn compare(studies: &[Study], planner: &str, reference: &str) -> (f64, f64) {
    let of = |name: &str| -> Vec<&Study> {
        let own = studies.iter().filter(|study| study.planner == name);
        own.collect()
    };
    let others = of(reference);
    let mut gaps = Vec::new();
    for own in of(planner) {
        let same = |other: &&&Study| {
            (&other.world, &other.learner, other.seed) == (&own.world, &own.learner, own.seed)
        };
        let other = others.iter().find(same).expect("the reference ran too");
        gaps.push(own.minutes - other.minutes);
    }
    mean_and_error(&gaps)
}

pub fn studies_table(studies: &[Study]) -> String {
    let row = |study: &Study| {
        vec![
            study.world.clone(),
            study.learner.clone(),
            study.seed.to_string(),
            study.planner.clone(),
            format!("{:.1}", study.minutes),
            study.days.to_string(),
            study.encounters.to_string(),
            if study.reached { "yes" } else { "no" }.to_owned(),
        ]
    };
    let rows: Vec<_> = studies.iter().map(row).collect();
    let head = [
        "world",
        "learner",
        "seed",
        "chooser",
        "minutes",
        "days",
        "encounters",
        "reached",
    ];
    table(&head, &rows)
}
