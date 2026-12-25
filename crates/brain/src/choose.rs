//! What to ask next, if anything. Everything is measured in study minutes: how many this
//! encounter saves until the goal is reached, against how many it takes now.
use crate::brain::Brain;
use crate::effort::Effort;
use crate::given::{Goal, Probe, Setting};
use crate::index::LinkId;
use crate::math::days;
use mlearn_core::history::{LinkEnd, Need, PickOption};
use std::collections::{BTreeMap, HashMap};

/// The version of the chooser, saved with every pick.
pub const RULE: &str = "study-minutes/1";
/// Without a day to be ready by, a link should last this long.
const LASTING: f64 = 365.0;
/// Values this close are the same for all that can be known, so chance may decide.
const SAME: f64 = 0.01;

/// Which probes to ask together. Empty: ask nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// Positions in the list that was given.
    pub ask: Vec<usize>,
    /// The fields of a `Pick`: what was possible, what was taken and whether chance decided.
    pub options: Vec<PickOption>,
    pub took: String,
    pub draw: bool,
    pub goals: Vec<String>,
    /// The forecast chance of a right answer for every link that is asked.
    pub guess: BTreeMap<LinkEnd, f64>,
}

pub const NOTHING: &str = "nothing";

/// Probes asked together, with the minutes they save and take.
#[derive(Clone, Debug)]
struct Encounter {
    ask: Vec<usize>,
    saves: f64,
    takes: f64,
}

impl Encounter {
    fn gain(&self) -> f64 {
        self.saves - self.takes
    }

    fn rate(&self) -> f64 {
        self.gain() / self.takes.max(1e-9)
    }
}

impl Brain {
    /// `seed` decides between equally good choices. The same seed gives the same choice.
    #[must_use]
    pub fn next(
        &self,
        probes: &[Probe],
        goals: &[Goal],
        setting: &Setting,
        now: i64,
        seed: u64,
    ) -> Choice {
        let wanted = Wanted::new(self, goals, now);
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, probe) in probes.iter().enumerate() {
            groups.entry(probe.about.as_str()).or_default().push(at);
        }
        let mut found: Vec<Encounter> = groups
            .into_values()
            .filter_map(|group| self.together(probes, &group, &wanted, setting, now))
            .filter(|encounter| encounter.gain() > 0.0)
            .collect();
        found.sort_by(|a, b| {
            b.rate()
                .total_cmp(&a.rate())
                .then_with(|| a.ask.cmp(&b.ask))
        });
        let best = found.first().map_or(0.0, Encounter::rate);
        let even = found
            .iter()
            .take_while(|one| one.rate() >= best - SAME)
            .count();
        let turn = usize::try_from(mixed(seed) % (even.max(1) as u64)).unwrap_or(0);
        let taken = found.get(turn);
        self.choice(probes, goals, &found, taken, even, now)
    }

    fn choice(
        &self,
        probes: &[Probe],
        goals: &[Goal],
        found: &[Encounter],
        taken: Option<&Encounter>,
        even: usize,
        now: i64,
    ) -> Choice {
        let name = |encounter: &Encounter| {
            let first = encounter.ask.first().map(|&at| &probes[at]);
            let tasks: Vec<&str> = encounter
                .ask
                .iter()
                .map(|&at| probes[at].task.as_str())
                .collect();
            let about = first.map_or("", |probe| probe.about.as_str());
            format!("{about}: {}", tasks.join(" + "))
        };
        let share = 1.0 / f64::from(u32::try_from(even.max(1)).unwrap_or(1));
        let mut options: Vec<PickOption> = found
            .iter()
            .take(even.max(5))
            .enumerate()
            .map(|(at, encounter)| PickOption {
                name: name(encounter),
                chance: if at < even { share } else { 0.0 },
                value: encounter.gain(),
            })
            .collect();
        options.push(PickOption {
            name: NOTHING.to_owned(),
            chance: if taken.is_none() { 1.0 } else { 0.0 },
            value: 0.0,
        });
        let ask = taken.map(|taken| taken.ask.clone()).unwrap_or_default();
        let links = ask.iter().flat_map(|&at| probes[at].ask.need.uses());
        Choice {
            guess: links
                .map(|link| (link.of.clone(), self.chance(&link.of, now).manages))
                .collect(),
            took: taken.map_or_else(|| NOTHING.to_owned(), name),
            draw: even > 1,
            goals: goals.iter().map(|goal| goal.name.clone()).collect(),
            ask,
            options,
        }
    }

    /// The best encounter about one thing: everything that is worth its time and gives
    /// nothing else away.
    fn together(
        &self,
        probes: &[Probe],
        group: &[usize],
        wanted: &Wanted,
        setting: &Setting,
        now: i64,
    ) -> Option<Encounter> {
        let mut each: Vec<(usize, BTreeMap<LinkId, f64>)> = group
            .iter()
            .map(|&at| (at, self.saved(&probes[at], wanted, now)))
            .collect();
        let total = |saved: &BTreeMap<LinkId, f64>| saved.values().sum::<f64>();
        let gain =
            |(at, saved): &(usize, BTreeMap<LinkId, f64>)| total(saved) - probes[*at].minutes;
        each.sort_by(|a, b| gain(b).total_cmp(&gain(a)).then(a.0.cmp(&b.0)));
        let mut ask: Vec<usize> = Vec::new();
        let mut saved: BTreeMap<LinkId, f64> = BTreeMap::new();
        let mut takes = setting.interruption;
        for (at, more) in each {
            if ask.iter().any(|&other| spoils(&probes[at], &probes[other])) {
                continue;
            }
            let adds: f64 = more
                .iter()
                .map(|(link, minutes)| (minutes - saved.get(link).unwrap_or(&0.0)).max(0.0))
                .sum();
            if ask.is_empty() || adds > probes[at].minutes {
                ask.push(at);
                takes += probes[at].minutes;
                for (link, minutes) in more {
                    let entry = saved.entry(link).or_default();
                    *entry = entry.max(minutes);
                }
            }
        }
        ask.sort_unstable();
        (!ask.is_empty()).then(|| Encounter {
            ask,
            saves: total(&saved),
            takes,
        })
    }

    /// The study minutes one probe saves for each of its links.
    fn saved(&self, probe: &Probe, wanted: &Wanted, now: i64) -> BTreeMap<LinkId, f64> {
        let tree = self.index.tree(&probe.ask);
        let forecasts = self
            .state
            .outlook(&self.index, &tree, probe.ask.options, now);
        let mut saved = BTreeMap::new();
        for outlook in forecasts {
            let Some(effort) = wanted.effort(outlook.link) else {
                continue;
            };
            let unknown = effort.unknown();
            let left = |curve: Option<_>| curve.map_or(unknown, |curve| effort.left(curve));
            let before = outlook.known * left(outlook.before) + (1.0 - outlook.known) * unknown;
            let after = |curve: Option<_>, share: f64| share * left(curve) + (1.0 - share) * before;
            let expected = outlook.right * after(outlook.if_right, outlook.share_right)
                + (1.0 - outlook.right) * after(outlook.if_wrong, outlook.share_wrong);
            saved.insert(outlook.link, (before - expected) * probe.minutes);
        }
        saved
    }
}

/// Whether one probe gives away something the other one asks.
fn spoils(one: &Probe, other: &Probe) -> bool {
    let gives = |from: &Probe, to: &Probe| {
        let asked: Vec<&LinkEnd> = uses(&to.ask.need);
        let mut given = from.ask.gives.iter();
        given.any(|(link, _)| asked.contains(&link) && !to.ask.gives.contains_key(link))
    };
    gives(one, other) || gives(other, one)
}

fn uses(need: &Need) -> Vec<&LinkEnd> {
    need.uses().into_iter().map(|link| &link.of).collect()
}

/// What the goals need, and for how long. Without a goal, everything should last.
struct Wanted {
    lasting: Effort,
    dated: Vec<Effort>,
    links: Option<HashMap<LinkId, usize>>,
}

impl Wanted {
    fn new(brain: &Brain, goals: &[Goal], now: i64) -> Self {
        let mut wanted = Self {
            lasting: Effort::until(LASTING),
            dated: Vec::new(),
            links: (!goals.is_empty()).then(HashMap::new),
        };
        let open = goals
            .iter()
            .filter(|goal| goal.by.is_none_or(|by| by > now));
        let mut open: Vec<&Goal> = open.collect();
        open.sort_by_key(|goal| goal.by.unwrap_or(i64::MAX));
        for goal in open {
            let effort = Effort::until(goal.by.map_or(LASTING, |by| days(now, by)));
            wanted.dated.push(effort);
            let at = wanted.dated.len() - 1;
            let links = goal.links.iter().filter_map(|link| brain.index.find(link));
            if let Some(map) = &mut wanted.links {
                map.extend(links.map(|link| (link, at)));
            }
        }
        wanted
    }

    fn effort(&self, link: LinkId) -> Option<&Effort> {
        match &self.links {
            Some(links) => links.get(&link).map(|&at| &self.dated[at]),
            None => Some(&self.lasting),
        }
    }
}

/// `SplitMix64`, so that neighbouring seeds do not make neighbouring choices.
fn mixed(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
