//! What is worked out from the events. Nothing here is a fact that could be lost.
use super::{Names, read};
use crate::{StorageError, candidates::marked, review_admission::SOLUTION_HELPS};
use mlearn_core::history::{
    Answer, Change, Dot, Edit, Event, EventId, Finding, Got, Lineage, LinkEnd, Mark, Origin, Place, Record,
    Said, ScaffoldKind, Standing, Statement, statements,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet};

/// A link with more events than this is worked out right after the save, not during it.
const AT_ONCE: usize = 2_000;

/// `SOLUTION_HELPS` in the unit of events.
const SOLUTION_HELPS_MS: i64 = SOLUTION_HELPS * 1_000;

fn link_key(link: &LinkEnd) -> String {
    format!("link:{link}")
}

fn change_key(of: &EventId) -> String {
    format!("change:{of}")
}

pub(super) fn erased_key(of: impl std::fmt::Display) -> String {
    format!("erased:{of}")
}

/// Only what was shown in the last hour matters, so a solution is found by its hour.
fn shown_key(at: i64) -> String {
    format!("shown:{}", at.div_euclid(SOLUTION_HELPS_MS))
}

fn dot_key(dot: &Dot) -> String {
    format!("dot:{dot}")
}

/// The links an event names as something it is about.
fn links(event: &Event) -> Vec<&LinkEnd> {
    match event {
        Event::Answer(answer) => {
            let uses = answer.parts.iter().flat_map(|part| part.need.uses());
            uses.map(|link| &link.of).collect()
        }
        Event::Say(say) => {
            let other = match &say.said {
                Said::Mixed { with, .. } => with.as_slice(),
                _ => &[],
            };
            say.said.on().iter().chain(other).collect()
        }
        Event::Edit(Edit {
            change: Change::Replace { parts, .. },
            ..
        }) => {
            let uses = parts.iter().flat_map(|part| part.need.uses());
            uses.map(|link| &link.of).collect()
        }
        Event::Edit(_) | Event::Meeting(_) | Event::Pick(_) | Event::Sync(_) | Event::Def(_) => {
            Vec::new()
        }
    }
}

fn keys(event: &Event) -> BTreeSet<String> {
    let mut keys: BTreeSet<_> = links(event).into_iter().map(link_key).collect();
    match event {
        Event::Meeting(met) => {
            let dots = |entry: &'_ mlearn_core::history::Occurrence| {
                let all = entry.dots.iter().chain(entry.cand.iter().flatten());
                all.map(dot_key).collect::<Vec<_>>()
            };
            keys.extend(met.occ.iter().flat_map(dots));
            keys.extend(met.solution().map(|_| shown_key(met.stamp.t)));
        }
        Event::Edit(edit) => {
            keys.insert(change_key(&edit.of));
            if edit.change == Change::Erase {
                keys.insert(erased_key(&edit.of));
            }
        }
        Event::Def(def) => {
            keys.insert(format!("def:{}", def.link));
        }
        Event::Answer(_) | Event::Say(_) | Event::Pick(_) | Event::Sync(_) => {}
    }
    keys
}

pub(super) fn has(db: &Connection, key: &str) -> Result<bool, StorageError> {
    Ok(db
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM about WHERE key=?1)")?
        .query_row([key], |r| r.get(0))?)
}

/// Whether a solution showed one of these links a moment ago, on any device. An answer about the link
/// itself says how long ago that was, so its solution only counts in the session it belongs to.
pub(crate) fn was_just_shown(
    db: &Connection,
    names: &Names,
    links: &[&LinkEnd],
    session: &str,
    now: i64,
) -> Result<bool, StorageError> {
    let now = now * 1_000;
    let mut elsewhere = db.prepare_cached(
        "SELECT result.got FROM result JOIN answered ON answered.id=result.id
         WHERE result.id=?1 AND result.link=?2 AND answered.session IS NOT ?3",
    )?;
    for hour in [now - SOLUTION_HELPS_MS, now, now + SOLUTION_HELPS_MS] {
        for record in about(db, &shown_key(hour))? {
            let Event::Meeting(met) = &record.event else {
                continue;
            };
            let is_fresh = (met.stamp.t - now).abs() < SOLUTION_HELPS_MS;
            let Some(solution) = met.solution().filter(|_| is_fresh) else {
                continue;
            };
            for link in links {
                if !solution.gives.keys().any(|given| names.links.is_same(given, link)) {
                    continue;
                }
                let first = names.links.same(link).to_string();
                let got = elsewhere
                    .query_row(params![met.from.id, first, session], |row| row.get(0))
                    .optional()?
                    .map(|got| serde_json::from_value(serde_json::Value::String(got)))
                    .transpose()?;
                if matches!(got, None | Some(Got::Skip | Got::Unjudged)) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn about(db: &Connection, key: &str) -> Result<Vec<Record>, StorageError> {
    let mut statement = db.prepare_cached(
        "SELECT e.id,e.body FROM about a JOIN event e ON e.n=a.n WHERE a.key=?1 ORDER BY a.n",
    )?;
    let rows = statement.query_map([key], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    rows.map(|row| {
        let (id, body) = row?;
        Ok(Record {
            id: EventId::parse(&id)?,
            // Only events that passed the check are in the index.
            event: Event::reread(&body)?,
        })
    })
    .collect()
}

/// Every change to an event.
pub(super) fn changes(db: &Connection, of: &EventId) -> Result<Vec<Record>, StorageError> {
    about(db, &change_key(of))
}

pub(super) fn index(
    db: &Connection,
    n: i64,
    id: &EventId,
    event: &Event,
) -> Result<(), StorageError> {
    let mut statement = db.prepare_cached("INSERT OR IGNORE INTO about VALUES(?1,?2)")?;
    for key in keys(event) {
        statement.execute(params![key, n])?;
    }
    raise(db, id, event)
}

pub(super) fn unindex(db: &Connection, n: i64, event: &Event) -> Result<(), StorageError> {
    let mut statement = db.prepare_cached("DELETE FROM about WHERE key=?1 AND n=?2")?;
    for key in keys(event) {
        statement.execute(params![key, n])?;
    }
    Ok(())
}

/// Notes the moment an event counts for each of its places. A correction puts its answer on
/// the links it names, whichever of the two arrives first.
fn raise(db: &Connection, id: &EventId, event: &Event) -> Result<(), StorageError> {
    let mut places: Vec<(Place, i64)> = Vec::new();
    for place in event.places() {
        let at = event.moment(|other| *other == place);
        places.push((place, at));
    }
    let mut corrected = |answer: &Event, change: &Event| {
        for link in links(change) {
            let place = Place::Link(link.clone());
            let at = answer.moment(|other| *other == place);
            places.push((place, at));
        }
    };
    match event {
        Event::Edit(edit) => {
            if let Some(target) = read(db, &edit.of)? {
                corrected(&target, event);
            }
        }
        Event::Answer(_) => {
            for change in changes(db, id)? {
                corrected(event, &change.event);
            }
        }
        Event::Meeting(_) | Event::Say(_) | Event::Pick(_) | Event::Sync(_) | Event::Def(_) => {}
    }
    let mut statement = db.prepare_cached(
        "INSERT INTO last VALUES(?1,?2) ON CONFLICT(place) DO UPDATE SET at=max(at,excluded.at)",
    )?;
    for (place, at) in places {
        statement.execute(params![place.to_string(), at])?;
    }
    Ok(())
}

/// Every link whose state may depend on this event, each under its first name.
pub(super) fn touched(
    db: &Connection,
    names: &Names,
    id: &EventId,
    event: &Event,
) -> Result<BTreeSet<LinkEnd>, StorageError> {
    let mut events = vec![event.clone()];
    let of = match event {
        Event::Edit(edit) => {
            events.extend(read(db, &edit.of)?);
            &edit.of
        }
        Event::Answer(_) | Event::Say(_) => id,
        Event::Meeting(_) | Event::Pick(_) | Event::Sync(_) | Event::Def(_) => {
            return Ok(BTreeSet::new());
        }
    };
    events.extend(changes(db, of)?.into_iter().map(|record| record.event));
    let first = |link: &LinkEnd| names.links.same(link).clone();
    Ok(events.iter().flat_map(links).map(first).collect())
}

struct Row {
    standing: Standing,
    last_at: i64,
    stale: bool,
}

fn row(db: &Connection, link: &LinkEnd) -> Result<Option<Row>, StorageError> {
    let mark = |state: Option<String>, at: Option<i64>| -> Result<Option<Mark>, StorageError> {
        let (Some(state), Some(at)) = (state, at) else {
            return Ok(None);
        };
        let state = serde_json::from_value(serde_json::Value::String(state))?;
        Ok(Some(Mark { state, at }))
    };
    db.prepare_cached(
        "SELECT said,said_at,answer,answer_at,last_at,stale,tested FROM state WHERE link=?1",
    )?
    .query_row([link.to_string()], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
        ))
    })
    .optional()?
    .map(
        |(said, said_at, answer, answer_at, last_at, stale, tested)| {
            Ok(Row {
                standing: Standing {
                    said: mark(said, said_at)?,
                    answer: mark(answer, answer_at)?,
                    tested,
                },
                last_at,
                stale,
            })
        },
    )
    .transpose()
}

fn write(db: &Connection, link: &LinkEnd, row: &Row) -> Result<(), StorageError> {
    let text = |mark: Option<Mark>| mark.map(|mark| mark.state.name());
    let link = link.to_string();
    let mut save =
        db.prepare_cached("INSERT OR REPLACE INTO state VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?;
    marked(db, &link, || {
        save.execute(params![
            link,
            text(row.standing.said),
            row.standing.said.map(|mark| mark.at),
            text(row.standing.answer),
            row.standing.answer.map(|mark| mark.at),
            row.last_at,
            row.stale,
            row.standing.state().name(),
            row.standing.tested,
        ])?;
        Ok(())
    })
}

fn forget(db: &Connection, link: &LinkEnd) -> Result<(), StorageError> {
    let link = link.to_string();
    marked(db, &link, || {
        db.execute("DELETE FROM state WHERE link=?1", [&link])?;
        Ok(())
    })
}

fn moment(names: &Names, link: &LinkEnd, event: &Event) -> i64 {
    event.moment(|place| matches!(place, Place::Link(on) if names.links.is_same(on, link)))
}

/// When an event happened by its own clock.
pub(super) fn time(event: &Event) -> Option<i64> {
    match event {
        Event::Answer(answer) => Some(match &answer.origin {
            Origin::Device(stamp) => stamp.t,
            Origin::Import(import) => import.t,
        }),
        _ => event.stamp().map(|stamp| stamp.t),
    }
}

/// What the events say about a link, oldest first. An answer that was shown a moment ago takes the
/// worth from a right one. Whoever misses it all the same does not know it.
pub(super) fn told(link: &LinkEnd, names: &Lineage<LinkEnd>, records: &[Record]) -> Vec<Statement> {
    let mut cold = records.to_vec();
    let mut is_shown = false;
    for record in &mut cold {
        if let Event::Answer(Answer {
            scaffolds: Some(scaffolds),
            ..
        }) = &mut record.event
        {
            let all = scaffolds.len();
            scaffolds.retain(|shown| shown.scaffold.kind != ScaffoldKind::SolutionBefore);
            is_shown |= scaffolds.len() < all;
        }
    }
    if is_shown {
        let missed = statements(link, names, &cold).into_iter();
        let missed = missed.filter(|statement| is_missed(&statement.finding));
        let missed: BTreeSet<_> = missed.map(|statement| statement.id).collect();
        for (cold, record) in cold.iter_mut().zip(records) {
            if !missed.contains(&record.id) {
                cold.clone_from(record);
            }
        }
    }
    statements(link, names, &cold)
}

fn is_missed(finding: &Finding) -> bool {
    let Finding::Result { clear, .. } = finding else {
        return false;
    };
    matches!(clear, Some((_, Got::Wrong)))
}

/// The statements about a link that its state may rest on, oldest first. Every answer shows the
/// solution, so whatever comes soon after it counts as helped. Only a miss still says something.
pub(super) fn proving(told: Vec<Statement>, records: &[Record]) -> Vec<Statement> {
    let times: BTreeMap<_, _> = records
        .iter()
        .filter_map(|record| Some((&record.id, time(&record.event)?)))
        .collect();
    let mut shown = BTreeSet::new();
    let mut proving = Vec::with_capacity(told.len());
    for statement in told {
        let at = times.get(&statement.id).copied();
        let is_soon = at.is_some_and(|at| {
            let near = at - SOLUTION_HELPS_MS + 1..at + SOLUTION_HELPS_MS;
            shown.range(near).next().is_some()
        });
        if !matches!(statement.finding, Finding::Said(_)) {
            shown.extend(at);
        }
        let is_said = matches!(statement.finding, Finding::Said(_));
        if !is_soon || is_missed(&statement.finding) || is_said {
            proving.push(statement);
        }
    }
    proving
}

/// What one answer counts for, with the answers around it. The state and Progress judge it alike.
struct Verdict {
    id: EventId,
    /// Whether it was right. None: it proves neither.
    proof: Option<bool>,
    /// The solution was there, or had been a moment ago.
    helped: bool,
}

fn verdicts(told: &[Statement], proving: &[Statement]) -> Vec<Verdict> {
    let proves: BTreeSet<_> = proving.iter().map(|statement| &statement.id).collect();
    let verdict = |statement: &Statement| {
        let is_proving = proves.contains(&statement.id);
        let (clear, was_helped) = match &statement.finding {
            Finding::Said(_) => return None,
            Finding::Result { outcomes, clear } => {
                let helped = outcomes.iter().all(|outcome| outcome.help.is_some());
                (*clear, clear.is_none() && helped)
            }
            Finding::Joint(outcome) => (None, outcome.help.is_some()),
            Finding::Given => (None, true),
        };
        Some(Verdict {
            id: statement.id.clone(),
            proof: clear
                .filter(|_| is_proving)
                .map(|(_, got)| got == Got::Right),
            helped: was_helped || !is_proving,
        })
    };
    told.iter().filter_map(verdict).collect()
}

fn keep(db: &Connection, link: &LinkEnd, verdicts: &[Verdict]) -> Result<(), StorageError> {
    let link = link.to_string();
    let mut save =
        db.prepare_cached("UPDATE result SET proof=?3,helped=?4 WHERE id=?1 AND link=?2")?;
    for verdict in verdicts {
        save.execute(params![
            verdict.id.as_str(),
            link,
            verdict.proof,
            verdict.helped
        ])?;
    }
    Ok(())
}

/// The newest event on a link needs only the row of that link, unless it is an answer that may
/// have come soon after another one. Anything else is worked out from the events.
pub(super) fn add_newest(
    db: &Connection,
    names: &Names,
    links: &BTreeSet<LinkEnd>,
    record: Record,
) -> Result<(), StorageError> {
    let record = [record];
    let is_answer = matches!(record[0].event, Event::Answer(_));
    let answered = time(&record[0].event).filter(|_| is_answer);
    for link in links {
        let last_at = moment(names, link, &record[0].event);
        let mut standing = match row(db, link)? {
            Some(row) if row.stale => continue,
            Some(row)
                if last_at <= row.last_at
                    || answered.is_some_and(|at| at - row.last_at < SOLUTION_HELPS_MS) =>
            {
                refresh(db, names, link)?;
                continue;
            }
            Some(row) => row.standing,
            None => Standing::default(),
        };
        let told = told(link, &names.links, &record);
        for statement in &told {
            standing.take(statement);
        }
        keep(db, link, &verdicts(&told, &told))?;
        write(
            db,
            link,
            &Row {
                standing,
                last_at,
                stale: false,
            },
        )?;
    }
    Ok(())
}

/// Works a link out again, or marks it if its history is long.
pub(super) fn refresh(db: &Connection, names: &Names, link: &LinkEnd) -> Result<(), StorageError> {
    let mut statement =
        db.prepare_cached("SELECT count(*) FROM (SELECT 1 FROM about WHERE key=?1 LIMIT ?2)")?;
    let mut events = 0;
    for name in names.links.names(link) {
        events += statement.query_row(params![link_key(&name), AT_ONCE + 1], |r| {
            r.get::<_, usize>(0)
        })?;
    }
    if events > AT_ONCE {
        db.execute(
            "INSERT INTO state VALUES(?1,NULL,NULL,NULL,NULL,-1,1,'untracked',0)
             ON CONFLICT(link) DO UPDATE SET stale=1",
            [link.to_string()],
        )?;
        return Ok(());
    }
    work_out(db, names, link)
}

fn work_out(db: &Connection, names: &Names, link: &LinkEnd) -> Result<(), StorageError> {
    match compute(db, names, link)? {
        Some((row, verdicts)) => {
            write(db, link, &row)?;
            keep(db, link, &verdicts)
        }
        None => forget(db, link),
    }
}

/// Puts what is known under several names of a link together under the first one.
pub(super) fn join(db: &Connection, names: &Names, link: &LinkEnd) -> Result<(), StorageError> {
    for name in names.links.names(link) {
        forget(db, &name)?;
    }
    for record in about_link(db, names, link)? {
        if matches!(record.event, Event::Answer(_)) {
            super::answers::refresh(db, names, &record.id)?;
        }
    }
    work_out(db, names, link)
}

/// Whether `name` is one of the names of a link that a view holds. Both are SQL expressions.
pub(crate) fn names_sql(name: &str, link: &str) -> String {
    format!(
        "{name} IN (SELECT {link} UNION ALL SELECT one FROM alias WHERE kind='link' AND other={link})"
    )
}

/// The abilities a used link is about, as the release said that asked: `one` is its definition
/// and `ability` the ability. `link` is an SQL expression.
pub(crate) fn abilities_sql(link: &str) -> String {
    format!(
        "FROM (SELECT {link} AS name UNION ALL
               SELECT one FROM alias WHERE kind='link' AND other={link}) used
         JOIN about ON about.key='def:'||substr(used.name,1,instr(used.name,'>')-1)
         JOIN event one ON one.n=about.n
         JOIN ability ON ability.package=one.body->>'$.pkg' AND ability.kind=one.body->>'$.type'
            AND ability.end=substr(used.name,instr(used.name,'>')+1)"
    )
}

/// The state of a link from its events alone. `None`: nothing was ever recorded about it.
fn compute(
    db: &Connection,
    names: &Names,
    link: &LinkEnd,
) -> Result<Option<(Row, Vec<Verdict>)>, StorageError> {
    let records = about_link(db, names, link)?;
    let counts = |record: &&Record| matches!(record.event, Event::Answer(_) | Event::Say(_));
    let moments = records
        .iter()
        .filter(counts)
        .map(|record| moment(names, link, &record.event));
    let Some(last_at) = moments.max() else {
        return Ok(None);
    };
    let told = told(link, &names.links, &records);
    let proving = proving(told.clone(), &records);
    let row = Row {
        standing: Standing::of(&proving),
        last_at,
        stale: false,
    };
    Ok(Some((row, verdicts(&told, &proving))))
}

/// Everything needed to read a link: the events that name it, what a correction that names it
/// refers to, and every change to those.
pub(crate) fn about_link(
    db: &Connection,
    names: &Names,
    link: &LinkEnd,
) -> Result<Vec<Record>, StorageError> {
    let mut found = BTreeMap::new();
    for name in names.links.names(link) {
        for record in about(db, &link_key(&name))? {
            if let Event::Edit(edit) = &record.event {
                if let Some(target) = read(db, &edit.of)? {
                    found.insert(edit.of.clone(), target);
                }
            } else {
                found.insert(record.id, record.event);
            }
        }
    }
    let mut records = Vec::with_capacity(found.len());
    for (id, event) in found {
        records.extend(changes(db, &id)?);
        records.push(Record { id, event });
    }
    Ok(records)
}

/// Every meeting with a dot, and every change to those.
pub(super) fn about_dot(
    db: &Connection,
    names: &Names,
    dot: &Dot,
) -> Result<Vec<Record>, StorageError> {
    let mut found = BTreeMap::new();
    for name in names.dots.names(dot) {
        for record in about(db, &dot_key(&name))? {
            found.insert(record.id, record.event);
        }
    }
    let mut records = Vec::with_capacity(found.len());
    for (id, event) in found {
        records.extend(changes(db, &id)?);
        records.push(Record { id, event });
    }
    Ok(records)
}

pub(super) fn standing(
    db: &Connection,
    names: &Names,
    link: &LinkEnd,
) -> Result<Standing, StorageError> {
    let link = names.links.same(link);
    let row = match row(db, link)? {
        Some(row) if row.stale => compute(db, names, link)?.map(|(row, _)| row),
        row => row,
    };
    Ok(row.map(|row| row.standing).unwrap_or_default())
}

/// The row in `state` of the link that stands for an ability of a listed item, as an SQL
/// expression over it. The arguments are SQL identifiers or placeholders, never text of a request.
fn listed(field: &str, package: &str, item: &str, ability: &str) -> String {
    format!(
        "(SELECT {field} FROM listed_abilities main JOIN state s ON s.link=
            coalesce((SELECT other FROM alias WHERE kind='link' AND one=main.link),main.link)
          WHERE main.package_id={package} AND main.item_id={item} AND main.ability={ability})"
    )
}

pub(crate) fn listed_state_sql(package: &str, item: &str, ability: &str) -> String {
    format!(
        "coalesce({},'untracked')",
        listed("s.now", package, item, ability)
    )
}

/// 1 if it was ever answered without help. What the learner only said is not an answer.
pub(crate) fn listed_tested_sql(package: &str, item: &str, ability: &str) -> String {
    format!(
        "coalesce({},0)",
        listed("s.tested", package, item, ability)
    )
}

pub(super) fn settle_one(db: &Connection, names: &Names) -> Result<bool, StorageError> {
    let link: Option<String> = db
        .query_row("SELECT link FROM state WHERE stale=1 LIMIT 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(link) = link else {
        return Ok(false);
    };
    work_out(db, names, &LinkEnd::parse(&link)?)?;
    Ok(true)
}

/// Makes every view again from the events.
pub(super) fn rebuild(db: &Connection, names: &Names) -> Result<(), StorageError> {
    db.execute_batch("DELETE FROM about; DELETE FROM state; DELETE FROM last;")?;
    let mut found = BTreeSet::new();
    let mut answers = Vec::new();
    let mut statement = db.prepare("SELECT n,id,body FROM event ORDER BY n")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id = EventId::parse(&row.get::<_, String>(1)?)?;
        if let Ok(event) = Event::parse(&row.get::<_, String>(2)?) {
            index(db, row.get(0)?, &id, &event)?;
            found.extend(
                links(&event)
                    .into_iter()
                    .map(|link| names.links.same(link).clone()),
            );
            if matches!(event, Event::Answer(_)) {
                answers.push(id);
            }
        }
    }
    super::answers::rebuild(db, names, &answers)?;
    found.iter().try_for_each(|link| work_out(db, names, link))
}
