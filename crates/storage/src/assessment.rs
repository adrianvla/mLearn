//! Fixed package assessments: a deterministic held-out-first draw, closed-book
//! admission through the shared learning session and its recorded pauses.
use crate::{ProfileStore, StorageError, events::listed_tested_sql, plan, review_target_practice};
use mlearn_core::*;
use rusqlite::{Connection, params, params_from_iter, types::Value};
use std::collections::BTreeSet;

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
    let group = outcome
        .groups
        .iter()
        .find(|group| group.id == section.group)
        .ok_or("Unknown group")?;
    let mut values = vec![Value::Text(package_id.into())];
    let members = plan::members(description, group, &mut values)
        .map_err(|_| format!("{} is unavailable", group.label))?;
    values.push(Value::Text(section.capability.clone()));
    let capability = format!("?{}", values.len());
    Ok(Pool {
        from: format!(
            "FROM ({members}) m JOIN collection_targets t ON t.package_id=?1 AND t.target_id=m.target_id
             WHERE EXISTS(SELECT 1 FROM collection_capabilities f WHERE f.package_id=?1
               AND f.target_id=t.target_id AND f.capability={capability})
             AND NOT EXISTS(SELECT 1 FROM capture_exclusions e WHERE e.package_id=?1
               AND e.target_id=t.target_id AND e.excluded=1)"
        ),
        values,
        capability,
    })
}

fn count(db: &Connection, sql: &str, values: &[Value]) -> Result<u32, StorageError> {
    Ok(db.query_row(sql, params_from_iter(values), |row| row.get(0))?)
}

fn pool_holds(db: &Connection, pool: &Pool, items: u32) -> Result<bool, StorageError> {
    Ok(count(
        db,
        &format!(
            "SELECT count(*) FROM (SELECT 1 {} LIMIT {items})",
            pool.from
        ),
        &pool.values,
    )? == items)
}

fn pool_size(db: &Connection, pool: &Pool) -> Result<u32, StorageError> {
    count(
        db,
        &format!("SELECT count(DISTINCT t.target_id) {}", pool.from),
        &pool.values,
    )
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

// The package chooses which of these neutral summary fields a choice shows, so an
// alternative must differ from the answer and from the others in both.
const ANSWER: &str = "json_extract(t.document,'$.summary.summary')";
const FORM: &str = "json_extract(t.document,'$.summary.headword')";

/// Alternatives for each item from its own section list, in seeded order.
fn choices(
    db: &Connection,
    pool: &Pool,
    items: &[TargetPracticeItem],
    options: u32,
    seed: u32,
) -> Result<Vec<ChoiceRequest>, StorageError> {
    let candidates = db
        .prepare(&format!("SELECT DISTINCT t.target_id,{ANSWER},{FORM} {} AND {ANSWER} IS NOT NULL AND {FORM} IS NOT NULL
            ORDER BY t.target_id LIMIT 65536", pool.from))?
        .query_map(params_from_iter(&pool.values), |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let wanted = options as usize - 1;
    items
        .iter()
        .map(|item| {
            let (_, answer, form) = candidates
                .iter()
                .find(|(id, ..)| *id == item.target_id)
                .ok_or_else(changed)?;
            let (mut answers, mut forms) = (BTreeSet::from([answer]), BTreeSet::from([form]));
            let mut distractors = Vec::with_capacity(wanted);
            let size = candidates.len() as u64;
            for step in 0..size.min(64 * u64::from(options)) {
                if distractors.len() == wanted {
                    break;
                }
                let (id, answer, form) =
                    &candidates[(choice_mix(seed, &item.target_id, step) % size) as usize];
                if *id != item.target_id && !answers.contains(answer) && !forms.contains(form) {
                    answers.insert(answer);
                    forms.insert(form);
                    distractors.push(id.clone());
                }
            }
            if distractors.len() != wanted {
                return Err(StorageError::Invalid(
                    "Too few distinct answers for a checked choice".into(),
                ));
            }
            Ok(ChoiceRequest { seed, distractors })
        })
        .collect()
}

fn draw(db: &Connection, query: &AssessmentQuery) -> Result<Vec<AssessmentDraw>, StorageError> {
    let (revision, description, outcome) = plan::outcome(db, &query.package_id, &query.outcome_id)?;
    let blueprint = outcome.assessment(&query.assessment_id).ok_or_else(|| {
        StorageError::Invalid("This outcome does not define that assessment".into())
    })?;
    let choice = match (query.checked, &blueprint.choice) {
        (false, _) => None,
        (true, Some(choice)) => Some(choice.options),
        (true, None) => {
            return Err(StorageError::Invalid(
                "This assessment has no checked form".into(),
            ));
        }
    };
    // One seed per attempt: the next run's ordinal, fixed until that run starts.
    let seed: u32 = db.query_row("SELECT count(*)+1 FROM assessment_runs", [], |row| {
        row.get(0)
    })?;
    let answered = if choice.is_some() {
        format!(" AND {ANSWER} IS NOT NULL AND {FORM} IS NOT NULL")
    } else {
        String::new()
    };
    let mut sections = Vec::new();
    for section in &blueprint.sections {
        let pool = pool(&description, &outcome, &query.package_id, section)
            .map_err(StorageError::Invalid)?;
        if !pool_holds(db, &pool, section.items)? {
            return Err(StorageError::Invalid(format!(
                "{} has too few items",
                section.label
            )));
        }
        // Items without any measurement come first, so repeated runs do not rehearse one sample.
        let assessed = listed_tested_sql("?1", "t.target_id", &pool.capability);
        let mut statement = db.prepare(&format!(
            "SELECT DISTINCT t.target_id,{assessed} AS measured {}{answered} ORDER BY measured,t.target_id LIMIT {}",
            pool.from, section.items
        ))?;
        let items = statement
            .query_map(params_from_iter(&pool.values), |row| {
                row.get::<_, String>(0)
            })?
            .map(|target_id| {
                Ok(TargetPracticeItem {
                    package_id: query.package_id.clone(),
                    package_revision: revision.clone(),
                    target_id: target_id?,
                    capabilities: vec![section.capability.clone()],
                    source: None,
                })
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        let choices = match choice {
            Some(options) => choices(db, &pool, &items, options, seed)?,
            None => Vec::new(),
        };
        sections.push(AssessmentDraw {
            section: section.id.clone(),
            items,
            choices,
        });
    }
    Ok(sections)
}

fn changed() -> StorageError {
    StorageError::Invalid("The assessment's items changed; prepare it again".into())
}

/// The sections match the blueprint and every item is still in its section's pool.
/// Cheap early check; only admission redraws to enforce the held-out-first order.
fn held(
    db: &Connection,
    query: &AssessmentQuery,
    sections: &[AssessmentDraw],
) -> Result<(OutcomeDefinition, Vec<Pool>), StorageError> {
    let (_, description, outcome) = plan::outcome(db, &query.package_id, &query.outcome_id)?;
    let blueprint = outcome.assessment(&query.assessment_id).ok_or_else(|| {
        StorageError::Invalid("This outcome does not define that assessment".into())
    })?;
    if blueprint.sections.len() != sections.len() {
        return Err(changed());
    }
    let (mut seen, mut pools) = (BTreeSet::new(), Vec::new());
    for (section, drawn) in blueprint.sections.iter().zip(sections) {
        let pool = pool(&description, &outcome, &query.package_id, section)
            .map_err(StorageError::Invalid)?;
        let mut values = pool.values.clone();
        for item in &drawn.items {
            if item.package_id != query.package_id
                || item.capabilities != [section.capability.clone()]
                || !seen.insert(item.target_id.as_str())
            {
                return Err(changed());
            }
            values.push(Value::Text(item.target_id.clone()));
        }
        let listed = (pool.values.len() + 1..=values.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(",");
        let choices = if query.checked { drawn.items.len() } else { 0 };
        if drawn.section != section.id
            || drawn.items.len() != section.items as usize
            || drawn.choices.len() != choices
            || count(
                db,
                &format!(
                    "SELECT count(DISTINCT t.target_id) {} AND t.target_id IN ({listed})",
                    pool.from
                ),
                &values,
            )? != section.items
        {
            return Err(changed());
        }
        pools.push(pool);
    }
    let outcome = outcome.clone();
    Ok((outcome, pools))
}

pub(crate) fn admit(
    db: &Connection,
    query: &AssessmentQuery,
    sections: &[AssessmentDraw],
    admissions: &[ReviewAdmission],
) -> Result<u32, StorageError> {
    // Authoritative: a stale draw would let a learner rehearse items already measured.
    if draw(db, query)? != sections {
        return Err(changed());
    }
    let items = ReviewMode::assessment_items(sections);
    let count = review_target_practice::admit(db, &items, &[], admissions)?;
    if count as usize != items.len() {
        return Err(StorageError::Invalid(
            "An assessment needs exactly one task per item".into(),
        ));
    }
    Ok(count)
}

/// Records the run after `admit` accepted these sections in the same transaction.
pub(crate) fn start(
    db: &Connection,
    session: &ReviewSessionId,
    query: &AssessmentQuery,
    sections: &[AssessmentDraw],
    now: i64,
    received: bool,
) -> Result<(), StorageError> {
    let (outcome, pools) = if received {
        let (_, description, outcome) = plan::outcome(db, &query.package_id, &query.outcome_id)?;
        let blueprint = outcome
            .assessment(&query.assessment_id)
            .ok_or_else(changed)?;
        let pools = blueprint
            .sections
            .iter()
            .map(|section| {
                pool(&description, &outcome, &query.package_id, section)
                    .map_err(StorageError::Invalid)
            })
            .collect::<Result<Vec<_>, _>>()?;
        (outcome, pools)
    } else {
        held(db, query, sections)?
    };
    let pools = pools
        .iter()
        .map(|pool| pool_size(db, pool))
        .collect::<Result<Vec<_>, _>>()?;
    db.execute(
        "INSERT INTO assessment_runs(session_id,outcome,pools,started_at) VALUES(?1,?2,?3,?4)",
        params![
            session.0,
            serde_json::to_string(&outcome)?,
            serde_json::to_string(&pools)?,
            now
        ],
    )?;
    Ok(())
}

pub(crate) fn pause(
    db: &Connection,
    session: &ReviewSessionId,
    now: i64,
) -> Result<(), StorageError> {
    db.execute(
        "INSERT INTO assessment_pauses(session_id,paused_at) SELECT ?1,?2 WHERE NOT EXISTS(
            SELECT 1 FROM assessment_pauses WHERE session_id=?1 AND resumed_at IS NULL)
            AND NOT EXISTS(SELECT 1 FROM assessment_pauses WHERE session_id=?1 AND paused_at=?2)",
        params![session.0, now],
    )?;
    Ok(())
}

pub(crate) fn resume(
    db: &Connection,
    session: &ReviewSessionId,
    now: i64,
) -> Result<(), StorageError> {
    db.execute(
        "UPDATE assessment_pauses SET resumed_at=max(?2,paused_at) WHERE session_id=?1 AND resumed_at IS NULL",
        params![session.0, now],
    )?;
    Ok(())
}

impl ProfileStore {
    pub fn prepare_assessment(
        &self,
        query: &AssessmentQuery,
    ) -> Result<Vec<AssessmentDraw>, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let sections = draw(&tx, query)?;
        tx.commit()?;
        Ok(sections)
    }

    pub fn validate_assessment(
        &self,
        query: &AssessmentQuery,
        sections: &[AssessmentDraw],
    ) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        held(&tx, query, sections)?;
        review_target_practice::validate(&tx, &ReviewMode::assessment_items(sections), &[])?;
        tx.commit()?;
        Ok(())
    }
}
