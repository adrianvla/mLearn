//! Fixed package assessments: a deterministic held-out-first draw, closed-book
//! admission through the shared learning session and its recorded pauses.
use crate::{ProfileStore, StorageError, knowledge, plan, review_target_practice};
use mlearn_core::*;
use rusqlite::{Connection, params, params_from_iter, types::Value};

struct Pool {
    from: String,
    values: Vec<Value>,
    capability: String,
}

fn pool(
    description: &CollectionDescription,
    outcome: &OutcomeDefinition,
    package_id: &str,
    section: &AssessmentSection,
) -> Result<Pool, String> {
    let group = outcome.groups.iter().find(|group| group.id == section.group).ok_or("Unknown group")?;
    let mut values = vec![Value::Text(package_id.into())];
    let members = plan::members(description, group, &mut values).map_err(|_| format!("{} is unavailable", group.label))?;
    values.push(Value::Text(section.capability.clone()));
    let capability = format!("?{}", values.len());
    Ok(Pool {
        from: format!(
            "FROM ({members}) m JOIN collection_targets t ON t.package_id=?1 AND t.target_id=m.target_id
             WHERE EXISTS(SELECT 1 FROM json_each(t.document,'$.calibrationCapabilities') f WHERE f.value={capability})
             AND NOT EXISTS(SELECT 1 FROM capture_exclusions e WHERE e.package_id=?1
               AND e.target_id=t.target_id AND e.excluded=1)"
        ),
        values,
        capability,
    })
}

fn pool_holds(db: &Connection, pool: &Pool, items: u32) -> Result<bool, StorageError> {
    let found: u32 = db.query_row(&format!("SELECT count(*) FROM (SELECT 1 {} LIMIT {items})", pool.from),
        params_from_iter(&pool.values), |row| row.get(0))?;
    Ok(found == items)
}

fn pool_size(db: &Connection, pool: &Pool) -> Result<u32, StorageError> {
    Ok(db.query_row(&format!("SELECT count(DISTINCT t.target_id) {}", pool.from), params_from_iter(&pool.values), |row| row.get(0))?)
}

pub(crate) fn unavailable(
    db: &Connection,
    description: &CollectionDescription,
    outcome: &OutcomeDefinition,
    blueprint: &AssessmentBlueprint,
    goal: &PlanGoal,
) -> Result<Option<String>, StorageError> {
    for section in &blueprint.sections {
        if !goal.groups.contains(&section.group) {
            return Ok(Some("Covers groups outside this scope".into()));
        }
        match pool(description, outcome, &goal.package_id, section) {
            Err(reason) => return Ok(Some(reason)),
            Ok(pool) if !pool_holds(db, &pool, section.items)? => {
                return Ok(Some(format!("{} has too few items", section.label)));
            }
            Ok(_) => {}
        }
    }
    Ok(None)
}

struct Drawn {
    outcome: OutcomeDefinition,
    sections: Vec<AssessmentDraw>,
    pools: Vec<u32>,
}

fn draw(db: &Connection, query: &AssessmentQuery) -> Result<Drawn, StorageError> {
    let (revision, description, outcome) = plan::outcome(db, &query.package_id, &query.outcome_id)?;
    let blueprint = outcome
        .assessment(&query.assessment_id)
        .ok_or_else(|| StorageError::Invalid("This outcome does not define that assessment".into()))?;
    let (mut sections, mut pools) = (Vec::new(), Vec::new());
    for section in &blueprint.sections {
        let pool = pool(&description, &outcome, &query.package_id, section).map_err(StorageError::Invalid)?;
        let size = pool_size(db, &pool)?;
        if size < section.items {
            return Err(StorageError::Invalid(format!("{} has too few items", section.label)));
        }
        // Items without any measurement come first, so repeated runs do not rehearse one sample.
        let assessed = knowledge::assessed_sql("?1", "t.target_id", &pool.capability);
        let mut statement = db.prepare(&format!(
            "SELECT DISTINCT t.target_id,({assessed}) IS NOT NULL AS measured {} ORDER BY measured,t.target_id LIMIT {}",
            pool.from, section.items
        ))?;
        let items = statement
            .query_map(params_from_iter(&pool.values), |row| row.get::<_, String>(0))?
            .map(|target_id| Ok(TargetPracticeItem {
                package_id: query.package_id.clone(),
                package_revision: revision.clone(),
                target_id: target_id?,
                capabilities: vec![section.capability.clone()],
                source: None,
            }))
            .collect::<Result<_, StorageError>>()?;
        sections.push(AssessmentDraw { section: section.id.clone(), items });
        pools.push(size);
    }
    let outcome = outcome.clone();
    Ok(Drawn { outcome, sections, pools })
}

pub(crate) fn admit(
    db: &Connection,
    query: &AssessmentQuery,
    sections: &[AssessmentDraw],
    admissions: &[ReviewAdmission],
) -> Result<u32, StorageError> {
    if draw(db, query)?.sections != sections {
        return Err(StorageError::Invalid("The assessment's items changed; prepare it again".into()));
    }
    let items = ReviewMode::assessment_items(sections);
    let count = review_target_practice::admit(db, &items, &[], admissions)?;
    if count as usize != items.len() {
        return Err(StorageError::Invalid("An assessment needs exactly one task per item".into()));
    }
    Ok(count)
}

pub(crate) fn start(db: &Connection, session: &ReviewSessionId, query: &AssessmentQuery, now: i64) -> Result<(), StorageError> {
    let drawn = draw(db, query)?;
    db.execute(
        "INSERT INTO assessment_runs(session_id,outcome,pools,started_at) VALUES(?1,?2,?3,?4)",
        params![session.0, serde_json::to_string(&drawn.outcome)?, serde_json::to_string(&drawn.pools)?, now],
    )?;
    Ok(())
}

pub(crate) fn pause(db: &Connection, session: &ReviewSessionId, now: i64) -> Result<(), StorageError> {
    db.execute(
        "INSERT INTO assessment_pauses(session_id,paused_at) SELECT ?1,?2 WHERE NOT EXISTS(
            SELECT 1 FROM assessment_pauses WHERE session_id=?1 AND resumed_at IS NULL)
            AND NOT EXISTS(SELECT 1 FROM assessment_pauses WHERE session_id=?1 AND paused_at=?2)",
        params![session.0, now],
    )?;
    Ok(())
}

pub(crate) fn resume(db: &Connection, session: &ReviewSessionId, now: i64) -> Result<(), StorageError> {
    db.execute(
        "UPDATE assessment_pauses SET resumed_at=max(?2,paused_at) WHERE session_id=?1 AND resumed_at IS NULL",
        params![session.0, now],
    )?;
    Ok(())
}

impl ProfileStore {
    pub fn prepare_assessment(&self, query: &AssessmentQuery) -> Result<Vec<AssessmentDraw>, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let drawn = draw(&tx, query)?;
        tx.commit()?;
        Ok(drawn.sections)
    }

    pub fn validate_assessment(&self, query: &AssessmentQuery, sections: &[AssessmentDraw]) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        if draw(&tx, query)?.sections != sections {
            return Err(StorageError::Invalid("The assessment's items changed; prepare it again".into()));
        }
        review_target_practice::validate(&tx, &ReviewMode::assessment_items(sections), &[])?;
        tx.commit()?;
        Ok(())
    }
}
