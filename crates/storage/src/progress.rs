//! Every answer given in mLearn, newest first, with totals for the same selection.
use crate::{
    ProfileStore, StorageError, collection_selection::compile_selection, events,
    material_validation::bounded,
};
use mlearn_core::*;
use rusqlite::{
    Connection, Row, params_from_iter,
    types::{Type, Value},
};
use sha2::{Digest, Sha256};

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
    let mut package = None;
    if let Some(scope) = &query.scope {
        let (compiled, rev) = compile_selection(db, scope, None)?;
        let (membership, id) = (compiled.membership, compiled.id);
        let whole =
            matches!(&scope.filter, CollectionFilter::All { filters } if filters.is_empty());
        revision = rev;
        match (scope.surface, &scope.package_id) {
            // A whole language: everything that was asked in it, also what no list names, such as
            // the second meaning of a word or the learner's own card.
            (CollectionSurface::Knowledge, Some(id)) if whole => package = Some(id.clone()),
            (CollectionSurface::Knowledge, _) => {
                values = compiled.values;
                parts.push(format!(
                    "EXISTS(SELECT 1 FROM collection_capabilities cap WHERE {}
                       AND EXISTS(SELECT 1 {membership} AND {}=cap.package_id AND {id}=cap.target_id))",
                    events::names_sql("cap.link", "res.link"),
                    compiled.package
                ));
            }
            (CollectionSurface::Material, _) => {
                values = compiled.values;
                parts.push(format!("EXISTS(SELECT 1 {membership} AND {id}=ans.item)"));
            }
        }
    }
    if package.is_some() || query.capability.is_some() {
        // Few links have many answers, and every answered link has one state.
        let mut about = Vec::new();
        for (column, value) in [("package", &package), ("id", &query.capability)] {
            if let Some(value) = value {
                bounded(value, 512)?;
                values.push(Value::Text(value.clone()));
                about.push(format!("ability.{column}=?{}", values.len()));
            }
        }
        parts.push(format!(
            "res.link IN (SELECT every.link FROM state every
               WHERE EXISTS(SELECT 1 {} WHERE {}))",
            events::abilities_sql("every.link"),
            about.join(" AND ")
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

fn environment(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<Environment>> {
    let saved = serde_json::from_value::<SavedEnvironment>(row.get::<_, String>(at)?.into());
    let refused =
        |error| rusqlite::Error::FromSqlConversionFailure(at, Type::Text, Box::new(error));
    Ok(saved.map_err(refused)?.known())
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
            "SELECT ans.id,ans.t,ans.environment,ans.item FROM answered ans
             WHERE (ans.t,ans.id)<(?{},?{}){matching} ORDER BY ans.t DESC,ans.id DESC LIMIT {}",
            at + 1,
            at + 2,
            PAGE + 1,
        ))?
        .query_map(params_from_iter(&values), |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                at: r.get(1)?,
                environment: environment(r, 2)?,
                material_id: r.get::<_, Option<String>>(3)?.map(MaterialId),
                observations: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let more = entries.len() > PAGE;
    entries.truncate(PAGE);
    let mut results = db.prepare(&format!(
        "SELECT res.got,(SELECT ability.label {} LIMIT 1)
         FROM answered ans JOIN result res ON res.id=ans.id
         WHERE ans.id=?{} AND {} ORDER BY res.link LIMIT 32",
        events::abilities_sql("res.link"),
        at + 1,
        filter.unwrap_or("1"),
    ))?;
    for entry in &mut entries {
        values.truncate(at);
        values.push(Value::Text(entry.id.clone()));
        let mut rows = results.query(params_from_iter(&values))?;
        while let Some(row) = rows.next()? {
            entry.observations.push(ProgressObservation {
                label: row.get(1)?,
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
            "SELECT count(DISTINCT ans.id),count(res.right),coalesce(sum(res.right),0),
                coalesce(sum(res.right=0 AND res.got IN ('shaky','part')),0)
             FROM answered ans LEFT JOIN result res ON res.id=ans.id WHERE {}",
            scope.filter.as_deref().unwrap_or("1"),
        );
        let (attempts, assessed, fluent, almost) =
            tx.query_row(&totals, params_from_iter(&scope.values), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
        let (items, more) = items(&tx, &scope, before)?;
        let next = items.last().filter(|_| more);
        let next = next.map(|last| serde_json::to_string(&(&scope.identity, last.at, &last.id)));
        Ok(ProgressPage {
            attempts,
            assessed,
            fluent,
            almost,
            next: next.transpose()?,
            items,
        })
    }
}
