//! The learner's history: one permanent table, and views that can always be made again.
//! Rules: `mlearn_core::history`. Design: `docs/architecture/learner-history.md`.
mod answers;
mod evidence;
mod kept;
mod views;
pub(crate) use answers::{given, is_easy};
pub(crate) use views::{
    abilities_sql, listed_state_sql, listed_tested_sql, names_sql, was_just_shown,
};

#[cfg(test)]
mod tests;

use crate::{ProfileStore, StorageError};
use mlearn_core::history::{
    Answer, Change, Dot, END_OF_TIME, Edit, Event, EventId, KnowledgeState, Lineage, LinkEnd, Standing,
    Meetings, Origin, Place, Record, Stamp, Understood, meetings,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// The rules that made the views. A profile with other views gets new ones when it opens.
const RULES: u32 = 6;

pub(crate) fn create(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS event(
            n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, body TEXT NOT NULL,
            came TEXT);
         CREATE TABLE IF NOT EXISTS about(
            key TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(key,n)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS state(
            link TEXT PRIMARY KEY NOT NULL, said TEXT, said_at INTEGER, answer TEXT, answer_at INTEGER,
            last_at INTEGER NOT NULL, stale INTEGER NOT NULL, now TEXT NOT NULL,
            tested INTEGER NOT NULL) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS state_stale ON state(link) WHERE stale=1;
         CREATE TABLE IF NOT EXISTS last(
            place TEXT PRIMARY KEY NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
         -- `other` is the name the views use for `one`.
         CREATE TABLE IF NOT EXISTS alias(
            kind TEXT NOT NULL, one TEXT NOT NULL, other TEXT NOT NULL,
            PRIMARY KEY(kind,one,other)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS here(
            one INTEGER PRIMARY KEY CHECK(one=1), name TEXT NOT NULL, next INTEGER NOT NULL,
            rules INTEGER NOT NULL, changed INTEGER NOT NULL DEFAULT 0,
            reread INTEGER NOT NULL DEFAULT 0);",
    )?;
    answers::create(db)?;
    kept::create(db)?;
    db.execute(
        "INSERT OR IGNORE INTO here(one,name,next,rules) VALUES(1,lower(hex(randomblob(8))),1,?1)",
        [RULES],
    )?;
    Ok(())
}

/// Names that mean the same, as the installed packages list them.
#[derive(Default)]
pub(crate) struct Names {
    pub links: Lineage<LinkEnd>,
    pub dots: Lineage<Dot>,
}

impl Names {
    pub(crate) fn read(db: &Connection) -> Result<Self, StorageError> {
        let mut statement = db.prepare("SELECT kind,one,other FROM alias")?;
        let rows = statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<(String, String, String)>, _>>()?;
        let (mut links, mut dots) = (Vec::new(), Vec::new());
        for (kind, one, other) in rows {
            if kind == "link" {
                links.push((LinkEnd::parse(&one)?, LinkEnd::parse(&other)?));
            } else {
                dots.push((Dot::parse(&one)?, Dot::parse(&other)?));
            }
        }
        Ok(Self {
            links: Lineage::new(links),
            dots: Lineage::new(dots),
        })
    }
}

/// Grows with every event that can change a state, so a list can tell that it is out of date.
/// What was only met leaves every list as it is.
pub(crate) fn revision(db: &Connection) -> Result<u32, StorageError> {
    Ok(db.query_row("SELECT changed FROM here", [], |r| r.get(0))?)
}

/// Works out what was put off, so that lists see it.
pub(crate) fn settle(db: &Connection, names: &Names) -> Result<(), StorageError> {
    while views::settle_one(db, names)? {}
    Ok(())
}

/// When something began: milliseconds, and minutes east of Greenwich.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub t: i64,
    pub z: i32,
}

/// Saves something that just happened here. `make` gets the stamp of this installation.
/// `false`: this event was saved before, so the command that made it was only repeated.
pub(crate) fn record(
    db: &Connection,
    names: &Names,
    id: &EventId,
    at: Clock,
    make: impl FnOnce(Stamp) -> Event,
) -> Result<bool, StorageError> {
    if stored(db, id)?.is_some() {
        return Ok(false);
    }
    let (by, c) = db.query_row("SELECT name,next FROM here", [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let mut event = make(Stamp {
        by,
        c,
        t: at.t,
        z: at.z,
        w: BTreeMap::new(),
    });
    if let Event::Edit(edit) = &event {
        let target = read(db, &edit.of)?
            .ok_or_else(|| StorageError::Invalid("Nothing saved to change".into()))?;
        edit.check_target(&target)?;
    }
    // What is said now counts later than everything this device already knew about the same place.
    let mut later = BTreeMap::new();
    for place in event.places() {
        let last = latest(db, names, &place)?;
        if last >= at.t {
            later.insert(place, (last + 1).min(END_OF_TIME * 2 - 1));
        }
    }
    if let Some(stamp) = event.stamp_mut() {
        stamp.w = later;
    }
    let saved = insert(db, names, id, &event.to_text()?, None)?;
    db.execute("UPDATE here SET next=next+1", [])?;
    Ok(saved)
}

/// Saves what links meant when they were used, once for each release.
pub(crate) fn explain(db: &Connection, names: &Names, meant: &[Event]) -> Result<(), StorageError> {
    for meaning in meant {
        let text = meaning.to_text()?;
        insert(db, names, &EventId::of("def", &[&text]), &text, None)?;
    }
    Ok(())
}

/// Stores the exact text of an event and brings the views up to date. `came` names the paired
/// device it arrived from.
/// `false`: nothing new, or it was erased before.
pub(crate) fn insert(
    db: &Connection,
    names: &Names,
    id: &EventId,
    raw: &str,
    came: Option<&str>,
) -> Result<bool, StorageError> {
    let event = Event::parse(raw).ok();
    if is_erased(db, id, event.as_ref())? {
        return Ok(false);
    }
    let mut links = BTreeSet::new();
    let previous = stored(db, id)?;
    let replaced = previous.is_some();
    if let Some((n, old)) = previous {
        let before = Event::parse(&old).ok();
        let (here, new) = (understood(before.as_ref()), understood(event.as_ref()));
        if old == raw || here > new || here == new && Sha256::digest(&old) < Sha256::digest(raw) {
            return Ok(false);
        }
        if let Some(old) = before {
            links = views::touched(db, names, id, &old)?;
            views::unindex(db, n, &old)?;
        }
        // It gets a new place at the end, so that every other device receives this text too.
        db.execute("DELETE FROM event WHERE n=?1", [n])?;
        db.execute("UPDATE here SET reread=reread+1", [])?;
    }
    db.prepare_cached("INSERT INTO event(id,body,came) VALUES(?1,?2,?3)")?
        .execute(params![id.as_str(), raw, came])?;
    let n = db.last_insert_rowid();
    // An event of a newer version is kept and passed on, but not read.
    if let Some(event) = event {
        views::index(db, n, id, &event)?;
        links.extend(views::touched(db, names, id, &event)?);
        if let Event::Edit(Edit {
            of,
            change: Change::Erase,
            ..
        }) = &event
        {
            erase(db, of)?;
        }
        if matches!(event, Event::Answer(_) | Event::Say(_) | Event::Edit(_)) {
            db.execute("UPDATE here SET changed=changed+1", [])?;
        }
        match &event {
            Event::Answer(_) => answers::refresh(db, names, id)?,
            Event::Edit(edit) => answers::refresh(db, names, &edit.of)?,
            Event::Meeting(_) | Event::Say(_) | Event::Pick(_) | Event::Sync(_) | Event::Def(_) => {
            }
        }
        let changed = !views::changes(db, id)?.is_empty();
        let record = Record {
            id: id.clone(),
            event,
        };
        if !replaced && !changed && matches!(record.event, Event::Answer(_) | Event::Say(_)) {
            return views::add_newest(db, names, &links, record).map(|()| true);
        }
    }
    for link in &links {
        views::refresh(db, names, link)?;
    }
    Ok(true)
}

/// Which reading of another program's record an answer is.
pub(crate) fn understood(event: Option<&Event>) -> Option<&Understood> {
    match event {
        Some(Event::Answer(answer)) => match &answer.origin {
            Origin::Import(import) => import.read.as_ref(),
            Origin::Device(_) => None,
        },
        _ => None,
    }
}

/// The name of a copied review and which reading of it this text is.
pub(crate) fn read_from(raw: &str) -> Option<(String, Understood)> {
    let Ok(Event::Answer(answer)) = Event::parse(raw) else {
        return None;
    };
    match answer.origin {
        Origin::Import(import) => Some((import.key, import.read?)),
        Origin::Device(_) => None,
    }
}

/// The latest moment anything counts for a place, under all of its names.
fn latest(db: &Connection, names: &Names, place: &Place) -> Result<i64, StorageError> {
    let places = match place {
        Place::Link(link) => names
            .links
            .names(link)
            .into_iter()
            .map(Place::Link)
            .collect(),
        Place::Event(_) => vec![place.clone()],
    };
    let mut statement = db.prepare_cached("SELECT at FROM last WHERE place=?1")?;
    let mut latest = -1;
    for place in places {
        let at = statement
            .query_row([place.to_string()], |r| r.get(0))
            .optional()?;
        latest = latest.max(at.unwrap_or(-1));
    }
    Ok(latest)
}

fn stored(db: &Connection, id: &EventId) -> Result<Option<(i64, String)>, StorageError> {
    Ok(db
        .prepare_cached("SELECT n,body FROM event WHERE id=?1")?
        .query_row([id.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?)
}

/// `None` also for an event this version cannot read.
pub(crate) fn read(db: &Connection, id: &EventId) -> Result<Option<Event>, StorageError> {
    Ok(stored(db, id)?.and_then(|(_, raw)| Event::parse(&raw).ok()))
}

/// The erasing event remembers the ID, so nothing erased comes back from another device.
fn is_erased(db: &Connection, id: &EventId, event: Option<&Event>) -> Result<bool, StorageError> {
    let of = match event {
        Some(Event::Edit(Edit {
            change: Change::Erase,
            ..
        })) => return Ok(false),
        Some(Event::Edit(edit)) => &edit.of,
        Some(Event::Meeting(met))
            if met.solution().is_some() && views::has(db, &views::erased_key(&met.from.id))? =>
        {
            return Ok(true);
        }
        _ => id,
    };
    views::has(db, &views::erased_key(of))
}

/// What the solution of a question showed, under the name of the answer to it.
pub(crate) fn solution_id(answer: &EventId) -> EventId {
    EventId::of("solution", &[answer.as_str()])
}

/// Deletes an event, what its solution showed and every change to it, except the erasing itself.
fn erase(db: &Connection, of: &EventId) -> Result<(), StorageError> {
    let mut gone: Vec<EventId> = views::changes(db, of)?
        .into_iter()
        .filter(
            |record| !matches!(&record.event, Event::Edit(edit) if edit.change == Change::Erase),
        )
        .map(|record| record.id)
        .collect();
    if !matches!(
        read(db, of)?,
        Some(Event::Edit(_) | Event::Sync(_) | Event::Def(_))
    ) {
        gone.push(of.clone());
    }
    gone.push(solution_id(of));
    for id in gone {
        if let Some((n, raw)) = stored(db, &id)? {
            if let Ok(event) = Event::parse(&raw) {
                views::unindex(db, n, &event)?;
            }
            db.execute("DELETE FROM event WHERE n=?1", [n])?;
        }
    }
    Ok(())
}

/// Which history this is, and how often something already in it came to mean something else.
/// While it stays the same, a reader that follows the history only needs what is new.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryMark {
    name: String,
    reread: i64,
}

impl HistoryMark {
    /// Whether positions in one also count in the other. They do not after a backup was restored.
    #[must_use]
    pub fn is_same_history(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// What the learner did here after a position in the history, and what else there is.
#[derive(Debug, Default)]
pub struct OwnHistory {
    /// The last position that was looked at.
    pub end: i64,
    pub records: Vec<Record>,
    pub definitions: usize,
    pub others: usize,
}

impl ProfileStore {
    /// Names of links that mean the same, each with the first one.
    #[must_use]
    pub fn renamed_links(&self) -> Vec<(LinkEnd, LinkEnd)> {
        let names = &self.names.links;
        let listed = names.listed().map(|name| (name, names.same(name)));
        let mut renamed: Vec<_> = listed
            .filter(|(name, first)| name != first)
            .map(|(name, first)| (name.clone(), first.clone()))
            .collect();
        renamed.sort();
        renamed
    }

    pub fn history_mark(&self) -> Result<HistoryMark, StorageError> {
        let read = |row: &rusqlite::Row<'_>| {
            Ok(HistoryMark {
                name: row.get(0)?,
                reread: row.get(1)?,
            })
        };
        let sql = "SELECT name,reread FROM here";
        Ok(self.connection.query_row(sql, [], read)?)
    }

    /// The next events after a position, in the order they were saved here, and the position
    /// after them. The same position again: there is nothing more. An event of a newer version is
    /// passed over.
    pub fn history_after(
        &self,
        position: i64,
        limit: u32,
    ) -> Result<(i64, Vec<Record>), StorageError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT n,id,body FROM event WHERE n>?1 ORDER BY n LIMIT ?2")?;
        let mut rows = statement.query(params![position, limit])?;
        let (mut end, mut records) = (position, Vec::new());
        while let Some(row) = rows.next()? {
            end = row.get(0)?;
            if let Ok(event) = Event::reread(&row.get::<_, String>(2)?) {
                let id = EventId::parse(&row.get::<_, String>(1)?)?;
                records.push(Record { id, event });
            }
        }
        Ok((end, records))
    }

    /// The same, but only what the learner did here. Of everything else it says how many events there
    /// are: definitions, and what was copied or came from another device.
    pub fn own_history_after(&self, position: i64, limit: u32) -> Result<OwnHistory, StorageError> {
        // The text is only read where it is needed. There can be very many others.
        let mut statement = self.connection.prepare_cached(
            "SELECT n,id,CASE
                WHEN substr(body,1,13)='{\"k\":\"def/1\",' THEN 1
                WHEN came IS NOT NULL OR EXISTS(SELECT 1 FROM copied WHERE copied.id=event.id) THEN 2
                ELSE body END
             FROM event WHERE n>?1 ORDER BY n LIMIT ?2",
        )?;
        let mut rows = statement.query(params![position, limit])?;
        let mut found = OwnHistory {
            end: position,
            ..OwnHistory::default()
        };
        while let Some(row) = rows.next()? {
            found.end = row.get(0)?;
            let body = match row.get_ref(2)? {
                rusqlite::types::ValueRef::Integer(1) => {
                    found.definitions += 1;
                    continue;
                }
                rusqlite::types::ValueRef::Integer(_) => {
                    found.others += 1;
                    continue;
                }
                body => body.as_str().map_err(rusqlite::Error::from)?,
            };
            match Event::reread(body) {
                Ok(Event::Answer(Answer {
                    origin: Origin::Import(_),
                    ..
                })) => found.others += 1,
                Ok(event) => {
                    let id = EventId::parse(&row.get::<_, String>(1)?)?;
                    found.records.push(Record { id, event });
                }
                // An event of a newer version is passed over.
                Err(_) => {}
            }
        }
        Ok(found)
    }

    /// Saves something that just happened here, with its effect on what is shown.
    /// `meant` says what the links it names meant, so the history can be read without the
    /// package. Each meaning is saved once, also when two devices write it.
    pub fn record_event(
        &mut self,
        id: &EventId,
        at: Clock,
        meant: &[Event],
        make: impl FnOnce(Stamp) -> Event,
    ) -> Result<bool, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let saved = record(&tx, &self.names, id, at, make)?;
        kept::drop(&tx, id)?;
        if saved {
            explain(&tx, &self.names, meant)?;
        }
        tx.commit()?;
        Ok(saved)
    }

    /// Learns that two names stand for the same link, as a package says after renaming it. What
    /// happened under either name counts for both from then on.
    pub fn same_links(&mut self, pairs: &[(LinkEnd, LinkEnd)]) -> Result<(), StorageError> {
        let known = &self.names.links;
        let new: Vec<_> = pairs
            .iter()
            .filter(|(one, other)| !known.is_same(one, other))
            .cloned()
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        let old = known
            .listed()
            .map(|name| (name.clone(), known.same(name).clone()));
        let names = Names {
            links: Lineage::new(old.chain(new.iter().cloned())),
            dots: self.names.dots.clone(),
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM alias WHERE kind='link'", [])?;
        for name in names.links.listed() {
            let first = names.links.same(name);
            if first != name {
                tx.execute(
                    "INSERT INTO alias VALUES('link',?1,?2)",
                    [name.to_string(), first.to_string()],
                )?;
            }
        }
        let joined: BTreeSet<_> = new.iter().map(|(one, _)| names.links.same(one)).collect();
        for link in joined {
            views::join(&tx, &names, link)?;
        }
        tx.execute("UPDATE here SET changed=changed+1,reread=reread+1", [])?;
        tx.commit()?;
        self.names = names;
        Ok(())
    }

    /// The state of each link, in the same order.
    pub fn link_states(&self, links: &[LinkEnd]) -> Result<Vec<KnowledgeState>, StorageError> {
        let standings = self.standings(links)?;
        Ok(standings.iter().map(Standing::state).collect())
    }

    /// What each state rests on.
    pub fn standings(&self, links: &[LinkEnd]) -> Result<Vec<Standing>, StorageError> {
        let each = links.iter();
        each.map(|link| views::standing(&self.connection, &self.names, link))
            .collect()
    }

    /// How often something was in front of the learner, and what they did with it.
    pub fn dot_meetings(&self, dot: &Dot) -> Result<Meetings, StorageError> {
        let records = views::about_dot(&self.connection, &self.names, dot)?;
        Ok(meetings(dot, &self.names.dots, &records))
    }

    /// Works out one link whose history was too long to work out while saving.
    /// `false`: nothing is waiting.
    pub fn settle_link(&mut self) -> Result<bool, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let settled = views::settle_one(&tx, &self.names)?;
        tx.commit()?;
        Ok(settled)
    }
}

/// Makes the views again if other rules made them.
pub(crate) fn open(db: &Connection) -> Result<Names, StorageError> {
    let names = Names::read(db)?;
    let rules: u32 = db.query_row("SELECT rules FROM here", [], |r| r.get(0))?;
    if rules != RULES {
        views::rebuild(db, &names)?;
        db.execute("UPDATE here SET rules=?1", [RULES])?;
    }
    Ok(names)
}

impl From<mlearn_core::history::Refused> for StorageError {
    fn from(refused: mlearn_core::history::Refused) -> Self {
        Self::Invalid(refused.to_string())
    }
}
