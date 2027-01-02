//! What to ask next, if anything. Everything is measured in study minutes: how many this
//! encounter saves until the goal, minus the minutes it takes and those the interruption
//! costs. Interrupting pays only if waiting a day would cost more. Without an interruption the
//! learner has given the time already: the best use of a minute comes first, and it goes on
//! while anything still helps.
use crate::brain::Brain;
use crate::given::{Goal, Moment, Probe};
use crate::index::{Tree, UNHEARD, usual};
use crate::math::days;
use crate::worth::{Want, Worth};
use mlearn_core::history::{Dot, LinkEnd, Need, PickOption, ScaffoldKind};
use std::collections::{BTreeMap, HashMap};

/// The version of the chooser, saved with every pick.
pub const RULE: &str = "study-minutes/4";
/// Values this close are the same for all that can be known, so chance may decide.
const SAME: f64 = 0.01;

/// Which probes to ask together. Empty: ask nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// Positions in the list that was given.
    pub ask: Vec<usize>,
    /// The fields of a `Pick`: what was possible, what was taken and whether chance decided.
    /// A value is the minutes saved minus those it costs. Where the learner has given the time
    /// already, it may be below 0 and still be taken.
    pub options: Vec<PickOption>,
    pub took: String,
    pub draw: bool,
    pub goals: Vec<String>,
    /// The forecast chance of a right answer for every link that is asked.
    pub guess: BTreeMap<LinkEnd, f64>,
}

pub const NOTHING: &str = "nothing";

/// When something that was just shown is asked: fewer tries first, and then longest ago.
type Turn = (u32, u64);

/// What having just been shown does to a question.
enum Standing {
    /// Nothing, or only a part was given away: the rest is a fair question.
    Open,
    /// It comes after everything that was not shown.
    Last(Turn),
    /// It had its tries, or its answer came with that of another question.
    Over,
}

/// Probes asked together, with the minutes they save and take.
#[derive(Clone, Debug)]
struct Encounter {
    ask: Vec<usize>,
    last: Option<Turn>,
    saves: f64,
    interruption: f64,
    minutes: f64,
}

impl Moment {
    /// Whether asking takes the learner away from something else.
    fn interrupts(&self) -> bool {
        self.interruption > 0.0
    }
}

impl Encounter {
    fn gain(&self) -> f64 {
        self.saves - self.minutes - self.interruption
    }

    fn rate(&self) -> f64 {
        self.gain() / (self.interruption + self.minutes).max(1e-9)
    }
}

impl Brain {
    /// `seed` decides between equally good choices. The same seed gives the same choice.
    #[must_use]
    pub fn next(
        &self,
        probes: &[Probe],
        goals: &[Goal],
        moment: &Moment,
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
            .filter_map(|group| self.together(probes, &group, &wanted, moment, now))
            .filter(|encounter| !moment.interrupts() || encounter.gain() > 0.0)
            .collect();
        // What was just shown comes last, when nothing else helps.
        if found.iter().any(|encounter| encounter.last.is_none()) {
            found.retain(|encounter| encounter.last.is_none());
        }
        found.sort_by(|a, b| {
            a.last
                .cmp(&b.last)
                .then_with(|| b.rate().total_cmp(&a.rate()))
                .then_with(|| a.ask.cmp(&b.ask))
        });
        let best = found.first().map_or(0.0, Encounter::rate);
        let turn = found.first().and_then(|first| first.last);
        let even = found
            .iter()
            .take_while(|one| one.rate() >= best - SAME && one.last == turn)
            .count();
        let drawn = usize::try_from(mixed(seed) % (even.max(1) as u64)).unwrap_or(0);
        let taken = found.get(drawn);
        self.choice(probes, goals, &found, taken, even, now)
    }

    fn standing(&self, probes: &[Probe], group: &[usize], now: i64) -> Standing {
        let each = group.iter().map(|&at| &probes[at]);
        let shown: Vec<_> = each
            .filter_map(|probe| Some((probe, shown_by(probe)?)))
            .collect();
        if shown.is_empty() {
            return Standing::Open;
        }
        let sitting = &self.state.sitting;
        let links = shown.iter().flat_map(|(probe, _)| uses(&probe.ask.need));
        let links = links.filter_map(|link| self.index.find(link));
        let tried: Vec<_> = links.filter(|link| sitting.is_tried(*link, now)).collect();
        if !tried.is_empty() {
            // A part that was answered well does not end the question for the others.
            let left = tried.iter().filter(|link| sitting.is_missed(**link, now));
            let turns = left.map(|link| sitting.next_try(*link, now));
            let turns: Option<Vec<Turn>> = turns.collect();
            let turn = turns.and_then(|turns| turns.into_iter().max());
            return turn.map_or(Standing::Over, Standing::Last);
        }
        if shown
            .iter()
            .any(|(_, by)| **by == ScaffoldKind::SolutionBefore)
        {
            return Standing::Over;
        }
        if shown.len() == group.len() {
            Standing::Last((0, 0))
        } else {
            Standing::Open
        }
    }

    /// Whether it was asked in this sitting, however that went.
    #[must_use]
    pub fn is_tried(&self, link: &LinkEnd, now: i64) -> bool {
        let link = self.index.find(link);
        link.is_some_and(|link| self.state.sitting.is_tried(link, now))
    }

    /// Whether something that was missed in this sitting has tries left. None: it was not missed,
    /// or answered well since.
    #[must_use]
    pub fn has_tries(&self, link: &LinkEnd, now: i64) -> Option<bool> {
        self.state.sitting.has_tries(self.index.find(link)?, now)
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

    /// The best encounter about one thing. What is worth its time is the reason to ask, and
    /// everything that fits comes along: a weak part does not shrink the question to itself.
    fn together(
        &self,
        probes: &[Probe],
        group: &[usize],
        wanted: &Wanted,
        moment: &Moment,
        now: i64,
    ) -> Option<Encounter> {
        let last = match self.standing(probes, group, now) {
            Standing::Open => None,
            // Only where the learner has given the time is it asked so soon.
            Standing::Last(turn) if !moment.interrupts() => Some(turn),
            Standing::Last(_) | Standing::Over => return None,
        };
        let mut each: Vec<(usize, Saved)> = group
            .iter()
            .map(|&at| (at, self.saved(&probes[at], wanted, last.is_some(), now)))
            .collect();
        let total = |saved: &Saved| saved.values().map(|worth| worth.saves).sum::<f64>();
        let rate = |(at, saved): &(usize, Saved)| total(saved) / probes[*at].minutes.max(1e-9);
        each.sort_by(|a, b| rate(b).total_cmp(&rate(a)).then(a.0.cmp(&b.0)));
        let mut ask: Vec<usize> = Vec::new();
        let mut saved = Saved::new();
        let mut minutes = 0.0;
        for (at, more) in each {
            if ask
                .iter()
                .any(|&other| self.spoils(&probes[at], &probes[other]))
            {
                continue;
            }
            // Asking the same link twice adds nothing.
            let new = more.iter().filter(|(link, _)| !saved.contains_key(*link));
            let adds: f64 = new.map(|(_, worth)| worth.saves).sum();
            let least = if moment.interrupts() {
                probes[at].minutes
            } else {
                0.0
            };
            // Once the learner has given the time, a missed word with tries left comes back before
            // Review ends. Seconds after the solution the curve may see nothing in it.
            let is_again = last.is_some_and(|(missed, _)| missed > 0) && ask.is_empty();
            if adds > least || is_again {
                ask.push(at);
                minutes += probes[at].minutes;
                for (link, worth) in more {
                    let best = saved.entry(link).or_insert(worth);
                    if worth.saves > best.saves {
                        *best = worth;
                    }
                }
            }
        }
        if !ask.is_empty() {
            let spare = total(&saved) - moment.interruption;
            for &at in group {
                let fits = |&other: &usize| self.fits(&probes[at], &probes[other]);
                let with = minutes + probes[at].minutes;
                // It costs its time as well, but never so much that interrupting does not pay.
                let is_affordable = !moment.interrupts() || with < spare;
                if !ask.contains(&at) && ask.iter().all(fits) && is_affordable {
                    ask.push(at);
                    minutes = with;
                }
            }
        }
        ask.sort_unstable();
        let waiting: f64 = saved.values().map(|worth| worth.waiting).sum();
        let is_urgent = !moment.interrupts() || waiting > moment.interruption;
        (is_urgent && !ask.is_empty()).then(|| Encounter {
            ask,
            last,
            saves: total(&saved),
            interruption: moment.interruption,
            minutes,
        })
    }

    /// The minutes one probe saves for each of its links. What comes last is judged as if it had
    /// not been shown: that says whether it is to be learned at all.
    fn saved(&self, probe: &Probe, wanted: &Wanted, is_last: bool, now: i64) -> Saved {
        let mut ask = probe.ask.clone();
        ask.scaffolds
            .retain(|one| !is_last || !is_before(&one.kind));
        let tree = self.index.tree(&ask);
        let unheard = self.index.unheard(&ask);
        let name = |link| self.index.name(link, &unheard);
        let want = |link| {
            let days = wanted.days(name(link)?)?;
            let info = self.index.links.get(link);
            let about = info.and_then(|info| info.about.as_ref());
            let frequency = info.and_then(|info| info.frequency);
            let expected = self.meetings.expected(about, frequency, self.index.usual);
            let needed = wanted.needed(days, expected);
            Some(Want { days, needed })
        };
        let worth = self.state.worth(&self.index, &tree, now, is_last, &want);
        let minutes = |worth: Worth| Worth {
            saves: worth.saves * probe.minutes,
            waiting: worth.waiting * probe.minutes,
        };
        worth
            .into_iter()
            .filter_map(|(link, worth)| Some((name(link)?.clone(), minutes(worth))))
            .collect()
    }

    /// Whether two probes can be asked together: neither gives the other away or repeats it.
    fn fits(&self, one: &Probe, other: &Probe) -> bool {
        let same = |link: &LinkEnd| self.index.names.same(link).clone();
        let asked: Vec<LinkEnd> = uses(&one.ask.need).into_iter().map(same).collect();
        let mut repeats = uses(&other.ask.need).into_iter().map(same);
        !repeats.any(|link| asked.contains(&link)) && !self.spoils(one, other)
    }

    /// Whether one probe gives away more of something than the other one shows when it asks it.
    fn spoils(&self, one: &Probe, other: &Probe) -> bool {
        let names = &self.index.names;
        let shown = |probe: &Probe, link: &LinkEnd| {
            let given = probe.ask.scaffolds.iter().flat_map(|shown| &shown.gives);
            let mine = given.filter(|(of, _)| names.is_same(of, link));
            mine.map(|(_, share)| *share).max()
        };
        let gives = |from: &Probe, to: &Probe| {
            let mut asked = uses(&to.ask.need).into_iter();
            asked.any(|link| shown(from, link) > shown(to, link))
        };
        gives(one, other) || gives(other, one)
    }
}

/// The minutes saved for each link.
type Saved = BTreeMap<LinkEnd, Worth>;

/// Shown before the question and not with it.
fn is_before(kind: &ScaffoldKind) -> bool {
    matches!(kind, ScaffoldKind::SolutionBefore | ScaffoldKind::Inspector)
}

/// What gave this probe away a moment before it.
fn shown_by(probe: &Probe) -> Option<&ScaffoldKind> {
    let links = uses(&probe.ask.need);
    let mut before = probe
        .ask
        .scaffolds
        .iter()
        .filter(|one| is_before(&one.kind));
    let found = before.find(|one| links.iter().any(|link| one.gives.contains_key(*link)));
    found.map(|one| &one.kind)
}

fn uses(need: &Need) -> Vec<&LinkEnd> {
    need.uses().into_iter().map(|link| &link.of).collect()
}

/// An item nobody was asked about, with how often its package says it comes up.
#[derive(Clone, Debug)]
pub struct Unasked {
    pub link: LinkEnd,
    pub about: Dot,
    /// The share of all that is met. Missing: unknown.
    pub frequency: Option<f64>,
}

impl Brain {
    /// What one answer about each of these is worth, by the same measure as everything Review asks.
    /// What was met often or comes up often is needed more, and what follows from something known
    /// needs asking less. The answers stand in the order of `unasked`.
    #[must_use]
    pub fn worth_asking(&self, unasked: &[Unasked], now: i64) -> Vec<f64> {
        let wanted = Wanted::new(self, &[], now);
        let usual = usual(unasked.iter().filter_map(|one| one.frequency));
        let each = unasked.iter().map(|one| {
            let link = self.index.find(&one.link).unwrap_or(UNHEARD);
            let tree = Tree::Leaf { link, help: None };
            let expected = self
                .meetings
                .expected(Some(&one.about), one.frequency, usual);
            let want = |_| {
                let days = wanted.days(&one.link)?;
                let needed = wanted.needed(days, expected);
                Some(Want { days, needed })
            };
            let worth = self.state.worth(&self.index, &tree, now, false, &want);
            worth.iter().map(|(_, worth)| worth.saves).sum::<f64>()
        });
        each.collect()
    }
}

/// Which links the goals want, and for how many days.
struct Wanted {
    /// Without a goal, everything is wanted.
    goals: Option<HashMap<LinkEnd, f64>>,
    /// Without a day to be ready by, a link is wanted for as long as the learner has been
    /// learning so far: nothing else says how long they will go on.
    lasting: f64,
}

impl Wanted {
    fn new(brain: &Brain, goals: &[Goal], now: i64) -> Self {
        let lasting = brain.learning_for(now).max(1.0);
        if goals.is_empty() {
            return Self {
                goals: None,
                lasting,
            };
        }
        let mut spans: HashMap<LinkEnd, f64> = HashMap::new();
        let open = goals
            .iter()
            .filter(|goal| goal.by.is_none_or(|by| by > now));
        for goal in open {
            let span = goal.by.map_or(lasting, |by| days(now, by).max(1.0));
            for link in &goal.links {
                let link = brain.index.names.same(link);
                let soonest = spans.entry(link.clone()).or_insert(span);
                *soonest = soonest.min(span);
            }
        }
        Self {
            goals: Some(spans),
            lasting,
        }
    }

    /// How often a link is needed within so many days, if it is `expected` to come up so often
    /// in as long as the learner has been learning. A goal says that each of its links must
    /// work on its day, however rarely it comes up: that is once more.
    fn needed(&self, days: f64, expected: f64) -> f64 {
        let on_the_day = f64::from(u8::from(self.goals.is_some()));
        on_the_day + expected * days / self.lasting
    }

    fn days(&self, link: &LinkEnd) -> Option<f64> {
        match &self.goals {
            Some(spans) => spans.get(link).copied(),
            None => Some(self.lasting),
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
