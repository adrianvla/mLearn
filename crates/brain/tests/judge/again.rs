//! How much is held over half a year, and what that says about asking again on the same day.
use super::{Planner, Seat, episode::chosen, table::mean};
use crate::{
    bench::{Learner, models::results},
    learners::{Again, DAY, Dice, Kind, LATER, ORIGIN, Player, Size, World, probes},
};
use mlearn_brain::{Counts, Goal, Map, Moment, Probe};
use mlearn_core::{
    Environment,
    history::{Event, LinkEnd, Record, Scaffold, ScaffoldKind, Share, ShownScaffold},
};
use std::collections::{BTreeMap, HashMap};

/// So many days are judged, and so many make one stretch of the report.
pub const HALF_YEAR: usize = 180;
pub const STRETCH: usize = 30;
/// Two tries of a link within so many milliseconds are on the same day.
const SITTING: i64 = DAY / 4;
const HOUR: i64 = 3_600_000;
const PAST: Size = Size {
    words: 60,
    days: 90,
    answers: 500,
};
const LIST: usize = 24;

/// What the learner wants.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Aim {
    /// A short list, with its test in two days. Nothing counts but the test.
    Test,
    /// A month of one kind of ability, and nothing afterwards. Every day of the half year counts.
    OneKind,
    /// Everything there is, over the half year.
    Months,
}

impl Aim {
    pub const ALL: [Self; 3] = [Self::Test, Self::OneKind, Self::Months];

    pub fn name(self) -> &'static str {
        match self {
            Self::Test => "test in two days",
            Self::OneKind => "a month of one kind",
            Self::Months => "everything",
        }
    }

    /// On how many days the learner studies, how many minutes, and how many days count.
    pub(super) fn plan(self) -> (usize, f64, usize) {
        match self {
            Self::Test => (2, 8.0, 2),
            Self::OneKind => (30, 5.0, HALF_YEAR),
            Self::Months => (HALF_YEAR, 4.0, HALF_YEAR),
        }
    }
}

/// By which share another try on the same day really helps with a link at a moment. Only the
/// yardstick may know it.
pub fn helps(map: &Map, again: Again, link: &LinkEnd, now: i64) -> f64 {
    let kind = map.links.get(link).map_or("", |facts| facts.kind.as_str());
    let [before, after] = World::Spaced(again).soon(kind);
    let turn = ORIGIN + (PAST.days as i64 + LATER) * DAY;
    if now < turn { before } else { after }
}

/// What came of one learner under one chooser.
#[derive(Clone, Debug)]
pub struct Held {
    pub world: &'static str,
    pub aim: Aim,
    pub seed: u64,
    pub planner: String,
    /// The share of what is wanted that is really managed: at the test, or the mean over the days.
    pub share: f64,
    pub minutes: f64,
    /// The same share for every stretch.
    pub stretches: Vec<f64>,
    /// Of the misses in a stretch, the share after which the link was asked again on the same day.
    pub back: Vec<f64>,
    /// Of all answers, the share for a link that was right already on the same day.
    pub repeats: f64,
    /// What the chooser believed at the end of each stretch about soon tries, for what is heard and for
    /// what is read. Empty: it learns nothing about them.
    pub learned: Vec<[(f64, f64); 2]>,
}

fn wanted(seat: &Seat, aim: Aim, seed: u64) -> Vec<LinkEnd> {
    let links = &seat.learner.map().links;
    let all = links.iter();
    match aim {
        Aim::Months => all.map(|(link, _)| link.clone()).collect(),
        Aim::OneKind => {
            let said = all.filter(|(_, facts)| facts.kind == "said");
            said.map(|(link, _)| link.clone()).collect()
        }
        Aim::Test => {
            let day = seat.start + 2 * DAY;
            let mut weak: Vec<LinkEnd> = all.map(|(link, _)| link.clone()).collect();
            weak.retain(|link| seat.learner.truth(link, day) < 0.6);
            Dice::new(seed, "list").shuffle(&mut weak);
            weak.truncate(LIST);
            weak
        }
    }
}

/// Says on an answer, as the app does, which of its solutions were shown within the last hour. It is only
/// on what is saved: the learner does as they do.
fn label(record: &mut Record, shown: &mut HashMap<LinkEnd, i64>, now: i64) {
    let links = results(record).into_iter().map(|(link, _)| link);
    let before = links.filter(|link| {
        let last = shown.insert(link.clone(), now);
        last.is_some_and(|last| now - last < HOUR)
    });
    let gives: BTreeMap<_, _> = before.map(|link| (link, Share::All)).collect();
    let Event::Answer(answer) = &mut record.event else {
        return;
    };
    if !gives.is_empty() {
        let kind = ScaffoldKind::SolutionBefore;
        let scaffold = Scaffold { kind, gives };
        let all = answer.scaffolds.get_or_insert_default();
        all.push(ShownScaffold { ms: 0, scaffold });
    }
}

/// One learner, one aim, one chooser.
pub fn held(planner: &Planner, again: Again, aim: Aim, seed: u64) -> Held {
    let player = Player::new(World::Spaced(again), Kind::TwinOne, seed, PAST);
    let mut seat = Seat::new(player);
    let map = seat.learner.map().clone();
    let mut desk = (planner.make)(&seat);
    for record in seat.learner.past() {
        desk.chooser.take(&record);
    }
    let (days, daily, counted) = aim.plan();
    let links = wanted(&seat, aim, seed);
    let goals = [Goal {
        name: aim.name().to_owned(),
        links: links.clone(),
        weight: 1.0,
        counts: match aim {
            Aim::Test => Counts::At(seat.start + 2 * DAY),
            Aim::OneKind | Aim::Months => Counts::Lasting,
        },
    }];
    let mut menu: Vec<Probe> = links.iter().map(|link| probes::typed(&map, link)).collect();
    let review = Moment {
        environment: Environment::Review,
        interruption: 0.0,
    };
    let (mut shares, mut minutes, mut learned) = (Vec::new(), 0.0, Vec::new());
    let (mut missed, mut back) = (
        vec![0.0; counted.div_ceil(STRETCH)],
        vec![0.0; counted.div_ceil(STRETCH)],
    );
    let (mut answers, mut repeats) = (0.0_f64, 0.0);
    let mut shown = HashMap::new();
    for day in 0..=counted {
        let mut now = seat.start + day as i64 * DAY;
        let each = links.iter().map(|link| seat.learner.truth(link, now));
        shares.push(mean(&each.collect::<Vec<_>>()));
        if day % STRETCH == 0 || day == counted {
            let [heard, read] = ["heard", "read"].map(|kind| desk.chooser.soon(kind));
            learned.extend(heard.zip(read).map(|(heard, read)| [heard, read]));
        }
        let mut sat = HashMap::<LinkEnd, bool>::new();
        let (mut today, mut open) = (0.0, HashMap::<LinkEnd, i64>::new());
        while day < days && today < daily {
            let probes = chosen(desk.chooser.as_mut(), &menu, &goals, &review, now);
            if probes.is_empty() {
                break;
            }
            let stretch = day / STRETCH;
            let (mut record, took) = seat.learner.answer(&probes, &review, now);
            label(&mut record, &mut shown, now);
            for (link, _) in results(&record) {
                let same = menu
                    .iter_mut()
                    .filter(|probe| probe.ask.need.uses().iter().any(|of| of.of == link));
                same.for_each(|probe| drop(probe.seen.insert(link.clone(), now)));
            }
            for (link, right) in results(&record) {
                answers += 1.0;
                if sat.insert(link.clone(), right >= 0.5) == Some(true) {
                    repeats += 1.0;
                }
                let is_again = open.remove(&link).is_some_and(|at| now - at < SITTING);
                back[stretch] += f64::from(u8::from(is_again));
                if right < 0.5 {
                    missed[stretch] += 1.0;
                    open.insert(link, now);
                }
            }
            desk.chooser.take(&record);
            today += took;
            now += (took * 60_000.0) as i64 + 1_000;
        }
        minutes += today;
    }
    let later = &shares[1..];
    let share = match aim {
        Aim::Test => later[counted - 1],
        Aim::OneKind | Aim::Months => mean(later),
    };
    Held {
        world: World::Spaced(again).name(),
        aim,
        seed,
        planner: planner.name.clone(),
        share,
        minutes,
        stretches: later.chunks(STRETCH).map(mean).collect(),
        learned,
        repeats: repeats / answers.max(1.0),
        back: back
            .iter()
            .zip(&missed)
            .map(|(back, missed): (&f64, &f64)| back / missed.max(1.0))
            .collect(),
    }
}
