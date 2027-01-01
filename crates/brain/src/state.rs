//! Everything worked out from the evidence so far, and the chances that follow from it.
use crate::curve::{Curve, Grade};
use crate::evidence::{Evidence, Slip, Trial};
use crate::habits::{Habits, Number, Pull};
use crate::index::{Index, LinkId, Tree};
use crate::math::{chance, days, ln, logit, sane};
use crate::mix_up::weight;
use crate::pause::Pauses;
use crate::proof::Proof;
use crate::sitting::Sitting;
use crate::view::{View, known};
use mlearn_core::history::{Judge, Share, Way};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Three ways to forecast. The chance comes from the first two, each counting by how well it
/// has forecast this learner so far, and what feeds it is learned as if there were no links
/// between items. The third adds those: from it the learner's inferences are learned, and the
/// chooser looks at it.
pub(crate) const PLAIN: usize = 0;
pub(crate) const PERSONAL: usize = 1;
pub(crate) const LINKED: usize = 2;
const START: [f64; 2] = [0.25, 0.75];
/// How much of an older forecast's success still counts after one more.
const MEMORY: f64 = 0.998;

/// What the learner's own answers say about one link.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Own {
    /// The default curve, moved by every answer as it stands.
    pub plain: Curve,
    pub plain_last: i64,
    /// The same curve, moved by what each answer proves.
    pub curve: Curve,
    pub last: i64,
    /// How many whole answers the evidence adds up to.
    pub weight: f64,
    pub misses: f64,
    pub recent: Tally,
    /// How much of the newest evidence is the learner's own rating, and how hasty it was.
    pub said: f64,
    pub haste: f64,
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

/// How often an answer says nothing about what the learner knows, so that one does not
/// decide what a whole pause did.
const SLIP: f64 = 0.1;

/// How long the numbers are kept apart to show how they changed, in milliseconds.
const CHAPTER: i64 = 28 * 86_400_000;

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub own: Vec<Option<Own>>,
    pub habits: Habits,
    pub pauses: Pauses,
    fit: [f64; 2],
    /// Right and all first answers.
    pub firsts: (f64, f64),
    /// The usual logarithm of the answer time, and how many it rests on.
    pace: (f64, f64),
    /// How much speaks for taking one thing for another.
    pub swaps: BTreeMap<(LinkId, Slip), f64>,
    pub tasks: BTreeMap<String, TaskTally>,
    pub bad_tasks: BTreeSet<String>,
    pub last_task: BTreeMap<LinkId, String>,
    /// The personal numbers as they were at the end of each chapter.
    pub earlier: Vec<(i64, Arc<Habits>)>,
    /// Pairs the learner says they mix up.
    pub told_mixed: BTreeSet<(LinkId, LinkId)>,
    pub sitting: Sitting,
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
            sitting: Sitting::default(),
            tasks: BTreeMap::new(),
            bad_tasks: BTreeSet::new(),
            last_task: BTreeMap::new(),
            earlier: Vec::new(),
        }
    }

    /// How much the plain curve and the personal numbers count.
    pub fn trust(&self) -> [f64; 2] {
        let best = self.fit.iter().copied().fold(f64::MIN, f64::max);
        let raw = self.fit.map(|fit| crate::math::exp(fit - best));
        let total: f64 = raw.iter().sum();
        raw.map(|raw| raw / total)
    }

    pub fn record(&self, link: LinkId) -> Option<&Own> {
        self.own.get(link).and_then(Option::as_ref)
    }

    pub fn take(&mut self, index: &Index, evidence: &Evidence) {
        if self.own.len() < index.links.len() {
            self.own.resize(index.links.len(), None);
        }
        if evidence.is_void {
            return;
        }
        for &link in &evidence.reset {
            self.own[link] = None;
        }
        if !evidence.trials.iter().all(Trial::is_not_remembered) {
            let chapter = |at: i64| at.div_euclid(CHAPTER);
            let last = self.pauses.last().unwrap_or(evidence.at);
            if chapter(last) < chapter(evidence.at) {
                self.earlier.push((last, Arc::new(self.habits.clone())));
            }
            self.pauses.answered(evidence.at);
        }
        for trial in &evidence.trials {
            self.learn(index, trial, evidence);
        }
        self.sitting.answered(&evidence.tried, evidence.at);
        for asked in &evidence.made {
            for ((of, slip), speaks) in &mut self.swaps {
                if of == asked && matches!(slip, Slip::Made(..)) {
                    *speaks += weight(false, index.luck(*asked));
                }
            }
        }
        for (asked, slip, speaks) in &evidence.slips {
            *self.swaps.entry((*asked, slip.clone())).or_default() += speaks;
        }
        self.told_mixed.extend(&evidence.told_mixed);
        self.bad_tasks.extend(evidence.bad.clone());
    }

    fn learn(&mut self, index: &Index, trial: &Trial, evidence: &Evidence) {
        let at = evidence.at;
        let views = self.views(index, &trial.tree, at);
        // Not remembered, so nothing about memory may move.
        if trial.is_not_remembered() {
            if trial.way == Some(Way::WorkedOut) {
                self.learn_inferences(&views);
            }
            return;
        }
        let proofs: Vec<(LinkId, Proof)> = views
            .iter()
            .map(|(link, view)| (*link, self.proof(trial, &views, *link, view)))
            .collect();
        // Minutes after the solution nearly every answer should be right. One that is not says that
        // this word did not stick, and nothing about how this learner forgets.
        if views.iter().any(|(link, _)| evidence.shown.contains(link)) {
            let haste = self.haste(trial);
            for (link, proof) in proofs {
                self.move_own(link, trial, &proof, haste, at);
            }
            return;
        }
        let chances = [PLAIN, PERSONAL]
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
        self.learn_pause(trial, &views);
        self.learn_habits(trial, &views);
        let haste = self.haste(trial);
        for (link, proof) in proofs {
            self.move_own(link, trial, &proof, haste, at);
            if let Some(own) = &mut self.own[link] {
                own.recent.add(proof.miss, proof.expected);
            }
            if let Some(task) = &evidence.task {
                self.last_task.insert(link, task.clone());
                let tally = self.tasks.entry(task.clone()).or_default();
                tally.misses += proof.miss;
                tally.expected += proof.expected;
                tally.links.insert(link);
            }
        }
    }

    fn learn_pause(&mut self, trial: &Trial, views: &[(LinkId, View)]) {
        for (link, view) in views {
            let Some((elapsed, each)) = &view.paced else {
                continue;
            };
            let likely = each.map(|remembers| {
                let right = self.with(trial, views, *link, remembers, PERSONAL);
                let right = sane((1.0 - SLIP) * right + SLIP * 0.5);
                trial.right * right + (1.0 - trial.right) * (1.0 - right)
            });
            self.pauses.learn(elapsed, likely);
        }
    }

    /// It was worked out: only the way there is proven.
    fn learn_inferences(&mut self, views: &[(LinkId, View)]) {
        for (_, view) in views {
            if view.works_out > 0.0 {
                let expected = sane(view.works_out);
                self.habits
                    .learn_inferences(&view.inference_pull, expected, 1.0, 0.0);
            }
        }
    }

    fn learn_habits(&mut self, trial: &Trial, views: &[(LinkId, View)]) {
        let own = self.lesson(trial, views, PERSONAL);
        let has_inferences = views
            .iter()
            .any(|(_, view)| !view.inference_pull.is_empty());
        let linked = has_inferences.then(|| {
            let linked = self.lesson(trial, views, LINKED);
            // What the memory may explain as well says less about the inferences.
            let unclear = linked.unclear + self.habits.doubt(&linked.memory);
            (linked, unclear)
        });
        self.habits
            .learn(&own.memory, own.expected, trial.right, own.unclear);
        if let Some((linked, unclear)) = linked {
            self.habits
                .learn_inferences(&linked.inferences, linked.expected, trial.right, unclear);
        }
    }

    /// How one of the forecasts for this answer changes with each personal number.
    fn lesson(&self, trial: &Trial, views: &[(LinkId, View)], model: usize) -> Lesson {
        let right = self.trial_chance(trial, &|link| known(views, link, model));
        let swing = |link: LinkId| {
            self.with(trial, views, link, 1.0, model) - self.with(trial, views, link, 0.0, model)
        };
        let mut memory: BTreeMap<usize, f64> = BTreeMap::new();
        let mut inferences: BTreeMap<usize, f64> = BTreeMap::new();
        let mut unclear = 0.0;
        for (link, view) in views {
            let swing = swing(*link);
            let works_out = if model == LINKED { view.works_out } else { 0.0 };
            for (at, x) in &view.pull {
                *memory.entry(*at).or_default() += swing * (1.0 - works_out) * x;
            }
            for (at, x) in &view.inference_pull {
                *inferences.entry(*at).or_default() += swing * (1.0 - view.remembers) * x;
            }
            let steep = swing * view.remembers * (1.0 - view.remembers);
            unclear += steep * steep * view.pause_doubt();
        }
        if trial.tree.open().len() == 1 && is_part_helped(&trial.tree) {
            let help = chance(self.habits.get(Number::PartHelp));
            let manages: f64 = views.iter().map(|(_, view)| view.manages(model)).sum();
            let at = self.habits.at(Number::PartHelp);
            *memory.entry(at).or_default() += (1.0 - manages) * help * (1.0 - help);
        }
        let mut expected = right;
        if trial.judge == Judge::Learner {
            let rated = chance(logit(right) + self.habits.get(Number::Generous));
            let steep = rated * (1.0 - rated) / (right * (1.0 - right));
            let each = memory.values_mut().chain(inferences.values_mut());
            each.for_each(|x| *x *= steep);
            let at = self.habits.at(Number::Generous);
            memory.insert(at, rated * (1.0 - rated));
            expected = sane(rated);
        }
        let pull = |total: BTreeMap<usize, f64>| -> Pull {
            total.into_iter().filter(|(_, x)| *x != 0.0).collect()
        };
        Lesson {
            memory: pull(memory),
            inferences: pull(inferences),
            expected,
            unclear,
        }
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
        self.own[link] = Some(own);
    }
}

/// What an answer can say about the personal numbers.
struct Lesson {
    memory: Pull,
    inferences: Pull,
    expected: f64,
    /// What an unknown pause may explain instead, a variance.
    unclear: f64,
}

fn is_part_helped(tree: &Tree) -> bool {
    match tree {
        Tree::Leaf { help, .. } => *help == Some(Share::Part),
        Tree::All(inner) | Tree::Any(inner) => inner.iter().any(is_part_helped),
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a part of a span of milliseconds, far below 2^53"
)]
fn part_of(span: i64, share: f64) -> i64 {
    (span as f64 * share) as i64
}
