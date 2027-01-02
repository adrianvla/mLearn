//! What one saved event says, read by the rules of the core and never by rules of its own.
use crate::curve::Grade;
use crate::index::{Index, LinkId, Tree};
use crate::mix_up::weight;
use mlearn_core::history::{
    All, Answer, Any, Change, Event, EventId, Finding, Got, Judge, LinkEnd, Need, Outcome, Place,
    Record, Response, Said, ScaffoldKind, Share, ShownScaffold, Statement, Way, statements,
};
use std::collections::{BTreeMap, BTreeSet};

/// Nobody mixes up more things than this at once. It bounds what one statement can cost.
const MIXED: usize = 32;

/// An answer about more links than this proves next to nothing about any of them.
const MOST: usize = 256;

/// One judged question about one need.
#[derive(Clone, Debug)]
pub(crate) struct Trial {
    pub tree: Tree,
    pub grade: Grade,
    /// 1 right, 0 wrong, in between for a near miss.
    pub right: f64,
    pub judge: Judge,
    /// "Worked out" or "lucky", where that is known.
    pub way: Option<Way>,
    pub options: u32,
    /// How long the answer took, in milliseconds.
    pub took: Option<f64>,
}

impl Trial {
    /// Right, but by working it out or by luck.
    pub fn is_not_remembered(&self) -> bool {
        self.right >= 1.0 && matches!(self.way, Some(Way::WorkedOut | Way::Lucky))
    }
}

/// What an event adds to what is known about the learner.
#[derive(Clone, Debug, Default)]
pub(crate) struct Evidence {
    /// When it began: an answer begins when its question appears.
    pub at: i64,
    /// When it was over.
    pub until: i64,
    pub trials: Vec<Trial>,
    /// Their solution was shown a moment before.
    pub shown: BTreeSet<LinkId>,
    /// Of those, what was right. It proves nothing, and it was one more try.
    pub tried: BTreeSet<LinkId>,
    /// Everything that was asked, and whether the learner passed it over.
    pub asked: Vec<(LinkId, bool)>,
    /// The learner took this back later, so it counts no more.
    pub is_void: bool,
    /// Takes back what the learner said about the link before.
    pub withdraws: bool,
    /// "That is wrong": the link starts again.
    pub reset: Vec<LinkId>,
    /// What each miss says for or against taking one thing for another.
    pub slips: Vec<(LinkId, Slip, f64)>,
    /// A made answer that was wrong: it speaks against every other one made before.
    pub made: Vec<LinkId>,
    /// The learner says they mix these up.
    pub told_mixed: Vec<(LinkId, LinkId)>,
    /// The package's name for the question.
    pub task: Option<String>,
    /// The learner called this question bad.
    pub bad: Option<String>,
}

/// Something else that was given or chosen.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Slip {
    Link(LinkId),
    /// Typed, spoken or signed: the channel and what it was. Which link it belongs to is
    /// looked up when it is needed, because its definition may arrive later.
    Made(String, String),
}

pub(crate) fn read(record: &Record, edits: &[Record], index: &mut Index) -> Evidence {
    match &record.event {
        Event::Answer(answer) => answered(record, answer, edits, index),
        Event::Say(say) if !undone(&record.id, edits) => said(say.stamp.t, &say.said, index),
        _ => Evidence::default(),
    }
}

fn said(at: i64, said: &Said, index: &mut Index) -> Evidence {
    let mut evidence = Evidence {
        at,
        ..Evidence::default()
    };
    let told = |link: LinkId, grade: Grade| Trial {
        tree: Tree::Leaf { link, help: None },
        grade,
        right: f64::from(u8::from(grade != Grade::Miss)),
        judge: Judge::Learner,
        way: None,
        options: 0,
        took: None,
    };
    match said {
        Said::Known(link) => evidence.trials.push(told(index.id(link), Grade::Good)),
        Said::Unknown(link) => evidence.trials.push(told(index.id(link), Grade::Miss)),
        Said::Withdraw(_) => evidence.withdraws = true,
        Said::Wrong(link) => evidence.reset.push(index.id(link)),
        Said::Mixed { on, with, .. } => {
            let pairs = on
                .iter()
                .take(MIXED)
                .flat_map(|one| with.iter().take(MIXED).map(move |other| (one, other)));
            for (one, other) in pairs {
                evidence.told_mixed.push((index.id(one), index.id(other)));
            }
        }
        Said::Bad { task, .. } => evidence.bad = Some(task.clone()),
        Said::Hook { .. } => {}
    }
    evidence
}

/// The changes to one event, oldest first, in the order the core uses.
pub(crate) fn ordered<'a>(id: &EventId, edits: &'a [Record]) -> Vec<&'a Change> {
    let mut found: Vec<_> = edits
        .iter()
        .filter_map(|record| match &record.event {
            Event::Edit(edit) if edit.of == *id => {
                let at = record
                    .event
                    .moment(|place| matches!(place, Place::Event(of) if of == id));
                let key = (at, edit.stamp.by.as_str(), edit.stamp.c, &record.id);
                Some((key, &edit.change))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|one, other| one.0.cmp(&other.0));
    found.into_iter().map(|(_, change)| change).collect()
}

pub(crate) fn undone(id: &EventId, edits: &[Record]) -> bool {
    let changes = ordered(id, edits);
    let last = changes
        .iter()
        .rev()
        .find(|change| matches!(change, Change::Undo | Change::Replace { .. }));
    changes.iter().any(|change| matches!(change, Change::Erase))
        || matches!(last, Some(Change::Undo))
}

/// One part as it counts now: its need, result, judge, and where it was in the original.
struct Now<'a> {
    need: &'a Need,
    got: Got,
    judge: Judge,
    way: Option<Way>,
    was: Option<usize>,
    is_corrected: bool,
}

fn parts<'a>(answer: &'a Answer, changes: &[&'a Change]) -> Vec<Now<'a>> {
    let replaced = changes.iter().rev().find_map(|change| match change {
        Change::Replace { parts, .. } => Some(parts),
        Change::Undo | Change::Choose { .. } | Change::Erase => None,
    });
    match replaced {
        Some(parts) => parts
            .iter()
            .map(|part| Now {
                need: &part.need,
                got: part.got,
                judge: part.judge,
                way: part.how.as_ref().map(|how| how.way),
                was: part.was.checked_sub(1),
                is_corrected: true,
            })
            .collect(),
        None => answer
            .parts
            .iter()
            .enumerate()
            .map(|(at, part)| Now {
                need: &part.need,
                got: part.got,
                judge: part.judge,
                way: part.how.as_ref().map(|how| how.way),
                was: Some(at),
                is_corrected: false,
            })
            .collect(),
    }
}

fn graded(got: Got) -> Option<(Grade, f64)> {
    match got {
        Got::Wrong => Some((Grade::Miss, 0.0)),
        Got::Part => Some((Grade::Miss, 0.5)),
        Got::Shaky => Some((Grade::Hard, 1.0)),
        Got::Right => Some((Grade::Good, 1.0)),
        Got::Skip | Got::Unjudged => None,
    }
}

/// What was shown a moment ago takes the worth from a right answer. Whoever misses it all the same
/// does not know it, so a miss counts as if nothing had been shown.
fn answered(record: &Record, answer: &Answer, edits: &[Record], index: &mut Index) -> Evidence {
    let mut evidence = taken_as_it_is(record, answer, edits, index);
    let is_before = |shown: &ShownScaffold| shown.scaffold.kind == ScaffoldKind::SolutionBefore;
    let before = answer.scaffolds.iter().flatten();
    let before = before.filter(|shown| is_before(shown));
    let links = before.flat_map(|shown| shown.scaffold.gives.keys());
    let shown: BTreeSet<_> = links.map(|link| index.id(link)).collect();
    if shown.is_empty() {
        return evidence;
    }
    let mut cold = answer.clone();
    let scaffolds = cold.scaffolds.iter_mut();
    scaffolds.for_each(|all| all.retain(|shown| !is_before(shown)));
    let record = Record {
        id: record.id.clone(),
        event: Event::Answer(cold.clone()),
    };
    let missed = taken_as_it_is(&record, &cold, edits, index);
    evidence.trials.retain(|trial| trial.right >= 1.0);
    let right = missed.trials.iter().filter(|trial| trial.right >= 1.0);
    let tried = right.flat_map(|trial| trial.tree.open());
    evidence.tried = tried.filter(|link| shown.contains(link)).collect();
    let misses = missed.trials.into_iter().filter(|trial| trial.right < 1.0);
    evidence.trials.extend(misses);
    (evidence.made, evidence.slips) = (missed.made, missed.slips);
    evidence.shown = shown;
    evidence
}

fn taken_as_it_is(
    record: &Record,
    answer: &Answer,
    edits: &[Record],
    index: &mut Index,
) -> Evidence {
    let at = record
        .event
        .stamp()
        .map_or_else(|| record.event.moment(|_| false), |stamp| stamp.t);
    let took = answer.ms.as_ref();
    let took = took.map_or(0, |ms| ms.submitted.unwrap_or(ms.answered));
    let mut evidence = Evidence {
        at,
        until: at + i64::from(took),
        ..Evidence::default()
    };
    if undone(&record.id, edits) {
        return evidence;
    }
    evidence.task.clone_from(&answer.task);
    let mut about = vec![record.clone()];
    about.extend(edits.iter().cloned());
    let parts = parts(answer, &ordered(&record.id, edits));
    let uses = parts.iter().map(|part| part.need.uses().len());
    if uses.sum::<usize>() > MOST {
        return evidence;
    }
    let mut told: ToldOf = BTreeMap::new();
    for link in parts.iter().flat_map(|part| part.need.uses()) {
        let link = index.names.same(&link.of).clone();
        told.entry(link)
            .or_insert_with_key(|link| statements(link, &index.names, &about));
    }
    let mut single = BTreeSet::new();
    let is_mixed = parts.len() > 1 && answer.is_helped(None);
    for (number, part) in parts.iter().enumerate() {
        for link in part.need.uses() {
            let is_passed = part.got == Got::Skip;
            evidence.asked.push((index.id(&link.of), is_passed));
        }
        let Some((grade, right)) = graded(part.got) else {
            continue;
        };
        let alone = is_mixed.then(|| told_alone(record, edits, number, part, index));
        let tree = grow(part.need, alone.as_ref().unwrap_or(&told), index);
        let open = tree.open();
        let original = part.was.and_then(|was| answer.parts.get(was));
        let response = original
            .and_then(|part| part.resp.as_ref())
            .or(answer.resp.as_ref());
        // How fast a slip was made is not how fast the learner answers.
        let took = original
            .and_then(|part| part.ms)
            .or(answer.ms.as_ref().map(|ms| ms.answered))
            .filter(|_| !part.is_corrected);
        let mut trial = Trial {
            tree,
            grade,
            right,
            judge: part.judge,
            way: part.way.filter(|way| *way != Way::Remembered),
            options: options(response),
            took: took.map(f64::from),
        };
        let Some(first) = open.first().copied() else {
            continue;
        };
        if open.len() == 1 {
            let Some(outcome) = best(told.get(&index.links[first].name)) else {
                continue;
            };
            if !single.insert(first) {
                continue;
            }
            let Some((grade, right)) = graded(outcome.got) else {
                continue;
            };
            (trial.grade, trial.right, trial.judge) = (grade, right, outcome.judge);
            trial.way = outcome.way.filter(|way| *way != Way::Remembered);
            if right < 1.0 {
                if matches!(response, Some(Response::Made(_))) {
                    evidence.made.push(first);
                }
                evidence.slips.extend(slips(first, response, index));
            }
        }
        evidence.trials.push(trial);
    }
    evidence
}

/// What the core says about each link.
type ToldOf = BTreeMap<LinkEnd, Vec<Statement>>;

/// What the core says about one part as if it were the whole answer, because help that came
/// between two parts counts only for the later one.
fn told_alone(
    record: &Record,
    edits: &[Record],
    number: usize,
    part: &Now<'_>,
    index: &Index,
) -> ToldOf {
    let mut about = vec![record.clone()];
    if part.is_corrected {
        let changes = ordered(&record.id, edits);
        let last = changes
            .iter()
            .rev()
            .find(|c| matches!(c, Change::Replace { .. }));
        let used = edits.iter().find(|edit| {
            matches!(&edit.event, Event::Edit(edit) if last.is_some_and(|last| std::ptr::eq(*last, &raw const edit.change)))
        });
        let mut used = used.cloned();
        if let Some(Event::Edit(edit)) = used.as_mut().map(|used| &mut used.event)
            && let Change::Replace { parts, .. } = &mut edit.change
        {
            *parts = parts.get(number).cloned().into_iter().collect();
        }
        about.extend(used);
    } else if let Event::Answer(answer) = &mut about[0].event {
        let first = answer.parts.first().map(|part| part.need.clone());
        if answer
            .parts
            .iter()
            .any(|part| Some(&part.need) != first.as_ref())
        {
            // The time of the whole answer is not the time of this part.
            answer.ms = None;
        }
        answer.parts = answer.parts.get(number).cloned().into_iter().collect();
    }
    let links = part.need.uses().into_iter();
    links
        .map(|link| {
            let link = index.names.same(&link.of).clone();
            let found = statements(&link, &index.names, &about);
            (link, found)
        })
        .collect()
}

/// The result of the most reliable judge.
fn best(told: Option<&Vec<Statement>>) -> Option<&Outcome> {
    told?.iter().find_map(|statement| match &statement.finding {
        Finding::Result { outcomes, .. } => outcomes.first(),
        Finding::Joint(_) | Finding::Said(_) | Finding::Given => None,
    })
}

fn grow(need: &Need, told: &ToldOf, index: &mut Index) -> Tree {
    match need {
        Need::Link(link) => Tree::Leaf {
            help: help(told.get(index.names.same(&link.of))),
            link: index.id(&link.of),
        },
        Need::All(All { all }) => Tree::All(all.iter().map(|n| grow(n, told, index)).collect()),
        Need::Any(Any { any }) => Tree::Any(any.iter().map(|n| grow(n, told, index)).collect()),
    }
}

fn help(told: Option<&Vec<Statement>>) -> Option<Share> {
    let shares = told?
        .iter()
        .filter_map(|statement| match &statement.finding {
            Finding::Given => Some(Share::All),
            Finding::Joint(outcome) => outcome.help.flatten(),
            Finding::Result { outcomes, .. } => {
                outcomes.first().and_then(|outcome| outcome.help.flatten())
            }
            Finding::Said(_) => None,
        });
    shares.max()
}

fn options(response: Option<&Response>) -> u32 {
    match response {
        Some(Response::Chose { options, .. }) => u32::try_from(options.len()).unwrap_or(u32::MAX),
        Some(Response::Made(_)) | None => 0,
    }
}

/// What the learner gave instead, and what they could have given but did not.
fn slips(
    asked: LinkId,
    response: Option<&Response>,
    index: &mut Index,
) -> Vec<(LinkId, Slip, f64)> {
    match response {
        Some(Response::Chose { options, chosen }) => {
            let chosen = chosen.and_then(|at| usize::try_from(at.get() - 1).ok());
            let wrong = u32::try_from(options.len().saturating_sub(1).max(1)).unwrap_or(u32::MAX);
            let luck = 1.0 / f64::from(wrong);
            let each = options.iter().enumerate().filter_map(|(at, choice)| {
                let other = index.id(choice.link.as_ref()?);
                (other != asked)
                    .then(|| (asked, Slip::Link(other), weight(Some(at) == chosen, luck)))
            });
            each.collect()
        }
        Some(Response::Made(made)) => made
            .iter()
            .map(|shown| {
                let slip = Slip::Made(shown.ch.clone(), shown.v.clone());
                (asked, slip, weight(true, index.luck(asked)))
            })
            .collect(),
        None => Vec::new(),
    }
}
