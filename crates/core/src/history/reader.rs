//! What the events say about one link or one dot. These rules can improve later
//! without touching an event.
use super::{
    Act, Aid, Answer, Change, Dot, Event, EventId, Got, How, Judge, Lineage, LinkEnd, LinkUse, Met,
    Need, Occurrence, Place, Said, Share, Way, WaySource,
};
use std::collections::{BTreeMap, BTreeSet};

/// An event as it is stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: EventId,
    pub event: Event,
}

/// One result about one link.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub judge: Judge,
    pub got: Got,
    pub way: Option<Way>,
    pub free: bool,
    /// `None`: no help. `Some(None)`: not recorded whether there was any.
    pub help: Option<Option<Share>>,
}

/// What one answer or statement comes down to for one link.
#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    Said(Said),
    /// The weakest result of each judge, the most reliable judge first, and the unaided
    /// one that counts as evidence, if there is one.
    Result {
        outcomes: Vec<Outcome>,
        clear: Option<(Judge, Got)>,
    },
    /// Several links were needed together, so none of them alone has this result.
    Joint(Outcome),
    /// It was given away, so the answer proves nothing about it.
    Given,
}

/// What one event says about one link.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub id: EventId,
    /// The moment it counts. Only for the order; "how long ago" uses the event's own time.
    pub at: i64,
    pub finding: Finding,
}

/// How often a dot was in front of the learner. It never changes what they know.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Meetings {
    pub met: usize,
    pub opened: usize,
    pub replayed: usize,
}

/// One part of an answer as it counts now.
#[derive(Clone, Debug, PartialEq)]
pub struct PartNow {
    pub got: Got,
    pub judge: Judge,
    pub raw: Option<serde_json::Value>,
}

/// What an answer says about one link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkResult {
    /// The weakest result, with or without help.
    pub got: Got,
    /// Whether it was right without help. `None`: it proves neither.
    pub right: Option<bool>,
}

/// An answer after every change to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Settled {
    pub parts: Vec<PartNow>,
    /// Under the first name of each link.
    pub links: BTreeMap<LinkEnd, LinkResult>,
}

type Order<'a> = (i64, &'a str, u64, &'a EventId);

fn order<'a>(record: &'a Record, is: impl Fn(&Place) -> bool) -> Order<'a> {
    let (by, c) = record
        .event
        .stamp()
        .map_or(("", 0), |stamp| (stamp.by.as_str(), stamp.c));
    (record.event.moment(is), by, c, &record.id)
}

/// The changes to each event, oldest first. The later one wins, whoever made it.
fn changes(records: &[Record]) -> BTreeMap<&EventId, Vec<&Change>> {
    let mut found: BTreeMap<&EventId, Vec<(Order<'_>, &Change)>> = BTreeMap::new();
    for record in records {
        if let Event::Edit(edit) = &record.event {
            let at = order(
                record,
                |place| matches!(place, Place::Event(of) if *of == edit.of),
            );
            found.entry(&edit.of).or_default().push((at, &edit.change));
        }
    }
    found
        .into_iter()
        .map(|(of, mut list)| {
            list.sort_by(|one, other| one.0.cmp(&other.0));
            (of, list.into_iter().map(|(_, change)| change).collect())
        })
        .collect()
}

/// Everything the events say about one link, oldest first. `records` must hold every event
/// that names the link, every change to those, and what a change that names it refers to.
#[must_use]
pub fn statements(link: &LinkEnd, names: &Lineage<LinkEnd>, records: &[Record]) -> Vec<Statement> {
    let changes = changes(records);
    let mut found = Vec::new();
    for record in records {
        let edits = changes.get(&record.id).map_or(&[][..], Vec::as_slice);
        let findings = match &record.event {
            Event::Say(say) if !is_gone(edits) => {
                let about = say.said.on().iter().any(|on| names.is_same(on, link));
                if about {
                    vec![Finding::Said(say.said.clone())]
                } else {
                    Vec::new()
                }
            }
            Event::Answer(answer) if !is_gone(edits) => Reading {
                answer,
                parts: counted(answer, edits),
                link,
                names,
            }
            .findings(),
            _ => Vec::new(),
        };
        let at = order(
            record,
            |place| matches!(place, Place::Link(on) if names.is_same(on, link)),
        );
        found.extend(findings.into_iter().map(|finding| (at, finding)));
    }
    found.sort_by(|one, other| one.0.cmp(&other.0));
    let statement = |((at, _, _, id), finding): (Order<'_>, Finding)| Statement {
        id: id.clone(),
        at,
        finding,
    };
    found.into_iter().map(statement).collect()
}

/// The answer `id` as it counts now. `records` must hold it and every change to it.
/// `None`: it is not there, or it was taken back.
#[must_use]
pub fn settled(id: &EventId, names: &Lineage<LinkEnd>, records: &[Record]) -> Option<Settled> {
    let answer = records.iter().find_map(|record| match &record.event {
        Event::Answer(answer) if record.id == *id => Some(answer),
        _ => None,
    })?;
    let changes = changes(records);
    let edits = changes.get(id).map_or(&[][..], Vec::as_slice);
    if is_gone(edits) {
        return None;
    }
    let parts = counted(answer, edits);
    let mut links: BTreeMap<LinkEnd, LinkResult> = BTreeMap::new();
    for part in &parts {
        for link in part.need.uses() {
            let link = names.same(&link.of);
            let result = links.entry(link.clone()).or_insert_with(|| LinkResult {
                got: part.got,
                right: right(&statements(link, names, records)),
            });
            let known = |got| !matches!(got, Got::Skip | Got::Unjudged);
            if known(part.got) && (!known(result.got) || part.got < result.got) {
                result.got = part.got;
            }
        }
    }
    let part = |part: &Counted<'_>| PartNow {
        got: part.got,
        judge: part.judge,
        raw: part.raw.cloned(),
    };
    Some(Settled {
        parts: parts.iter().map(part).collect(),
        links,
    })
}

fn right(statements: &[Statement]) -> Option<bool> {
    statements
        .iter()
        .find_map(|statement| match &statement.finding {
            Finding::Result { clear, .. } => clear.map(|(_, got)| got == Got::Right),
            _ => None,
        })
}

fn is_gone(changes: &[&Change]) -> bool {
    changes.iter().any(|change| matches!(change, Change::Erase))
        || changes
            .iter()
            .rev()
            .find_map(|change| match change {
                Change::Undo => Some(true),
                Change::Replace { .. } => Some(false),
                Change::Choose { .. } | Change::Erase => None,
            })
            .unwrap_or(false)
}

/// One part as it counts now.
struct Counted<'a> {
    need: &'a Need,
    got: Got,
    judge: Judge,
    how: Option<&'a How>,
    free: bool,
    ms: Option<u32>,
    raw: Option<&'a serde_json::Value>,
    /// Set on a corrected part: what the original part needed, if there was one.
    corrected: Option<Option<&'a Need>>,
}

fn counted<'a>(answer: &'a Answer, changes: &[&'a Change]) -> Vec<Counted<'a>> {
    let first = answer.parts.first().map(|part| &part.need);
    let one_question = answer.parts.iter().all(|part| Some(&part.need) == first);
    let whole = answer
        .ms
        .as_ref()
        .filter(|_| one_question)
        .map(|ms| ms.answered);
    let last = changes.iter().rev().find_map(|change| match change {
        Change::Replace { parts, .. } => Some(parts),
        Change::Undo | Change::Choose { .. } | Change::Erase => None,
    });
    let Some(corrections) = last else {
        let part = |part: &'a super::Part| Counted {
            need: &part.need,
            got: part.got,
            judge: part.judge,
            how: part.how.as_ref(),
            free: part.free,
            ms: part.ms.or(whole),
            raw: part.raw.as_ref(),
            corrected: None,
        };
        return answer.parts.iter().map(part).collect();
    };
    corrections
        .iter()
        .map(|part| {
            let was = part.was.checked_sub(1).and_then(|at| answer.parts.get(at));
            Counted {
                need: &part.need,
                got: part.got,
                judge: part.judge,
                how: part.how.as_ref(),
                free: part.free,
                ms: was.and_then(|was| was.ms.or(whole)),
                raw: part.raw.as_ref(),
                corrected: Some(was.map(|was| &was.need)),
            }
        })
        .collect()
}

struct Reading<'a> {
    answer: &'a Answer,
    parts: Vec<Counted<'a>>,
    link: &'a LinkEnd,
    names: &'a Lineage<LinkEnd>,
}

impl Reading<'_> {
    fn findings(&self) -> Vec<Finding> {
        let luck = self.luck();
        let (mut results, mut findings, mut given) = (Vec::new(), Vec::new(), false);
        for part in &self.parts {
            let uses = part.need.uses();
            let mine = |link: &&&LinkUse| self.names.is_same(&link.of, self.link);
            let judged = !matches!(part.got, Got::Skip | Got::Unjudged);
            if !judged || !uses.iter().any(|link| mine(&link)) {
                continue;
            }
            let left = self.left(part);
            if !left.iter().any(|link| mine(&link)) {
                given |= uses
                    .iter()
                    .filter(mine)
                    .any(|link| self.share(part, link) == Some(Share::All));
                continue;
            }
            let outcome = |links: &[&LinkUse], way| Outcome {
                judge: part.judge,
                got: part.got,
                way,
                free: part.free,
                help: self.help(part, links),
            };
            let said = part.how.map(|how| how.way);
            let partly_given = part.got == Got::Part && left.len() < uses.len();
            if self.abilities(&left).len() > 1 || partly_given {
                findings.push(Finding::Joint(outcome(&left, said)));
            } else {
                let way = said.filter(|way| *way != Way::Remembered);
                let way = way
                    .or_else(|| luck.get(self.names.same(self.link)).copied())
                    .or(said);
                results.push(outcome(&left, way));
            }
        }
        if !results.is_empty() {
            findings.insert(0, result(&results));
        } else if given {
            findings.push(Finding::Given);
        }
        findings
    }

    /// "Worked out" and "lucky", said by the learner, hold for that link in the whole answer.
    fn luck(&self) -> BTreeMap<LinkEnd, Way> {
        let mut luck = BTreeMap::new();
        for part in &self.parts {
            let Some(How {
                way: way @ (Way::WorkedOut | Way::Lucky),
                by: WaySource::Learner,
            }) = part.how
            else {
                continue;
            };
            let mut abilities = self.abilities(&self.left(part));
            if let (Some(link), true) = (abilities.pop_first(), abilities.is_empty()) {
                luck.insert(link, *way);
            }
        }
        luck
    }

    fn left<'b>(&self, part: &Counted<'b>) -> Vec<&'b LinkUse> {
        part.need
            .left(&|link| self.share(part, link) == Some(Share::All))
    }

    fn abilities(&self, links: &[&LinkUse]) -> BTreeSet<LinkEnd> {
        links
            .iter()
            .map(|link| self.names.same(&link.of).clone())
            .collect()
    }

    /// Help that came before this part was answered, or whose order is not known.
    fn aids(&self, part: &Counted<'_>) -> impl Iterator<Item = &Aid> {
        let ms = part.ms.map(i64::from);
        let aids = self.answer.aid.as_deref().unwrap_or_default();
        aids.iter()
            .filter(move |aid| ms.is_none_or(|ms| aid.ms <= ms))
    }

    /// How much of a link was given away. A link that only a correction names counts as
    /// helped if there was any help, because nobody recorded what it gave for that link.
    fn share(&self, part: &Counted<'_>, link: &LinkUse) -> Option<Share> {
        let told = self
            .aids(part)
            .flat_map(|aid| &aid.gives)
            .filter(|(of, _)| self.names.is_same(of, &link.of))
            .map(|(_, share)| *share)
            .max();
        let is_new = part.corrected.is_some_and(|was| {
            !was.is_some_and(|was| {
                was.uses()
                    .iter()
                    .any(|old| self.names.is_same(&old.of, &link.of))
            })
        });
        told.or_else(|| (is_new && self.aids(part).next().is_some()).then_some(Share::Part))
    }

    fn help(&self, part: &Counted<'_>, links: &[&LinkUse]) -> Option<Option<Share>> {
        let share = links.iter().filter_map(|link| self.share(part, link)).max();
        share
            .map(Some)
            .or_else(|| self.answer.aid.is_none().then_some(None))
    }
}

/// The weakest result of each judge, and the weakest unaided one of the most reliable judge.
fn result(results: &[Outcome]) -> Finding {
    let judges = [Judge::Check, Judge::Learner, Judge::Outside];
    let weakest = |judge: Judge, only: &dyn Fn(&&Outcome) -> bool| {
        let mine = results.iter().filter(|result| result.judge == judge);
        mine.filter(only).min_by_key(|result| result.got)
    };
    // Where nobody recorded whether there was help, there may have been.
    let unaided = |result: &&Outcome| {
        let remembered = !matches!(result.way, Some(Way::WorkedOut | Way::Lucky));
        result.help.is_none() && (remembered || result.got == Got::Wrong)
    };
    Finding::Result {
        outcomes: judges
            .iter()
            .filter_map(|judge| weakest(*judge, &|_| true))
            .cloned()
            .collect(),
        clear: judges
            .iter()
            .find_map(|judge| weakest(*judge, &unaided))
            .map(|result| (result.judge, result.got)),
    }
}

/// How often a dot was met, opened and replayed, under all of its names.
#[must_use]
pub fn meetings(dot: &Dot, names: &Lineage<Dot>, records: &[Record]) -> Meetings {
    let changes = changes(records);
    let mut total = Meetings::default();
    for record in records {
        let Event::Met(met) = &record.event else {
            continue;
        };
        let edits = changes.get(&record.id).map_or(&[][..], Vec::as_slice);
        if is_gone(edits) {
            continue;
        }
        let mine = |dots: &[Dot]| dots.iter().any(|other| names.is_same(other, dot));
        let entries: BTreeSet<usize> = (0..met.occ.len())
            .filter(|&at| {
                let entry = &met.occ[at];
                let chosen = chosen(edits, at).iter().filter_map(|&n| entry.cand.get(n));
                mine(&entry.dots) || chosen.into_iter().any(|dots| mine(dots))
            })
            .collect();
        add(&mut total, met, &entries);
    }
    total
}

fn chosen<'a>(changes: &[&'a Change], at: usize) -> &'a [usize] {
    let last = changes.iter().rev().find_map(|change| match change {
        Change::Choose { entry, on } if *entry == at => Some(on.as_slice()),
        _ => None,
    });
    last.unwrap_or_default()
}

fn add(total: &mut Meetings, met: &Met, entries: &BTreeSet<usize>) {
    total.met += entries.len();
    for act in &met.acts {
        match act {
            Act::Open { entry, .. } => total.opened += usize::from(entries.contains(entry)),
            Act::Hover { .. } => {}
            Act::Replay { source, .. } => {
                let replayed = entries
                    .iter()
                    .filter(|&&at| overlaps(&met.occ[at], *source));
                total.replayed += replayed.count();
            }
        }
    }
}

fn overlaps(entry: &Occurrence, (from, to): (i64, i64)) -> bool {
    let places = entry
        .when
        .as_ref()
        .map_or(entry.places.as_slice(), std::slice::from_ref);
    let within = |&(start, end): &(i64, i64)| {
        (start < to && end > from) || (start == end && from <= start && start < to)
    };
    places.iter().any(within)
}
