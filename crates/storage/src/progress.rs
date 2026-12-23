//! Every answer given in mLearn, newest first, with totals for the same selection.
use crate::{
    ProfileStore, StorageError, collection_selection::compile_selection, events,
    material_validation::bounded,
};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params_from_iter, types::Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const PAGE: usize = 16;

/// Which results count, in SQL over an answer `ans` and one of its results `res`.
struct Scope {
    filter: Option<String>,
    values: Vec<Value>,
    identity: String,
}

fn scope(db: &Connection, query: &ProgressQuery) -> Result<Scope, StorageError> {
    let mut values = Vec::new();
    let mut revision = None;
    let mut parts = Vec::new();
    let mut ability = events::names_sql("cap.link", "res.link");
    if let Some(scope) = &query.scope {
        let (compiled, rev) = compile_selection(db, scope, None)?;
        let (membership, id) = (compiled.membership, compiled.id);
        match scope.surface {
            CollectionSurface::Knowledge => ability.push_str(&format!(
                " AND EXISTS(SELECT 1 {membership} AND {}=cap.package_id AND {id}=cap.target_id)",
                compiled.package
            )),
            CollectionSurface::Material => {
                parts.push(format!("EXISTS(SELECT 1 {membership} AND {id}=ans.item)"));
            }
        }
        values = compiled.values;
        revision = rev;
    }
    if let Some(capability) = &query.capability {
        bounded(capability, 512)?;
        values.push(Value::Text(capability.clone()));
        ability.push_str(&format!(" AND cap.capability=?{}", values.len()));
    }
    let by_target = |scope: &CollectionQuery| scope.surface == CollectionSurface::Knowledge;
    if query.capability.is_some() || query.scope.as_ref().is_some_and(by_target) {
        parts.push(format!(
            "EXISTS(SELECT 1 FROM collection_capabilities cap WHERE {ability})"
        ));
    }
    let collection: i64 = db.query_row(
        "SELECT revision FROM collection_revision WHERE id=1",
        [],
        |r| r.get(0),
    )?;
    let identity = Sha256::digest(serde_json::to_vec(&(
        &query.scope,
        &query.capability,
        revision,
        events::revision(db)?,
        collection,
    ))?);
    Ok(Scope {
        filter: (!parts.is_empty()).then(|| parts.join(" AND ")),
        values,
        identity: format!("{identity:x}"),
    })
}

/// The package's own name for an ability.
fn label(
    db: &Connection,
    known: &mut BTreeMap<(String, String), Option<String>>,
    ability: (String, String),
) -> Result<Option<String>, StorageError> {
    if let Some(label) = known.get(&ability) {
        return Ok(label.clone());
    }
    let label = db
        .query_row(
            "SELECT a.value->>'$.label' FROM collection_catalogs c,json_each(c.description,'$.capabilities') a
             WHERE c.package_id=?1 AND a.value->>'$.id'=?2",
            [&ability.0, &ability.1],
            |r| r.get(0),
        )
        .optional()?;
    known.insert(ability, label.clone());
    Ok(label)
}

fn items(
    db: &Connection,
    scope: &Scope,
    (t, id): (i64, String),
) -> Result<(Vec<HistoryEntry>, bool), StorageError> {
    let filter = scope.filter.as_deref();
    let matching = filter.map_or_else(String::new, |filter| {
        format!(" AND EXISTS(SELECT 1 FROM result res WHERE res.id=ans.id AND {filter})")
    });
    let at = scope.values.len();
    let mut values = scope.values.clone();
    values.extend([Value::Integer(t), Value::Text(id)]);
    let mut entries = db
        .prepare(&format!(
            "SELECT ans.id,ans.t,ans.place,ans.item FROM answered ans
             WHERE (ans.t,ans.id)<(?{},?{}){matching} ORDER BY ans.t DESC,ans.id DESC LIMIT {}",
            at + 1,
            at + 2,
            PAGE + 1,
        ))?
        .query_map(params_from_iter(&values), |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                at: r.get(1)?,
                place: r.get(2)?,
                material_id: r.get::<_, Option<String>>(3)?.map(MaterialId),
                observations: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let more = entries.len() > PAGE;
    entries.truncate(PAGE);
    let mut results = db.prepare(&format!(
        "SELECT res.got,(SELECT json_array(cap.package_id,cap.capability)
            FROM collection_capabilities cap WHERE {} LIMIT 1)
         FROM answered ans JOIN result res ON res.id=ans.id
         WHERE ans.id=?{} AND {} ORDER BY res.link LIMIT 32",
        events::names_sql("cap.link", "res.link"),
        at + 1,
        filter.unwrap_or("1"),
    ))?;
    let mut labels = BTreeMap::new();
    for entry in &mut entries {
        values.truncate(at);
        values.push(Value::Text(entry.id.clone()));
        let mut rows = results.query(params_from_iter(&values))?;
        while let Some(row) = rows.next()? {
            let ability: Option<String> = row.get(1)?;
            let ability = ability
                .map(|json| serde_json::from_str(&json))
                .transpose()?;
            entry.observations.push(ProgressObservation {
                label: match ability {
                    Some(ability) => label(db, &mut labels, ability)?,
                    None => None,
                },
                got: serde_json::from_value(serde_json::Value::String(row.get(0)?))?,
            });
        }
    }
    Ok((entries, more))
}

impl ProfileStore {
    pub fn progress(&self, query: &ProgressQuery) -> Result<ProgressPage, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let scope = scope(&tx, query)?;
        let before = match &query.after {
            None => (i64::MAX, String::new()),
            Some(after) => {
                bounded(after, 256)?;
                let (identity, t, id): (String, i64, String) = serde_json::from_str(after)?;
                if identity != scope.identity {
                    return Err(StorageError::Conflict);
                }
                (t, id)
            }
        };
        // An answer that tested two matching links counts once.
        let totals = format!(
            "SELECT count(DISTINCT ans.id),count(res.right),coalesce(sum(res.right),0)
             FROM answered ans LEFT JOIN result res ON res.id=ans.id WHERE {}",
            scope.filter.as_deref().unwrap_or("1"),
        );
        let (attempts, assessed, fluent) =
            tx.query_row(&totals, params_from_iter(&scope.values), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        let (items, more) = items(&tx, &scope, before)?;
        let next = items.last().filter(|_| more);
        let next = next.map(|last| serde_json::to_string(&(&scope.identity, last.at, &last.id)));
        Ok(ProgressPage {
            attempts,
            assessed,
            fluent,
            next: next.transpose()?,
            items,
        })
    }
}
