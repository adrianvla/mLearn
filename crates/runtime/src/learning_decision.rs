//! On-demand next-action projection. Never runs a guest or starts/adapts work.
use crate::{
    Runtime,
    execution::Failure,
    review::{now, storage_failure},
};
use mlearn_core::*;
use std::{collections::BTreeSet, path::Path};

impl Runtime {
    pub(super) fn learning_decision(
        &self,
        package_id: &str,
        outcome_id: Option<&str>,
    ) -> Result<Response, Failure> {
        if package_id.is_empty()
            || package_id.len() > 512
            || outcome_id.is_some_and(|id| id.len() > 512)
        {
            return Err(Failure::Protocol(
                "invalid_plan",
                "Invalid decision scope".into(),
            ));
        }
        let at = now()?;
        let goal = self
            .store
            .plan_goals()
            .map_err(storage_failure)?
            .into_iter()
            .find(|goal| {
                goal.package_id == package_id && Some(goal.outcome_id.as_str()) == outcome_id
            });
        let resume = self
            .store
            .decision_protected_session()
            .map_err(storage_failure)?;
        let mut options = Vec::new();
        if let Some(session_id) = resume.clone() {
            options.push(LearningOption::context(LearningAction::Resume {
                session_id,
            }));
        }
        options.extend(self.immersion_options(package_id)?);
        options.push(LearningOption::context(LearningAction::Defer));
        let package = self.installed.get(package_id);
        let supports =
            |id| package.is_some_and(|p| p.manifest.capabilities.iter().any(|cap| cap == id));
        let learning_available = supports("ask");
        let mut goal_label = None;
        if let Some(package) = package {
            let revision = package.revision()?;
            let ready = self
                .store
                .decision_catalog_ready(package_id, &revision)
                .map_err(storage_failure)?;
            let description = if ready {
                self.store
                    .collection_description(package_id)
                    .map_err(storage_failure)?
            } else {
                None
            };
            let outcome = goal.as_ref().and_then(|goal| {
                description
                    .as_ref()?
                    .outcomes
                    .as_ref()?
                    .iter()
                    .find(|outcome| outcome.id == goal.outcome_id)
            });
            goal_label = outcome.map(|value| value.label.clone());
            // No substitution when a saved scope can no longer be resolved.
            if resume.is_none() && learning_available && (goal.is_none() || outcome.is_some()) {
                options.extend(self.study_options(StudyScope {
                    package_id,
                    revision: &revision,
                    at,
                    goal: goal.as_ref(),
                })?);
                if let (Some(catalog), Some(outcome), Some(goal)) =
                    (description.as_ref(), outcome, goal.as_ref())
                    && let Some(probe) = self.diagnostic_option(catalog, outcome, goal)?
                {
                    options.push(probe);
                }
            }
        }
        let deadline = goal.as_ref().and_then(|goal| goal.deadline.clone());
        let close = deadline
            .as_ref()
            .map(|day| self.store.decision_deadline_close(day, at))
            .transpose()
            .map_err(storage_failure)?
            .unwrap_or(false);
        let mut decision = LearningDecision {
            predictor_version: PREDICTOR_VERSION,
            policy_version: DECISION_VERSION,
            selected: 0,
            options,
            goal_label,
            daily_minutes: goal.and_then(|goal| goal.daily_minutes),
            deadline,
            learning_available,
        };
        decision.select(close);
        Ok(Response::LearningDecision { decision })
    }

    fn immersion_options(&self, package: &str) -> Result<Vec<LearningOption>, Failure> {
        let document = self
            .store
            .recent_documents()
            .map_err(storage_failure)?
            .into_iter()
            .find(|source| {
                source.package_id == package && Path::new(&source.document_path).exists()
            });
        let video = self
            .store
            .recents()
            .map_err(storage_failure)?
            .into_iter()
            .find(|source| {
                source.package_id == package
                    && Path::new(&source.media_path).is_file()
                    && (source.duration_ms == 0 || source.position_ms < source.duration_ms)
            });
        let conversation = self
            .store
            .recent_conversation_for_language(package)
            .map_err(storage_failure)?;
        Ok(document
            .into_iter()
            .map(|source| {
                LearningOption::context(LearningAction::Read {
                    source_id: source.id,
                    title: source.title,
                })
            })
            .chain(video.into_iter().map(|source| {
                LearningOption::context(LearningAction::Watch {
                    source_id: source.id,
                    title: source.title,
                })
            }))
            .chain(conversation.into_iter().map(|chat| {
                LearningOption::context(LearningAction::Conversation {
                    conversation_id: chat.id,
                    title: chat.title,
                })
            }))
            .collect())
    }

    fn study_options(&self, scope: StudyScope<'_>) -> Result<Vec<LearningOption>, Failure> {
        let mut seen = BTreeSet::new();
        let mut teaching: Option<LearningOption> = None;
        let mut maintenance: Option<LearningOption> = None;
        for admission in self
            .store
            .recent_prediction_admissions(scope.package_id, scope.revision)
            .map_err(storage_failure)?
        {
            if admission.probe.required_media.is_some() || !seen.insert(admission.work_id.0.clone())
            {
                continue;
            }
            let material = match &admission.subject {
                ReviewSubject::Material {
                    material_id,
                    material_revision,
                } if admission.task.is_none() => {
                    let Some(material) = self
                        .store
                        .decision_material(material_id, *material_revision)
                        .map_err(storage_failure)?
                    else {
                        continue;
                    };
                    if material
                        .media
                        .iter()
                        .any(|media| media.kind == MaterialMediaKind::Audio)
                    {
                        continue;
                    }
                    if scope.goal.is_some()
                        && admission
                            .probe
                            .targets
                            .iter()
                            .any(|target| admission.listed_key(target).is_none())
                    {
                        continue;
                    }
                    Some(material)
                }
                ReviewSubject::Target { .. } => None,
                ReviewSubject::Material { .. } => continue,
            };
            for target in &admission.probe.targets {
                let Some(key) = &admission.listed_key(target) else {
                    continue;
                };
                if let Some(goal) = scope.goal
                    && !self
                        .store
                        .decision_scope_contains(goal, key)
                        .map_err(storage_failure)?
                {
                    continue;
                }
                let Some(prediction) = self
                    .store
                    .prediction(&target.link, scope.at)
                    .map_err(storage_failure)?
                else {
                    continue;
                };
                let due = self
                    .store
                    .decision_due(&admission, scope.at)
                    .map_err(storage_failure)?;
                let (mode, title) = match &material {
                    Some(material) if scope.goal.is_none() => (
                        ReviewMode::Practice {
                            items: vec![PracticeItem {
                                material_id: material.id.clone(),
                                source: None,
                            }],
                        },
                        material.content.phrase.chars().take(160).collect(),
                    ),
                    // With a saved scope launch only the measured capability, never an
                    // authored card that can widen the probe to out-of-scope siblings.
                    _ => {
                        let eligible = self
                            .store
                            .capture_eligibility(&[MaterialTarget {
                                package_id: key.package_id.clone(),
                                target_id: key.target_id.clone(),
                            }])
                            .map_err(storage_failure)?;
                        if matches!(
                            eligible.first().map(|row| &row.availability),
                            Some(
                                CaptureAvailability::Excluded
                                    | CaptureAvailability::Existing { excluded: true, .. }
                            )
                        ) {
                            continue;
                        }
                        if material.is_some() {
                            continue;
                        }
                        (
                            ReviewMode::TargetPractice {
                                items: vec![TargetPracticeItem {
                                    package_id: key.package_id.clone(),
                                    package_revision: scope.revision.into(),
                                    target_id: key.target_id.clone(),
                                    capabilities: vec![key.capability.clone()],
                                    source: None,
                                }],
                                assistance: None,
                            },
                            target.label.clone(),
                        )
                    }
                };
                // Conservative scenario gains; uncertainty is not mistaken for a gap.
                let (action, value, best) = if prediction.upper < 0.57 {
                    (
                        LearningAction::Teach { mode, title },
                        (0.65 - prediction.upper) * 0.42,
                        &mut teaching,
                    )
                } else {
                    let effect = if due { 0.25 } else { 0.07 };
                    (
                        LearningAction::Maintain { mode, title },
                        (1.0 - prediction.chance) * effect,
                        &mut maintenance,
                    )
                };
                if best
                    .as_ref()
                    .is_none_or(|old| old.instruction_value < value)
                {
                    *best = Some(LearningOption {
                        action,
                        effort_seconds: 45,
                        interruption_seconds: 30,
                        instruction_value: value,
                        information_value: 0.0,
                        prediction: Some(prediction),
                        direction: Some(admission.probe.direction),
                        capability_label: Some(target.label.clone()),
                    });
                }
            }
        }
        Ok(teaching.into_iter().chain(maintenance).collect())
    }

    fn diagnostic_option(
        &self,
        catalog: &CollectionDescription,
        outcome: &OutcomeDefinition,
        goal: &PlanGoal,
    ) -> Result<Option<LearningOption>, Failure> {
        for requirement in &outcome.requirements {
            if !catalog
                .calibration_capabilities
                .as_ref()
                .is_some_and(|values| values.contains(&requirement.capability))
            {
                continue;
            }
            for group in outcome.groups.iter().filter(|group| {
                goal.groups.contains(&group.id) && requirement.groups.contains(&group.id)
            }) {
                let filter = match &group.member {
                    OutcomeMember::Scope { id }
                        if catalog.scopes.iter().any(|scope| &scope.id == id) =>
                    {
                        CollectionFilter::Scope { id: id.clone() }
                    }
                    OutcomeMember::Level { scale_id, level }
                        if catalog
                            .levels
                            .iter()
                            .any(|row| &row.scale_id == scale_id && &row.level == level) =>
                    {
                        CollectionFilter::Level {
                            scale_id: scale_id.clone(),
                            level: level.clone(),
                        }
                    }
                    OutcomeMember::Unsupplied { .. }
                    | OutcomeMember::Scope { .. }
                    | OutcomeMember::Level { .. } => continue,
                };
                let query = CalibrationQuery {
                    package_id: goal.package_id.clone(),
                    capability: requirement.capability.clone(),
                    filter,
                    limit: 1,
                };
                if !self
                    .store
                    .calibration_candidates(&query)
                    .map_err(storage_failure)?
                    .is_empty()
                {
                    return Ok(Some(LearningOption {
                        effort_seconds: 30,
                        interruption_seconds: 20,
                        information_value: diagnostic_value(),
                        capability_label: Some(requirement.label.clone()),
                        ..LearningOption::context(LearningAction::Diagnose { query })
                    }));
                }
            }
        }
        Ok(None)
    }
}

struct StudyScope<'a> {
    package_id: &'a str,
    revision: &'a str,
    at: i64,
    goal: Option<&'a PlanGoal>,
}
