//! Plan scopes: a learner's chosen subset of a package outcome, resolved against
//! the prepared catalog by stable group identities, and its passive coverage.
use crate::{
    ProfileStore, StorageError,
    events::{listed_state_sql, listed_tested_sql},
    material_validation::bounded,
};
use mlearn_core::{history::KnowledgeState, *};
use rusqlite::{Connection, OptionalExtension, params_from_iter, types::Value};

pub(crate) fn outcome(
    db: &Connection,
    package_id: &str,
    outcome_id: &str,
) -> Result<(String, CollectionDescription, OutcomeDefinition), StorageError> {
    bounded(package_id, 512)?;
    bounded(outcome_id, 512)?;
    let (revision, description, processed, total): (String, String, u32, u32) = db
        .query_row(
            "SELECT revision,description,processed,total FROM collection_catalogs WHERE package_id=?1",
            [package_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| StorageError::Invalid("Prepare this package's Knowledge catalog first".into()))?;
    if processed != total {
        return Err(StorageError::Invalid(
            "Knowledge catalog preparation is incomplete".into(),
        ));
    }
    let description: CollectionDescription = serde_json::from_str(&description)?;
    let outcome = description
        .outcomes
        .iter()
        .flatten()
        .find(|value| value.id == outcome_id)
        .cloned()
        .ok_or_else(|| StorageError::Invalid("This package does not define that outcome".into()))?;
    Ok((revision, description, outcome))
}

pub(crate) fn members(
    description: &CollectionDescription,
    group: &OutcomeGroup,
    values: &mut Vec<Value>,
) -> Result<String, GroupUnavailable> {
    match &group.member {
        OutcomeMember::Unsupplied { reason } => Err(GroupUnavailable::Unsupplied {
            reason: reason.clone(),
        }),
        OutcomeMember::Level { scale_id, level } => {
            if !description
                .levels
                .iter()
                .any(|value| &value.scale_id == scale_id && &value.level == level)
            {
                return Err(GroupUnavailable::NotInCatalog);
            }
            values.push(Value::Text(scale_id.clone()));
            values.push(Value::Text(level.clone()));
            Ok(format!(
                "SELECT target_id FROM collection_levels WHERE package_id=?1 AND scale_id=?{} AND level=?{}",
                values.len() - 1,
                values.len()
            ))
        }
        OutcomeMember::Scope { id } => {
            if !description.scopes.iter().any(|value| &value.id == id) {
                return Err(GroupUnavailable::NotInCatalog);
            }
            values.push(Value::Text(id.clone()));
            Ok(format!(
                "SELECT target_id FROM collection_scopes WHERE package_id=?1 AND scope_id=?{}",
                values.len()
            ))
        }
    }
}

fn count(db: &Connection, sql: &str, values: &[Value]) -> Result<u32, StorageError> {
    Ok(db.query_row(sql, params_from_iter(values), |row| row.get(0))?)
}

pub(crate) fn coverage(db: &Connection, goal: &PlanGoal) -> Result<ScopeCoverage, StorageError> {
    goal.validate().map_err(StorageError::Invalid)?;
    let (revision, description, outcome) = outcome(db, &goal.package_id, &goal.outcome_id)?;
    let mut values = vec![Value::Text(goal.package_id.clone())];
    let mut groups = Vec::new();
    let mut available = Vec::new();
    let mut limits = Vec::new();
    for id in &goal.groups {
        let group = outcome
            .groups
            .iter()
            .find(|value| &value.id == id)
            .ok_or_else(|| {
                StorageError::Invalid("A selected group is not part of this outcome".into())
            })?;
        match members(&description, group, &mut values) {
            Ok(sql) => available.push((group, sql)),
            Err(reason) => {
                limits.push(EvidenceLimit::UnavailableGroup {
                    group: group.id.clone(),
                    label: group.label.clone(),
                });
                groups.push((group, GroupAvailability::Unavailable { reason }));
            }
        }
    }
    let union = |selected: &[&(&OutcomeGroup, String)]| {
        selected
            .iter()
            .enumerate()
            .map(|(index, (_, sql))| format!("SELECT {index} AS g,target_id FROM ({sql})"))
            .collect::<Vec<_>>()
            .join(" UNION ALL ")
    };
    let all: Vec<_> = available.iter().collect();
    let mut group_coverage = Vec::new();
    let (mut distinct_targets, mut overlapping_targets) = (0, 0);
    if !all.is_empty() {
        let members = union(&all);
        for (index, (group, _)) in available.iter().enumerate() {
            let (targets, shared): (u32, u32) = db.query_row(
                &format!(
                    "WITH m AS ({members}) SELECT count(*),coalesce(sum(EXISTS(SELECT 1 FROM m o
                    WHERE o.target_id=m.target_id AND o.g<>m.g)),0) FROM m WHERE m.g={index}"
                ),
                params_from_iter(&values),
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            group_coverage.push(GroupCoverage {
                group: group.id.clone(),
                label: group.label.clone(),
                availability: GroupAvailability::Available,
                targets,
                shared,
            });
        }
        distinct_targets = count(
            db,
            &format!("WITH m AS ({members}) SELECT count(DISTINCT target_id) FROM m"),
            &values,
        )?;
        overlapping_targets = count(
            db,
            &format!(
                "WITH m AS ({members}) SELECT count(*) FROM
            (SELECT target_id FROM m GROUP BY target_id HAVING count(DISTINCT g)>1)"
            ),
            &values,
        )?;
    }
    for (group, availability) in groups {
        group_coverage.push(GroupCoverage {
            group: group.id.clone(),
            label: group.label.clone(),
            availability,
            targets: 0,
            shared: 0,
        });
    }
    let order = |id: &str| goal.groups.iter().position(|value| value == id);
    group_coverage.sort_by_key(|value| order(&value.group));
    let mut requirements = Vec::new();
    // Every selected (target, capability) key once, so limits never count a shared word twice.
    let mut keys = Vec::new();
    let mut key_values = values.clone();
    for requirement in &outcome.requirements {
        let selected: Vec<_> = available
            .iter()
            .filter(|(group, _)| requirement.groups.contains(&group.id))
            .collect();
        let unavailable_groups = requirement
            .groups
            .iter()
            .filter(|id| {
                goal.groups.contains(id) && !available.iter().any(|(group, _)| &group.id == *id)
            })
            .cloned()
            .collect();
        if selected.is_empty() && !requirement.groups.iter().any(|id| goal.groups.contains(id)) {
            continue;
        }
        let mut counts = CoverageCounts {
            known: 0,
            inferred_known: 0,
            inferred_unknown: 0,
            unknown: 0,
            untracked: 0,
        };
        if !selected.is_empty() {
            let mut scoped = values.clone();
            scoped.push(Value::Text(requirement.capability.clone()));
            let capability = format!("?{}", scoped.len());
            key_values.push(Value::Text(requirement.capability.clone()));
            keys.push(format!(
                "SELECT target_id,?{} AS capability FROM ({})",
                key_values.len(),
                union(&selected)
            ));
            let state = listed_state_sql("?1", "t.target_id", &capability);
            let mut statement = db.prepare(&format!(
                "WITH m AS ({}) SELECT {state},count(*) FROM (SELECT DISTINCT target_id FROM m) t
                 WHERE EXISTS(SELECT 1 FROM collection_capabilities c WHERE c.package_id=?1
                   AND c.target_id=t.target_id AND c.capability={capability}) GROUP BY 1",
                union(&selected)
            ))?;
            let rows = statement.query_map(params_from_iter(&scoped), |row| {
                Ok((
                    serde_json::Value::String(row.get(0)?),
                    row.get::<_, u32>(1)?,
                ))
            })?;
            for row in rows {
                let (state, total) = row?;
                match serde_json::from_value(state)? {
                    KnowledgeState::Known => counts.known += total,
                    KnowledgeState::Unknown => counts.unknown += total,
                    KnowledgeState::InferredKnown => counts.inferred_known += total,
                    KnowledgeState::InferredUnknown => counts.inferred_unknown += total,
                    KnowledgeState::Untracked => counts.untracked += total,
                }
            }
        }
        requirements.push(RequirementCoverage {
            requirement: requirement.id.clone(),
            label: requirement.label.clone(),
            capability: requirement.capability.clone(),
            counts,
            unavailable_groups,
        });
    }
    let (mut claimed, mut unmeasured) = (0, 0);
    if !keys.is_empty() {
        let state = listed_state_sql("?1", "k.target_id", "k.capability");
        let answer = listed_tested_sql("?1", "k.target_id", "k.capability");
        (claimed, unmeasured) = db.query_row(
            &format!(
                "SELECT coalesce(sum({state}<>'untracked'),0),count(*)
                 FROM (SELECT DISTINCT target_id,capability FROM ({})) k
                 WHERE EXISTS(SELECT 1 FROM collection_capabilities c WHERE c.package_id=?1
                   AND c.target_id=k.target_id AND c.capability=k.capability) AND {answer}=0",
                keys.join(" UNION ALL ")
            ),
            params_from_iter(&key_values),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
    }
    let mut assessments = Vec::new();
    for blueprint in &outcome.assessments {
        let unavailable =
            crate::assessment::unavailable(db, &description, &outcome, blueprint, goal)?;
        assessments.push(AssessmentAvailability {
            assessment: blueprint.id.clone(),
            label: blueprint.label.clone(),
            time_limit_seconds: blueprint.time_limit_seconds,
            grading: blueprint.grading,
            checked_options: blueprint.choice.as_ref().map(|choice| choice.options),
            items: blueprint.sections.iter().map(|section| section.items).sum(),
            unavailable,
        });
    }
    if outcome.provenance != OutcomeProvenance::AssessmentMapping {
        limits.insert(
            0,
            EvidenceLimit::NotOfficial {
                provenance: outcome.provenance,
            },
        );
    }
    if !outcome
        .assessments
        .iter()
        .flat_map(|value| &value.sections)
        .any(|section| section.minimum_correct.is_some())
    {
        limits.push(EvidenceLimit::NoSuccessCondition);
    }
    if claimed > 0 {
        limits.push(EvidenceLimit::ClaimsAreNotMeasurements { count: claimed });
    }
    if unmeasured > 0 {
        limits.push(EvidenceLimit::Unmeasured { count: unmeasured });
    }
    limits.push(EvidenceLimit::Package {
        text: outcome.limitations.clone(),
    });
    Ok(ScopeCoverage {
        package_id: goal.package_id.clone(),
        package_revision: revision,
        outcome_id: outcome.id,
        groups: group_coverage,
        distinct_targets,
        overlapping_targets,
        requirements,
        assessments,
        limits,
    })
}

impl ProfileStore {
    pub fn plan_coverage(&self, goal: &PlanGoal) -> Result<ScopeCoverage, StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let value = coverage(&tx, goal)?;
        tx.commit()?;
        Ok(value)
    }
}
