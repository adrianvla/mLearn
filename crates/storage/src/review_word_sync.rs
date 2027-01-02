//! The words Word Sync may ask, and which of them come first.
use crate::{
    collection::compile_collection, events::{Names, listed_state_sql, listed_tested_sql}, material_validation::bounded,
    review_item_practice, ProfileStore, StorageError,
};
use mlearn_core::{history::{Dot, LinkEnd}, *};
use rusqlite::{params_from_iter, types::Value, Connection, OptionalExtension};
use std::collections::BTreeSet;

/// So many are compared before the first few are taken.
const COMPARED: u32 = 256;

/// A word nobody was asked about yet.
#[derive(Clone, Debug)]
pub struct SyncWord {
    pub item: ItemPracticeItem,
    pub link: LinkEnd,
    pub about: Dot,
    /// Times per million words. Missing: its package does not know.
    pub per_million: Option<f64>,
    /// The learner met it, saved it or has it on a goal.
    pub is_near: bool,
    /// The meaning that was saved, else what stood there when it was last met. Its package says
    /// which of these is a meaning.
    pub seen: Vec<Dot>,
}

/// Says what an answer about each of these words is worth, or that it is not to be asked now.
/// Nothing at all: nobody can say yet.
pub type Worth<'a> = &'a dyn Fn(&[SyncWord]) -> Option<Vec<Option<f64>>>;

/// What may be asked: a condition on `listed_items t`, with the values it names.
struct Scope {
    revision: String,
    /// The place of the ability among the values.
    ability: String,
    from: String,
    values: Vec<Value>,
}

fn scope(db: &Connection, query: &WordSyncQuery) -> Result<Scope, StorageError> {
    bounded(&query.package_id, 512)?;
    bounded(&query.ability, 512)?;
    if !(1..=32).contains(&query.limit) {
        return Err(StorageError::Invalid(
            "Word Sync requires a bound of 1..32 targets".into(),
        ));
    }
    let catalog: Option<(String, String, u32, u32)> = db.query_row(
        "SELECT revision,description,processed,total FROM item_lists WHERE package_id=?1",
        [&query.package_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).optional()?;
    let (revision, description, processed, total) = catalog.ok_or_else(|| {
        StorageError::Invalid("Prepare this package's Knowledge catalog before Word Sync".into())
    })?;
    if processed != total {
        return Err(StorageError::Invalid(
            "Knowledge catalog preparation is incomplete".into(),
        ));
    }
    let description: CollectionDescription = serde_json::from_str(&description)?;
    if !description
        .word_sync_abilities
        .as_ref()
        .is_some_and(|abilities| abilities.contains(&query.ability))
    {
        return Err(StorageError::Invalid(
            "Word Sync ability is unavailable".into(),
        ));
    }
    let mut compiled = compile_collection(
        &CollectionQuery {
            package_id: Some(query.package_id.clone()),
            list: CollectionList::Knowledge,
            filter: query.filter.clone(),
            sort: CollectionSort::Default,
            after: None,
        },
        &description,
    )?;
    compiled.values.push(Value::Text(query.ability.clone()));
    let ability = format!("?{}", compiled.values.len());
    // Only what has no state: what the learner said about it is one. A near miss sets none, and
    // the word was asked all the same.
    let state = listed_state_sql("t.package_id", "t.item_id", &ability);
    let assessed = listed_tested_sql("t.package_id", "t.item_id", &ability);
    let from = format!(
        "{} AND {state}='untracked' AND {assessed}=0
         AND EXISTS(SELECT 1 FROM listed_abilities f WHERE f.package_id=t.package_id
             AND f.item_id=t.item_id AND f.ability={ability} AND f.asked=1)
         AND NOT EXISTS(SELECT 1 FROM capture_exclusions e WHERE e.package_id=t.package_id
             AND e.item_id=t.item_id AND e.excluded=1)",
        compiled.membership
    );
    Ok(Scope {
        revision,
        ability,
        from,
        values: compiled.values,
    })
}

/// What the learner has to do with comes first, then what its package calls common. Where it does
/// not say, items with more links and meanings come first. What is equal is mixed, always the
/// same way, so that it does not follow the alphabet.
fn nearest(
    db: &Connection,
    query: &WordSyncQuery,
    planned: &BTreeSet<String>,
) -> Result<Vec<SyncWord>, StorageError> {
    let mut scope = scope(db, query)?;
    scope.values.push(Value::Text(serde_json::to_string(planned)?));
    let mut statement = db.prepare(&format!(
        "SELECT t.item_id,t.per_million,
            (SELECT l.link FROM listed_abilities l WHERE l.package_id=t.package_id
                AND l.item_id=t.item_id AND l.ability={}),
            EXISTS(SELECT 1 FROM about a WHERE a.key='dot:'||t.item_id)
                OR EXISTS(SELECT 1 FROM materials m WHERE m.package_id=t.package_id AND m.item_id=t.item_id)
                OR t.item_id IN (SELECT value FROM json_each(?{})) AS near
         {} ORDER BY near DESC,t.per_million IS NULL,t.per_million DESC,t.links DESC,
            (t.ordinal*2654435761)%4294967296,t.ordinal LIMIT {COMPARED}",
        scope.ability,
        scope.values.len(),
        scope.from,
    ))?;
    let mut rows = statement.query(params_from_iter(&scope.values))?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let item_id: String = row.get(0)?;
        found.push(SyncWord {
            about: Dot::parse(&item_id)?,
            link: LinkEnd::parse(&row.get::<_, String>(2)?)?,
            per_million: row.get(1)?,
            is_near: row.get(3)?,
            seen: Vec::new(),
            item: ItemPracticeItem {
                package_id: query.package_id.clone(),
                package_revision: scope.revision.clone(),
                item_id,
                abilities: vec![query.ability.clone()],
                source: None,
 link: None,
},
        });
    }
    for word in found.iter_mut().filter(|word| word.is_near) {
        word.seen = seen(db, &word.item)?;
    }
    Ok(found)
}

fn seen(db: &Connection, item: &ItemPracticeItem) -> Result<Vec<Dot>, StorageError> {
    let mut saved = db.prepare_cached(
        "SELECT content->>'$.sense.dot' FROM materials WHERE package_id=?1 AND item_id=?2
            AND content->>'$.sense.dot' IS NOT NULL ORDER BY rowid DESC LIMIT 1",
    )?;
    let named = [&item.package_id, &item.item_id];
    let saved: Option<String> = saved.query_row(named, |row| row.get(0)).optional()?;
    if let Some(saved) = saved {
        return Ok(vec![Dot::parse(&saved)?]);
    }
    let mut met = db.prepare_cached(
        "SELECT thing.value->>'$.dots' FROM about a JOIN event e ON e.n=a.n
            JOIN json_each(e.body,'$.occ') thing WHERE a.key='dot:'||?1
            AND EXISTS(SELECT 1 FROM json_each(thing.value,'$.dots') dot WHERE dot.value=?1)
         ORDER BY a.n DESC LIMIT 1",
    )?;
    let met: Option<String> = met.query_row([&item.item_id], |row| row.get(0)).optional()?;
    Ok(met.map(|dots| serde_json::from_str(&dots)).transpose()?.unwrap_or_default())
}

/// Whether nothing is known about this link, as the scope demands it of the one in the list.
fn is_open(db: &Connection, names: &Names, link: &LinkEnd) -> Result<bool, StorageError> {
    let mut state = db.prepare_cached(
        "SELECT NOT EXISTS(SELECT 1 FROM state WHERE link=?1 AND (now<>'untracked' OR tested<>0))",
    )?;
    Ok(state.query_row([names.links.same(link).to_string()], |row| row.get(0))?)
}

/// Each of them may be asked, and once. Their order is not checked: what an answer is worth may
/// have changed since they were chosen.
pub(crate) fn validate(
    db: &Connection,
    names: &Names,
    query: &WordSyncQuery,
    items: &[ItemPracticeItem],
) -> Result<(), StorageError> {
    let mut scope = scope(db, query)?;
    let named: BTreeSet<&str> = items.iter().map(|item| item.item_id.as_str()).collect();
    let fits = |item: &ItemPracticeItem| {
        item.package_id == query.package_id
            && item.package_revision == scope.revision
            && item.abilities == [query.ability.as_str()]
            && item.source.is_none()
    };
    let is_allowed = (1..=query.limit as usize).contains(&items.len())
        && named.len() == items.len()
        && items.iter().all(fits);
    scope.values.push(Value::Text(serde_json::to_string(&named)?));
    let found: usize = db.query_row(
        &format!(
            "SELECT count(*) {} AND t.item_id IN (SELECT value FROM json_each(?{}))",
            scope.from,
            scope.values.len()
        ),
        params_from_iter(&scope.values),
        |row| row.get(0),
    )?;
    let mut is_allowed = is_allowed && found == items.len();
    for link in items.iter().filter_map(|item| item.link.as_ref()) {
        is_allowed = is_allowed && is_open(db, names, link)?;
    }
    if !is_allowed {
        return Err(StorageError::Invalid(
            "Unmeasured Word Sync scope changed; prepare it again".into(),
        ));
    }
    review_item_practice::validate(db, items, &[])
}

pub(crate) fn admit(
    db: &Connection,
    names: &Names,
    query: &WordSyncQuery,
    items: &[ItemPracticeItem],
    admissions: &[ReviewAdmission],
) -> Result<u32, StorageError> {
    validate(db, names, query, items)?;
    review_item_practice::admit(db, items, &[], admissions)
}

impl ProfileStore {
    /// The words that may be asked, the nearest first.
    pub fn word_sync_words(&self, query: &WordSyncQuery) -> Result<Vec<SyncWord>, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let planned = self.planned()?.into_iter();
        let planned = planned.filter(|plan| plan.package_id == query.package_id);
        let words = nearest(&tx, query, &planned.flat_map(|plan| plan.items).collect())?;
        tx.commit()?;
        Ok(words)
    }

    /// The words to begin with, each with the meaning it is asked for. What the learner has to do
    /// with stays before the rest.
    pub fn word_sync_candidates(
        &self,
        query: &WordSyncQuery,
        words: Vec<SyncWord>,
        worth: Worth<'_>,
    ) -> Result<Vec<ItemPracticeItem>, StorageError> {
        let mut open = Vec::with_capacity(words.len());
        for word in words {
            let other = word.item.link.as_ref();
            if other.map_or(Ok(true), |link| is_open(&self.connection, &self.names, link))? {
                open.push(word);
            }
        }
        let words = open;
        let worth = worth(&words).unwrap_or_else(|| vec![Some(0.0); words.len()]);
        let words = words.into_iter().zip(worth);
        let words = words.filter_map(|(word, worth)| Some((worth?, word)));
        let mut words: Vec<_> = words.collect();
        words.sort_by(|(a, one), (b, other)| {
            let near = other.is_near.cmp(&one.is_near);
            near.then_with(|| b.total_cmp(a))
        });
        let words = words.into_iter().take(query.limit as usize);
        Ok(words.map(|(_, word)| word.item).collect())
    }

    pub fn validate_word_sync(
        &self,
        query: &WordSyncQuery,
        items: &[ItemPracticeItem],
    ) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        validate(&tx, &self.names, query, items)?;
        tx.commit()?;
        Ok(())
    }
}
