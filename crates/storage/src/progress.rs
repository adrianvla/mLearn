use crate::{
    ProfileStore, StorageError, collection_selection::compile_selection,
    material_validation::bounded,
};
use mlearn_core::*;
use rusqlite::{Connection, Row, params_from_iter, types::Value};
use sha2::{Digest, Sha256};

const HISTORY: &str = "
 WITH events AS (
    SELECT sequence AS anchor,created_at AS at,0 AS days,id,package_id,revision,material,
           direction,contract,probe,purpose,conditions,outcomes,1 AS attempts
    FROM history_live WHERE active=1
    UNION ALL
    SELECT anchor,bucket*86400,days,NULL,package_id,revision,material,
           direction,contract,probe,purpose,conditions,outcomes,attempts FROM history_review
 )";

fn scope(
    db: &Connection,
    query: &ProgressQuery,
) -> Result<(String, Vec<Value>, String), StorageError> {
    let mut values = Vec::new();
    let mut predicate = String::from("1");
    let mut revision = None;
    if let Some(scope) = &query.scope {
        let (compiled, rev) = compile_selection(db, scope, None)?;
        let identity = match scope.surface {
            CollectionSurface::Knowledge => "o.value->>0",
            CollectionSurface::Material => "ev.material",
        };
        predicate = format!(
            "EXISTS(SELECT 1 {} AND {}=ev.package_id AND {}={identity})",
            compiled.membership, compiled.package, compiled.id
        );
        values = compiled.values;
        revision = rev;
    }
    if let Some(capability) = &query.capability {
        bounded(capability, 512)?;
        values.push(Value::Text(capability.clone()));
        predicate.push_str(&format!(" AND o.value->>1=?{}", values.len()));
    }
    let revisions: (i64, i64, i64, i64) = db.query_row(
        "SELECT (SELECT revision FROM knowledge_revision WHERE id=1),
         (SELECT revision FROM collection_revision WHERE id=1),
         (SELECT coalesce(max(id),0) FROM history_blocks),
         (SELECT count(*) FROM history_commands WHERE finished=1)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let identity = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            &query.scope,
            &query.capability,
            revision,
            revisions
        ))?)
    );
    Ok((predicate, values, identity))
}

type Outcome = (
    String,
    String,
    Option<u8>,
    Option<AttemptQuality>,
    ResponseMethod,
    u8,
    u8,
);

fn entry(row: &Row<'_>) -> Result<HistoryEntry, StorageError> {
    let material: String = row.get(6)?;
    let days: u32 = row.get(2)?;
    let outcomes: Vec<Outcome> = serde_json::from_str(&row.get::<_, String>(12)?)?;
    let observations = outcomes
        .into_iter()
        .map(
            |(target_id, capability, assessed, quality, method, easy, validated)| {
                ProgressObservation {
                    target_id,
                    capability,
                    assessed: assessed.map(|v| v != 0),
                    quality,
                    method,
                    easy: easy != 0,
                    validated: validated != 0,
                }
            },
        )
        .collect();
    let purpose = match row.get::<_, String>(10)?.as_str() {
        "continuous" | "finite" => ReviewPurpose::Review,
        "practice" | "target_practice" | "collection_practice" | "authored_practice" => {
            ReviewPurpose::Practice
        }
        "calibration" => ReviewPurpose::Calibration,
        "assessment" => ReviewPurpose::Assessment,
        _ => return Err(StorageError::Invalid("Unknown Review purpose".into())),
    };
    Ok(HistoryEntry {
        at: row.get(1)?,
        period: if days == 0 {
            HistoryPeriod::Detail {
                attempt_id: ReviewAttemptId(row.get(3)?),
            }
        } else {
            HistoryPeriod::Summary { days }
        },
        package_id: row.get(4)?,
        package_revision: row.get(5)?,
        material_id: (!material.is_empty()).then_some(MaterialId(material)),
        direction: serde_json::from_value(serde_json::Value::String(row.get(7)?))?,
        contract: row.get(8)?,
        probe: row.get(9)?,
        purpose,
        conditions: serde_json::from_str(&row.get::<_, String>(11)?)?,
        observations,
        attempts: row.get(13)?,
    })
}

impl ProfileStore {
    pub fn progress(&self, query: &ProgressQuery) -> Result<ProgressPage, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let (filter, mut values, identity) = scope(&tx, query)?;
        let (before, anchor) = if let Some(after) = &query.after {
            bounded(after, 256)?;
            let (token, at, seq): (String, i64, i64) = serde_json::from_str(after)?;
            if token != identity || seq <= 0 {
                return Err(StorageError::Conflict);
            }
            (at, seq)
        } else {
            (i64::MAX, i64::MAX)
        };
        // Expand only for attribution. Group back by physical answer (or its
        // compatible summary) before summing; two matched keys count once.
        let totals = format!(
            "{HISTORY}
          SELECT coalesce(sum(n),0),coalesce(sum(n*tested),0),coalesce(sum(n*correct),0) FROM (
            SELECT ev.attempts n,count(o.value->>2) tested,coalesce(sum(o.value->>2),0) correct
            FROM events ev LEFT JOIN json_each(ev.outcomes) o WHERE {filter} GROUP BY ev.anchor)"
        );
        let (attempts, assessed, fluent) =
            tx.query_row(&totals, params_from_iter(&values), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        values.push(Value::Integer(before));
        values.push(Value::Integer(anchor));
        // Select the page before expanding its rows. In particular, do not
        // sort a whole year of condition/observation documents for each page.
        let matching = if filter == "1" {
            String::from("1")
        } else {
            format!(
                "EXISTS(SELECT 1 FROM (SELECT 1) LEFT JOIN json_each(ev.outcomes) o WHERE {filter})"
            )
        };
        let sql = format!(
            "{HISTORY}, page AS MATERIALIZED (
             SELECT ev.* FROM events ev WHERE (ev.at,ev.anchor)<(?{},?{}) AND {matching}
             ORDER BY ev.at DESC,ev.anchor DESC LIMIT 17
          )
          SELECT ev.anchor,ev.at,ev.days,ev.id,ev.package_id,ev.revision,ev.material,
                 ev.direction,ev.contract,ev.probe,ev.purpose,ev.conditions,
                 json_group_array(json(o.value) ORDER BY o.key) FILTER(WHERE o.value IS NOT NULL),
                 ev.attempts
          FROM page ev LEFT JOIN json_each(ev.outcomes) o
          WHERE {filter} GROUP BY ev.anchor ORDER BY ev.at DESC,ev.anchor DESC",
            values.len() - 1,
            values.len()
        );
        let mut items = Vec::new();
        let mut next = None;
        let mut bytes = 0;
        let mut last = None;
        {
            let mut stmt = tx.prepare(&sql)?;
            let mut rows = stmt.query(params_from_iter(&values))?;
            while let Some(row) = rows.next()? {
                let value = entry(row)?;
                bytes += serde_json::to_vec(&value)?.len();
                if items.len() == 16 || bytes > 128 * 1024 {
                    if items.is_empty() {
                        return Err(StorageError::Invalid("Progress entry exceeds bound".into()));
                    }
                    next = last;
                    break;
                }
                last = Some(serde_json::to_string(&(
                    &identity,
                    value.at,
                    row.get::<_, i64>(0)?,
                ))?);
                items.push(value);
            }
        }
        tx.commit()?;
        Ok(ProgressPage {
            attempts,
            assessed,
            fluent,
            items,
            next,
        })
    }
}
