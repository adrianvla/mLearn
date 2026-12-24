//! Canonical tasks use the same admitted Review work without creating Materials.
use super::*;
use mlearn_core::{ChoiceRequest, ReviewAssistance, TargetPracticeItem};

impl Runtime {
    pub(crate) fn validate_target_practice(
        &self,
        items: &[TargetPracticeItem],
        assistance: &[ReviewAssistance],
    ) -> Result<(), Failure> {
        self.store
            .review_practice_targets(items, assistance)
            .map_err(storage_failure)?;
        for item in items {
            if let Some(anchor) = &item.source {
                self.validate_capture_source(anchor)?;
                if anchor.package_id != item.package_id {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Practice source belongs to another package".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl ReviewWork {
    pub(super) fn run_target_practice(
        &self,
        store: &ProfileStore,
        items: &[TargetPracticeItem],
        assistance: &[ReviewAssistance],
        choices: &[ChoiceRequest],
    ) -> Result<Vec<ReviewAdmission>, Failure> {
        store
            .review_practice_targets(items, assistance)
            .map_err(storage_failure)?;
        let mut admissions = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let package = self.packages.get(&item.package_id).ok_or_else(|| {
                Failure::Operation(format!(
                    "Practice language package {} is unavailable",
                    item.package_id
                ))
            })?;
            let revision = package.revision()?;
            if revision != item.package_revision {
                return Err(Failure::Protocol(
                    "invalid_review",
                    "Selected target package revision or learning capability is unavailable".into(),
                ));
            }
            let work = LanguageWork {
                package: package.clone(),
                cancellation: Cancellation::durable(),
                action: LanguageAction::Describe,
            };
            if let Some(anchor) = &item.source {
                work.validate_canonical_practice_source(&item.target_id, anchor)?;
            }
            let questions = work.item_questions(
                &item.target_id,
                Some(&item.capabilities),
                choices.get(index),
            )?;
            for task in questions {
                use sha2::{Digest, Sha256};
                let identity = serde_json::to_vec(&(
                    "canonical-target",
                    &item.package_id,
                    &revision,
                    &item.target_id,
                    &task.probe.id,
                    &task.probe,
                    &task.task,
                ))
                .map_err(|error| Failure::Operation(error.to_string()))?;
                admissions.push(ReviewAdmission {
                    work_id: ReviewWorkId(format!("{:x}", Sha256::digest(identity))),
                    subject: mlearn_core::ReviewSubject::Target {
                        target_id: item.target_id.clone(),
                    },
                    package_id: item.package_id.clone(),
                    package_version: package.manifest.version.clone(),
                    package_revision: revision.clone(),
                    item: Some(item.target_id.clone()),
                    probe: task.probe,
                    source: item.source.clone(),
                    scheduler_version: REVIEW_POLICY_VERSION,
                    task: Some(task.task),
                    meant: task.meant,
                });
            }
        }
        Ok(admissions)
    }
}

impl LanguageWork {
    pub(crate) fn source_practice(
        &self,
        targets: &[mlearn_core::SourcePracticeTarget],
    ) -> Result<Vec<TargetPracticeItem>, Failure> {
        let revision = self.package.revision()?;
        let mut items = Vec::with_capacity(targets.len());
        for target in targets {
            self.cancellation.check()?;
            // Every ability that can really be asked, once.
            let mut capabilities = Vec::new();
            for asked in self.item_questions(&target.target_id, None, None)? {
                let abilities = asked
                    .probe
                    .targets
                    .into_iter()
                    .filter_map(|row| row.ability);
                capabilities.extend(abilities);
            }
            capabilities.sort();
            capabilities.dedup();
            if capabilities.is_empty() {
                return Err(Failure::Operation(format!(
                    "Selected target {} cannot be practised",
                    target.target_id
                )));
            }
            self.validate_canonical_practice_source(&target.target_id, &target.source)?;
            items.push(TargetPracticeItem {
                package_id: self.package.manifest.id.clone(),
                package_revision: revision.clone(),
                target_id: target.target_id.clone(),
                capabilities,
                source: Some(target.source.clone()),
            });
        }
        Ok(items)
    }
}
