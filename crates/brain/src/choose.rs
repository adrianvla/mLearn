//! What to ask next, if anything. Everything is measured in study minutes: how many this
//! encounter saves on the days that count, minus the minutes it takes and those the interruption
//! costs. That a missed word comes back in two minutes, tomorrow or next week follows from this. Interrupting pays only if waiting a day would cost more. Without an interruption the
//! learner has given the time already: the best use of a minute comes first, and it goes on
//! while anything still helps.
use crate::brain::Brain;
use crate::given::{Counts, Goal, Moment, Probe};
use crate::index::{LinkId, Tree, UNHEARD, usual};
use crate::math::{DAY, days};
use crate::state::Given;
use crate::worth::{Needed, Span, Want, Worth};
use mlearn_core::history::{Dot, LinkEnd, Need, PickOption, ScaffoldKind};
use std::collections::{BTreeMap, HashMap};

/// The version of the chooser, saved with every pick.
pub const RULE: &str = "study-minutes/4";
/// Values this close are the same for all that can be known, so chance may decide.
const SAME: f64 = 0.01;
/// What a try shows is seen days later, and has to pay after that. Closer to its end than this, a goal
/// gets what is believed to be best, and nothing is tried out.
const NEAR: f64 = 14.0;
/// What another try in the same sitting has to bring. It takes the time of a question that could bring much
/// more on another day: with a lower bar the goals of the nine made-up worlds took up to twice the minutes.
const LEAST: f64 = 0.06;
/// Close to a test there is no other day for it, so less counts as well.
const LEAST_NEAR: f64 = 0.002;
/// The shortest time, in minutes, after which an answer is no longer before the learner, where nothing else
/// was asked. The clock of Review only knows whole seconds, and some questions take no longer than one.
const BREATH: f64 = 10.0 / 60.0;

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

/// Probes asked together, with the minutes they save and take.
#[derive(Clone, Debug)]
struct Encounter {
    ask: Vec<usize>,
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
        let mut wanted = Wanted::new(self, goals, now);
        wanted.ordinary = self.ordinary(probes, &wanted);
        wanted.question = {
            let all = probes.iter().filter(|probe| {
                let mut links = uses(&probe.ask.need).into_iter();
                links.any(|link| wanted.is_wanted(self.index.names.same(link)))
            });
            middle(all.map(|probe| probe.minutes)).unwrap_or(1.0)
        };
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, probe) in probes.iter().enumerate() {
            groups.entry(probe.about.as_str()).or_default().push(at);
        }
        let mut found: Vec<Encounter> = groups
            .into_values()
            .filter_map(|group| self.together(probes, &group, &wanted, moment, now))
            .filter(|encounter| !self.is_echo(probes, encounter, now))
            // Nobody is interrupted for something they have just seen.
            .filter(|encounter| {
                let mut asked = encounter
                    .ask
                    .iter()
                    .flat_map(|&at| &probes[at].ask.scaffolds);
                !moment.interrupts() || !asked.any(|shown| is_before(&shown.kind))
            })
            .filter(|encounter| !moment.interrupts() || encounter.gain() > 0.0)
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
        // Of questions that bring the same, what was not just seen says more.
        let is_seen = |one: &Encounter| one.ask.iter().any(|&at| was_seen(&probes[at]));
        found[..even].sort_by_key(is_seen);
        let unseen = found[..even].iter().filter(|one| !is_seen(one)).count();
        let even = if unseen > 0 { unseen } else { even };
        let turn = usize::try_from(mixed(seed) % (even.max(1) as u64)).unwrap_or(0);
        let taken = found.get(turn);
        self.choice(probes, goals, &found, taken, even, now)
    }

    /// Whether nothing came between this and its own answer, which the learner still has before them.
    /// Another question does, however quickly it was answered, and so does the time that one takes.
    fn is_echo(&self, probes: &[Probe], encounter: &Encounter, now: i64) -> bool {
        let minutes = |from: i64, to: i64| days(from, to) * 24.0 * 60.0;
        let between = |mine: Given| {
            let mut given = self.state.given.iter().flatten();
            given.any(|other| {
                (mine.until, mine.turn) < (other.until, other.turn) && other.until <= now
            })
        };
        encounter.ask.iter().map(|&at| &probes[at]).any(|probe| {
            let links = uses(&probe.ask.need).into_iter();
            let mut given = links.filter_map(|link| self.state.given(self.index.find(link)?));
            given.any(|given| {
                let is_recent = minutes(given.until, now) < probe.minutes.max(BREATH);
                is_recent && !between(given)
            })
        })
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
        let mut each: Vec<(usize, Saved)> = group
            .iter()
            .map(|&at| (at, self.saved(&probes[at], wanted, now)))
            .collect();
        let total = |saved: &Saved| saved.values().map(|worth| worth.saves).sum::<f64>();
        let rate = |(at, saved): &(usize, Saved)| total(saved) / probes[*at].minutes.max(1e-9);
        each.sort_by(|a, b| {
            rate(b)
                .total_cmp(&rate(a))
                .then_with(|| was_seen(&probes[a.0]).cmp(&was_seen(&probes[b.0])))
                .then(a.0.cmp(&b.0))
        });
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
            if adds > least {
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
            saves: total(&saved),
            interruption: moment.interruption,
            minutes,
        })
    }

    /// How often a link comes up that is in the middle of all that can be asked now and is wanted.
    fn ordinary(&self, probes: &[Probe], wanted: &Wanted) -> f64 {
        let links = probes.iter().flat_map(|probe| uses(&probe.ask.need));
        let links = links.filter(|link| wanted.is_wanted(self.index.names.same(link)));
        middle(links.filter_map(|link| Some(self.expected(self.index.find(link)?)))).unwrap_or(1.0)
    }

    /// How often a link will come up in as long as the learner has been learning.
    fn expected(&self, link: LinkId) -> f64 {
        let info = self.index.links.get(link);
        let about = info.and_then(|info| info.about.as_ref());
        let frequency = info.and_then(|info| info.frequency);
        self.meetings.expected(about, frequency, self.index.usual)
    }

    /// What one probe brings for each of its links, in minutes of an ordinary question: what is held does not
    /// become more by taking longer to ask.
    fn saved(&self, probe: &Probe, wanted: &Wanted, now: i64) -> Saved {
        // That it was just shown is no help on the screen. What it means is weighed with the rest.
        let mut ask = probe.ask.clone();
        ask.scaffolds.retain(|one| !is_before(&one.kind));
        let tree = self.index.tree(&ask);
        let unheard = self.index.unheard(&probe.ask);
        let name = |link: LinkId| self.index.name(link, &unheard);
        let want = |link: LinkId| {
            let name = name(link)?;
            let mut seen = probe.seen.iter();
            let seen = seen.find(|(of, _)| self.index.names.same(of) == name);
            Some(Want {
                seen: seen.map(|(_, at)| days(*at, now)),
                ..wanted.want(name, self.expected(link))?
            })
        };
        let worth = self.state.worth(&self.index, &tree, now, &want);
        let minutes = |worth: Worth| Worth {
            saves: worth.saves * wanted.question,
            waiting: worth.waiting * wanted.question,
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

/// Whether something that is asked here was in front of the learner a moment ago.
fn was_seen(probe: &Probe) -> bool {
    let links = uses(&probe.ask.need);
    let mut before = probe
        .ask
        .scaffolds
        .iter()
        .filter(|one| is_before(&one.kind));
    before.any(|one| links.iter().any(|link| one.gives.contains_key(*link)))
}

/// The lower one where there are two.
fn middle(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<f64> = values.collect();
    values.sort_by(f64::total_cmp);
    values.get(values.len().saturating_sub(1) / 2).copied()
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
            let want = |_| wanted.want(&one.link, expected);
            let worth = self.state.worth(&self.index, &tree, now, &want);
            worth.iter().map(|(_, worth)| worth.saves).sum::<f64>()
        });
        each.collect()
    }
}

/// Which links the goals want, and on which days.
struct Wanted<'a> {
    /// Without a goal, everything is wanted.
    goals: Option<HashMap<LinkEnd, Vec<&'a Goal>>>,
    now: i64,
    /// For how many days the learner has been learning. What they met in that time says how often
    /// it will come up. And a goal without an end is wanted for as long again: nothing else says how long
    /// they will go on.
    learning: f64,
    /// How often an ordinary link comes up in that time.
    ordinary: f64,
    /// How many minutes an ordinary question takes.
    question: f64,
}

impl<'a> Wanted<'a> {
    fn new(brain: &Brain, goals: &'a [Goal], now: i64) -> Self {
        let mut wanted: HashMap<LinkEnd, Vec<&Goal>> = HashMap::new();
        for goal in goals.iter().filter(|goal| goal.counts.is_open(now)) {
            for link in &goal.links {
                let link = brain.index.names.same(link);
                wanted.entry(link.clone()).or_default().push(goal);
            }
        }
        Self {
            goals: (!goals.is_empty()).then_some(wanted),
            now,
            learning: brain.learning_for(now).max(1.0),
            ordinary: 1.0,
            question: 1.0,
        }
    }

    fn is_wanted(&self, link: &LinkEnd) -> bool {
        self.goals
            .as_ref()
            .is_none_or(|goals| goals.contains_key(link))
    }

    /// `expected` is how often the link will come up in as long as the learner has been learning. A
    /// goal says that each of its links must work, however rarely it comes up: that is once more.
    fn want(&self, link: &LinkEnd, expected: f64) -> Option<Want> {
        let lasting = |needed: f64, end: f64, is_over: bool| {
            let span = Span {
                days: end.max(1.0),
                is_one_day: false,
                is_over,
            };
            let often = span.days / self.learning;
            let needed = Needed {
                this: needed + expected * often,
                usual: needed + self.ordinary * often,
            };
            (span, needed)
        };
        let Some(goals) = &self.goals else {
            return Some(Want {
                spans: vec![lasting(0.0, self.learning, false)],
                draw: self.draw(link),
                least: LEAST,
                seen: None,
            });
        };
        let mut is_near = false;
        let spans = goals.get(link)?.iter().map(|goal| {
            let (span, needed) = match goal.counts {
                Counts::At(end) => {
                    let days = days(self.now, end);
                    is_near |= days < NEAR;
                    let span = Span {
                        days,
                        is_one_day: true,
                        is_over: true,
                    };
                    (
                        span,
                        Needed {
                            this: 1.0,
                            usual: 1.0,
                        },
                    )
                }
                Counts::Until(end) => {
                    let end = days(self.now, end);
                    is_near |= end < NEAR;
                    lasting(1.0, end, true)
                }
                Counts::Lasting => lasting(1.0, self.learning, false),
            };
            let of = |needed: f64| goal.weight * needed;
            (
                span,
                Needed {
                    this: of(needed.this),
                    usual: of(needed.usual),
                },
            )
        });
        let spans = spans.collect();
        Some(Want {
            spans,
            draw: if is_near { 1.0 } else { self.draw(link) },
            least: if is_near { LEAST_NEAR } else { LEAST },
            seen: None,
        })
    }

    /// Chance alone decides which words are tried again only to find out what that brings, so that what comes of
    /// them later can be compared with the others. From 0 to 1, the same all day and on every device.
    fn draw(&self, link: &LinkEnd) -> f64 {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number of days")]
        let day = self.now.div_euclid(DAY as i64).unsigned_abs();
        let mut seed = day;
        for byte in link.to_string().bytes() {
            seed = mixed(seed ^ u64::from(byte));
        }
        #[expect(clippy::cast_precision_loss, reason = "53 bits fit")]
        let part = (mixed(seed) >> 11) as f64;
        part / (1_u64 << 53) as f64
    }
}

/// `SplitMix64`, so that neighbouring seeds do not make neighbouring choices.
fn mixed(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a try shows is seen days later, so close to a test it would cost and bring nothing.
    #[test]
    fn nothing_is_tried_out_close_to_the_end_of_a_goal() {
        let brain = Brain::new(&crate::Map::default());
        let link = LinkEnd::parse("w1/read>m").expect("a link");
        let day = |days: i64| days * DAY as i64;
        let draw = |counts: Counts| {
            let goals = [Goal {
                name: "class".to_owned(),
                links: vec![link.clone()],
                weight: 1.0,
                counts,
            }];
            let wanted = Wanted::new(&brain, &goals, 0);
            wanted.want(&link, 1.0).expect("it is wanted").draw
        };
        for near in [1, 2, 13] {
            assert!(draw(Counts::At(day(near))) >= 1.0);
            assert!(draw(Counts::Until(day(near))) >= 1.0);
        }
        assert!(draw(Counts::At(day(15))) < 1.0);
        assert!(draw(Counts::Lasting) < 1.0);
    }
}
