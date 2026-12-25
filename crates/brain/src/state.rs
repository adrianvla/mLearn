//! Everything worked out from the evidence so far, and the chances that follow from it.
use crate::curve::{Curve, Grade};
use crate::evidence::{Evidence, Slip, Trial};
use crate::habits::{Habits, Number, Pull};
use crate::index::{Index, LinkId, Tree};
use crate::math::{chance, days, ln, logit, sane};
use crate::pause::{Elapsed, Pauses, Shares};
use crate::trouble::weight;
use mlearn_core::history::{Judge, Share, Way};
use std::collections::{BTreeMap, BTreeSet};

/// Three ways to forecast. Each counts by how well it has forecast this learner so far.
pub(crate) const PLAIN: usize = 0;
pub(crate) const PERSONAL: usize = 1;
pub(crate) const LINKED: usize = 2;
const START: [f64; 3] = [0.2, 0.6, 0.2];
/// How much of an older forecast's success still counts after one more.
const MEMORY: f64 = 0.998;

/// What the learner's own answers say about one link.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Own {
    /// The default curve, moved by every answer as it stands.
    plain: Curve,
    plain_last: i64,
    /// The same curve, moved by what each answer proves.
    curve: Curve,
    last: i64,
    /// How many whole answers the evidence adds up to.
    pub weight: f64,
    pub misses: f64,
    pub recent: Tally,
    /// How much of the newest evidence is the learner's own rating, and how hasty it was.
    said: f64,
    haste: f64,
}

/// The chances for one link, before any help.
pub(crate) struct View {
    pub plain: f64,
    pub remembers: f64,
    pub works_out: f64,
    /// How unsure the personal numbers leave the logit of `remembers`.
    pub doubt: f64,
    pull: Pull,
    route_pull: Pull,
    paced: Option<(Elapsed, Shares)>,
}

impl View {
    /// How far the unknown pause spreads the logit.
    pub fn pause_doubt(&self) -> f64 {
        let Some((elapsed, each)) = &self.paced else {
            return 0.0;
        };
        let logits = each.map(logit);
        let mean = |of: &dyn Fn(f64) -> f64| -> f64 {
            let shares = elapsed.shares.iter().zip(logits);
            shares.map(|(share, logit)| share * of(logit)).sum()
        };
        let middle = mean(&|logit| logit);
        mean(&|logit| (logit - middle) * (logit - middle))
    }

    pub fn manages(&self, model: usize) -> f64 {
        match model {
            PLAIN => self.plain,
            PERSONAL => self.remembers,
            _ => self.remembers + (1.0 - self.remembers) * self.works_out,
        }
    }
}

/// Misses against how many were to be expected. Older ones count less.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tally {
    pub misses: f64,
    pub expected: f64,
}

impl Tally {
    const FADE: f64 = 0.95;

    fn add(&mut self, miss: f64, expected: f64) {
        self.misses = self.misses * Self::FADE + miss;
        self.expected = self.expected * Self::FADE + expected;
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TaskTally {
    pub misses: f64,
    pub expected: f64,
    pub links: BTreeSet<LinkId>,
}

/// What one answer would do to one link.
pub(crate) struct Outlook {
    pub link: LinkId,
    /// The chance of a right answer to the whole question.
    pub right: f64,
    /// How likely the link holds as its curve says, rather than being unknown.
    pub known: f64,
    pub before: Option<Curve>,
    pub if_right: Option<Curve>,
    pub share_right: f64,
    pub if_wrong: Option<Curve>,
    pub share_wrong: f64,
}

/// How long the numbers are kept apart to show how they changed, in milliseconds.
const CHAPTER: i64 = 28 * 86_400_000;

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub own: Vec<Option<Own>>,
    pub habits: Habits,
    pub pauses: Pauses,
    fit: [f64; 3],
    /// Right and all first answers.
    firsts: (f64, f64),
    /// The usual logarithm of the answer time, and how many it rests on.
    pace: (f64, f64),
    /// How much speaks for taking one thing for another.
    pub swaps: BTreeMap<(LinkId, Slip), f64>,
    pub tasks: BTreeMap<String, TaskTally>,
    pub bad_tasks: BTreeSet<String>,
    pub last_task: BTreeMap<LinkId, String>,
    /// The personal numbers as they were at the end of each chapter.
    pub earlier: Vec<(i64, Vec<(f64, f64)>)>,
    /// Pairs the learner says they mix up.
    pub told_mixed: BTreeSet<(LinkId, LinkId)>,
}

impl State {
    pub fn new(index: &Index) -> Self {
        Self {
            own: Vec::new(),
            habits: Habits::new(index),
            pauses: Pauses::default(),
            fit: START.map(ln),
            firsts: (1.0, 2.0),
            pace: (0.0, 0.0),
            swaps: BTreeMap::new(),
            told_mixed: BTreeSet::new(),
            tasks: BTreeMap::new(),
            bad_tasks: BTreeSet::new(),
            last_task: BTreeMap::new(),
            earlier: Vec::new(),
        }
    }

    pub fn trust(&self) -> [f64; 3] {
        let best = self.fit.iter().copied().fold(f64::MIN, f64::max);
        let raw = self.fit.map(|fit| crate::math::exp(fit - best));
        let total: f64 = raw.iter().sum();
        raw.map(|raw| raw / total)
    }

    pub fn record(&self, link: LinkId) -> Option<&Own> {
        self.own.get(link).and_then(Option::as_ref)
    }

    /// Every link of a need that still has something to prove.
    pub fn views(&self, index: &Index, tree: &Tree, now: i64) -> Vec<(LinkId, View)> {
        let open = tree.open().into_iter();
        open.map(|link| (link, self.view(index, link, now)))
            .collect()
    }

    pub fn view(&self, index: &Index, link: LinkId, now: i64) -> View {
        let own = self.record(link);
        let plain = own.map_or(self.firsts.0 / self.firsts.1, |own| {
            own.plain.after(days(own.plain_last, now))
        });
        let (remembers, pull, paced, doubt) = self.remembered(index, link, now);
        let (works_out, route_pull) = self.worked_out(index, link, now);
        View {
            plain: sane(plain),
            remembers,
            works_out,
            doubt,
            pull,
            route_pull,
            paced,
        }
    }

    fn remembered(
        &self,
        index: &Index,
        link: LinkId,
        now: i64,
    ) -> (f64, Pull, Option<(Elapsed, Shares)>, f64) {
        let info = index.links.get(link);
        let kind = info.map_or(0, |info| info.kind);
        let at = |number| self.habits.at(number);
        let own = self.record(link);
        let known = own.map_or(0.0, |own| own.weight.min(1.0));
        let mut pull = Vec::with_capacity(6);
        if known < 1.0 {
            pull.push((at(Number::Level(kind)), 1.0 - known));
            if let Some(rank) = info.and_then(|info| info.rank) {
                pull.push((at(Number::Order(kind)), (1.0 - known) * (0.5 - rank)));
            }
        }
        let Some(own) = own else {
            let (chance, doubt) = self.settle(&pull);
            let pull = scaled(&pull, chance * (1.0 - chance));
            return (chance, pull, None, doubt);
        };
        let elapsed = self.pauses.between(own.last, now);
        let left = elapsed.days.map(|days| own.curve.after(days));
        let average: f64 = elapsed.shares.iter().zip(left).map(|(s, l)| s * l).sum();
        let slope = at(Number::Slope(kind));
        pull.extend([
            (at(Number::Memory(kind)), known),
            (at(Number::OwnWord), -known * own.said),
            (at(Number::Haste), -known * own.haste),
            (slope, known * logit(average)),
        ]);
        let (result, doubt) = self.settle(&pull);
        let steep = self.habits.get(Number::Slope(kind)) * known;
        let base = self.habits.sum(&pull) - steep * logit(average);
        let each = left.map(|left| chance(base + steep * logit(left)));
        let pull = scaled(&pull, result * (1.0 - result));
        (result, pull, Some((elapsed, each)), doubt)
    }

    /// The less the numbers are known, the closer to the middle.
    fn settle(&self, pull: &Pull) -> (f64, f64) {
        let doubt = self.habits.doubt(pull);
        let soften = libm::sqrt(1.0 + std::f64::consts::PI * doubt / 8.0);
        (sane(chance(self.habits.sum(pull) / soften)), doubt)
    }

    /// Only links the learner really answered count, and only one step away.
    fn worked_out(&self, index: &Index, link: LinkId, now: i64) -> (f64, Pull) {
        let Some(info) = index.links.get(link) else {
            return (0.0, Vec::new());
        };
        let mut ways = Vec::new();
        for route in info.routes.iter().map(|&at| &index.routes[at]) {
            let answered = route.from.iter().map(|&from| {
                let weight = self.record(from).map_or(0.0, |own| own.weight.min(1.0));
                weight * self.remembered(index, from, now).0
            });
            let ready: f64 = answered.product();
            if ready > 0.0 {
                let number = Number::Route(route.kind);
                let works = chance(self.habits.get(number));
                ways.push((self.habits.at(number), ready, works));
            }
        }
        let fails = |ways: &[(usize, f64, f64)]| -> f64 {
            let each = ways.iter();
            each.map(|(_, ready, works)| 1.0 - ready * works).product()
        };
        let none = fails(&ways);
        let pull = ways
            .iter()
            .map(|(at, ready, works)| {
                let others = none / (1.0 - ready * works).max(1e-9);
                (*at, others * ready * works * (1.0 - works))
            })
            .collect();
        (1.0 - none, pull)
    }

    pub fn helped(&self, manages: f64, help: Option<Share>) -> f64 {
        match help {
            None => manages,
            Some(Share::Part) => {
                manages + (1.0 - manages) * chance(self.habits.get(Number::PartHelp))
            }
            Some(Share::All) => 1.0,
        }
    }

    /// The chance of a right answer under one of the three models.
    pub fn right(&self, tree: &Tree, options: u32, view: &impl Fn(LinkId) -> f64) -> f64 {
        let met = tree.met(&|link, help| self.helped(view(link), help));
        guessed(met, options)
    }

    pub fn take(&mut self, index: &Index, evidence: &Evidence) {
        if self.own.len() < index.links.len() {
            self.own.resize(index.links.len(), None);
        }
        for &link in &evidence.reset {
            self.own[link] = None;
        }
        if !evidence.trials.is_empty() {
            let chapter = |at: i64| at.div_euclid(CHAPTER);
            let last = self.pauses.last().unwrap_or(evidence.at);
            if chapter(last) < chapter(evidence.at) {
                self.earlier.push((last, self.habits.saved()));
            }
            self.pauses.answered(evidence.at);
        }
        for trial in &evidence.trials {
            self.learn(index, trial, evidence.at, evidence.task.as_ref());
        }
        for asked in &evidence.made {
            for ((of, slip), speaks) in &mut self.swaps {
                if of == asked && matches!(slip, Slip::Made(..)) {
                    *speaks += weight(false, 0.0);
                }
            }
        }
        for (asked, slip, speaks) in &evidence.slips {
            *self.swaps.entry((*asked, slip.clone())).or_default() += speaks;
        }
        self.told_mixed.extend(&evidence.told_mixed);
        self.bad_tasks.extend(evidence.bad.clone());
    }

    fn learn(&mut self, index: &Index, trial: &Trial, at: i64, task: Option<&String>) {
        let views = self.views(index, &trial.tree, at);
        let chances = [PLAIN, PERSONAL, LINKED]
            .map(|model| self.trial_chance(trial, &|link| known(&views, link, model)));
        if trial.judge != Judge::Learner && trial.right.fract() == 0.0 {
            for (fit, chance) in self.fit.iter_mut().zip(chances) {
                let hit = if trial.right > 0.0 {
                    chance
                } else {
                    1.0 - chance
                };
                *fit = *fit * MEMORY + ln(sane(hit));
            }
        }
        let proofs: Vec<(LinkId, Proof)> = views
            .iter()
            .map(|(link, view)| (*link, self.proof(trial, &views, *link, view)))
            .collect();
        self.learn_pause(trial, &views);
        self.learn_habits(trial, &views, chances[LINKED]);
        let haste = self.haste(trial);
        for (link, proof) in proofs {
            self.move_own(link, trial, &proof, haste, at);
            if let Some(task) = task {
                self.last_task.insert(link, task.clone());
                let tally = self.tasks.entry(task.clone()).or_default();
                tally.misses += proof.miss;
                tally.expected += proof.expected;
                tally.links.insert(link);
            }
        }
    }

    fn trial_chance(&self, trial: &Trial, manages: &impl Fn(LinkId) -> f64) -> f64 {
        sane(self.right(&trial.tree, trial.options, manages))
    }

    /// The chance of a right answer if one link were certainly managed, or certainly not.
    fn with(&self, trial: &Trial, views: &[(LinkId, View)], link: LinkId, is: f64) -> f64 {
        self.right(&trial.tree, trial.options, &|other| {
            if other == link {
                is
            } else {
                known(views, other, LINKED)
            }
        })
    }

    /// What the answer says about one of its links. A miss falls mostly on the shakiest one.
    fn proof(&self, trial: &Trial, views: &[(LinkId, View)], link: LinkId, view: &View) -> Proof {
        let manages = view.manages(LINKED);
        let total = sane(self.with(trial, views, link, manages));
        let sure = self.with(trial, views, link, 1.0);
        let expected = ((1.0 - total) - manages * (1.0 - sure)).max(0.0);
        let when_right = (manages * sure / total).min(1.0);
        let when_wrong = (manages * (1.0 - sure) / (1.0 - total)).min(1.0);
        let remembered = view.remembers / manages;
        let recalled = match trial.way {
            Some(Way::Worked | Way::Lucky) => 0.0,
            Some(Way::Recalled) | None => when_right * remembered,
        };
        if trial.right >= 1.0 {
            Proof {
                share: recalled,
                miss: 0.0,
                expected,
            }
        } else {
            let blame = (1.0 - when_wrong) * (1.0 - trial.right);
            Proof {
                share: blame,
                miss: blame,
                expected,
            }
        }
    }

    /// What asking this now would probably change.
    pub fn outlook(&self, index: &Index, tree: &Tree, options: u32, now: i64) -> Vec<Outlook> {
        let views = self.views(index, tree, now);
        let asked = |grade, right| Trial {
            tree: tree.clone(),
            grade,
            right,
            judge: Judge::Check,
            way: None,
            options,
            took: None,
        };
        let (good, miss) = (asked(Grade::Good, 1.0), asked(Grade::Miss, 0.0));
        let right = self.trial_chance(&good, &|link| known(&views, link, LINKED));
        let each = views.iter().map(|(link, view)| {
            let own = self.record(*link);
            let next = |grade| match own.filter(|own| own.weight > 0.0) {
                Some(own) => {
                    let elapsed = self.pauses.between(own.last, now).average();
                    own.curve.answered(grade, elapsed)
                }
                None => Curve::first(grade),
            };
            Outlook {
                link: *link,
                right,
                known: own.map_or(0.0, |own| own.weight.min(1.0)),
                before: own.map(|own| own.curve),
                if_right: Some(next(Grade::Good)),
                share_right: self.proof(&good, &views, *link, view).share.min(1.0),
                if_wrong: Some(next(Grade::Miss)),
                share_wrong: self.proof(&miss, &views, *link, view).share.min(1.0),
            }
        });
        each.collect()
    }

    fn learn_pause(&mut self, trial: &Trial, views: &[(LinkId, View)]) {
        for (link, view) in views {
            let Some((elapsed, each)) = &view.paced else {
                continue;
            };
            let likely = each.map(|remembers| {
                let manages = remembers + (1.0 - remembers) * view.works_out;
                let right = sane(self.with(trial, views, *link, manages));
                trial.right * right + (1.0 - trial.right) * (1.0 - right)
            });
            self.pauses.learn(elapsed, likely);
        }
    }

    fn learn_habits(&mut self, trial: &Trial, views: &[(LinkId, View)], right: f64) {
        let mut total: BTreeMap<usize, f64> = BTreeMap::new();
        for (link, view) in views {
            let swing = self.with(trial, views, *link, 1.0) - self.with(trial, views, *link, 0.0);
            for (at, x) in &view.pull {
                *total.entry(*at).or_default() += swing * (1.0 - view.works_out) * x;
            }
            for (at, x) in &view.route_pull {
                *total.entry(*at).or_default() += swing * (1.0 - view.remembers) * x;
            }
        }
        if trial.tree.open().len() == 1 && is_part_helped(&trial.tree) {
            let help = chance(self.habits.get(Number::PartHelp));
            let manages: f64 = views
                .iter()
                .map(|(_, view)| view)
                .map(|view| view.manages(LINKED))
                .sum();
            let at = self.habits.at(Number::PartHelp);
            *total.entry(at).or_default() += (1.0 - manages) * help * (1.0 - help);
        }
        let mut expected = right;
        if trial.judge == Judge::Learner {
            let rated = chance(logit(right) + self.habits.get(Number::Generous));
            let steep = rated * (1.0 - rated) / (right * (1.0 - right));
            total.values_mut().for_each(|x| *x *= steep);
            let at = self.habits.at(Number::Generous);
            total.insert(at, rated * (1.0 - rated));
            expected = sane(rated);
        }
        let pull: Pull = total.into_iter().filter(|(_, x)| *x != 0.0).collect();
        self.habits.learn(&pull, expected, trial.right);
    }

    /// How much faster than usual for this learner, in steps of e. Never a reproach.
    fn haste(&mut self, trial: &Trial) -> f64 {
        let Some(took) = trial.took else {
            return 0.0;
        };
        let took = ln(took.max(1.0));
        let (usual, count) = self.pace;
        let count = (count + 1.0).min(500.0);
        self.pace = (usual + (took - usual) / count, count);
        if count < 2.0 {
            0.0
        } else {
            (usual - took).clamp(0.0, 3.0)
        }
    }

    fn move_own(&mut self, link: LinkId, trial: &Trial, proof: &Proof, haste: f64, at: i64) {
        let said = f64::from(u8::from(trial.judge == Judge::Learner));
        let mut own = self.own[link].unwrap_or_else(|| {
            self.firsts.0 += trial.right;
            self.firsts.1 += 1.0;
            Own {
                plain: Curve::first(trial.grade),
                plain_last: at,
                curve: Curve::first(Grade::Hard),
                last: at,
                weight: 0.0,
                misses: 0.0,
                recent: Tally::default(),
                said,
                haste,
            }
        });
        if self.own[link].is_some() {
            own.plain = own.plain.answered(trial.grade, days(own.plain_last, at));
        }
        own.plain_last = own.plain_last.max(at);
        let share = proof.share;
        let elapsed = self.pauses.between(own.last, at).average();
        let next = if own.weight > 0.0 {
            own.curve.answered(trial.grade, elapsed)
        } else {
            Curve::first(trial.grade)
        };
        own.curve = own.curve.towards(next, share);
        own.last = own.last.max(own.last + part_of(at - own.last, share));
        own.said += share * (said - own.said);
        own.haste += share * (haste - own.haste);
        own.weight += share;
        own.misses += proof.miss;
        own.recent.add(proof.miss, proof.expected);
        self.own[link] = Some(own);
    }
}

struct Proof {
    /// How much of a whole answer about this link it amounts to.
    share: f64,
    miss: f64,
    /// How much of a miss was to be expected here.
    expected: f64,
}

pub(crate) fn known(views: &[(LinkId, View)], link: LinkId, model: usize) -> f64 {
    let found = views.iter().find(|(of, _)| *of == link);
    found.map_or(1.0, |(_, view)| view.manages(model))
}

pub(crate) fn guessed(met: f64, options: u32) -> f64 {
    if options == 0 {
        met
    } else {
        met + (1.0 - met) / f64::from(options)
    }
}

fn is_part_helped(tree: &Tree) -> bool {
    match tree {
        Tree::Leaf { help, .. } => *help == Some(Share::Part),
        Tree::All(inner) | Tree::Any(inner) => inner.iter().any(is_part_helped),
    }
}

fn scaled(pull: &Pull, by: f64) -> Pull {
    pull.iter().map(|(at, x)| (*at, x * by)).collect()
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a part of a span of milliseconds, far below 2^53"
)]
fn part_of(span: i64, share: f64) -> i64 {
    (span as f64 * share) as i64
}
