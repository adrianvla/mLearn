//! Explicit selected work, using the Review package/admission owner without due selection.
use super::*;
use mlearn_core::PracticeItem;

impl Runtime {
    pub(super) fn validate_practice(&self, items: &[PracticeItem]) -> Result<(), Failure> {
        let materials = self
            .store
            .review_practice_materials(items)
            .map_err(storage_failure)?;
        for (item, material) in items.iter().zip(materials) {
            if let Some(anchor) = &item.source {
                self.validate_capture_source(anchor)?;
                if anchor.package_id != material.content.package_id {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Word Practice source and Material must use the same language package"
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl ReviewWork {
    pub(super) fn run_authored_practice(
        &self,
        store: &ProfileStore,
        material_id: &mlearn_core::MaterialId,
        material_revision: u32,
        package_revision: &str,
        fingerprint: &str,
    ) -> Result<Vec<ReviewAdmission>, Failure> {
        let admissions = self.run_practice(
            store,
            &[PracticeItem {
                material_id: material_id.clone(),
                source: None,
            }],
        )?;
        let probes: Vec<_> = admissions.iter().map(|value| value.probe.clone()).collect();
        if admissions.is_empty()
            || admissions.iter().any(|value| {
                value.subject.material() != Some((material_id, material_revision))
                    || value.package_revision != package_revision
                    || value.task.is_some()
            })
            || mlearn_core::authored_probe_fingerprint(&probes)
                .map_err(|error| Failure::Operation(error.to_string()))?
                != fingerprint
        {
            return Err(Failure::Protocol(
                "stale_authored_preview",
                "Authored preview changed or is unsupported; preview again".into(),
            ));
        }
        Ok(admissions)
    }

    pub(super) fn run_practice(
        &self,
        store: &ProfileStore,
        items: &[PracticeItem],
    ) -> Result<Vec<ReviewAdmission>, Failure> {
        let materials = store
            .review_practice_materials(items)
            .map_err(storage_failure)?;
        let mut admissions = Vec::new();
        for (item, material) in items.iter().zip(materials) {
            let package_id = &material.content.package_id;
            let package = self.packages.get(package_id).ok_or_else(|| {
                Failure::Operation(format!(
                    "Word Practice language package {package_id} is unavailable"
                ))
            })?;
            let work = LanguageWork {
                package: package.clone(),
                cancellation: Cancellation::durable(),
                action: LanguageAction::Describe,
            };
            let revision = package.revision()?;
            if let Some(anchor) = &item.source {
                work.validate_practice_target(&material, anchor)?;
            }
            let questions = work.card_questions(&material)?;
            if questions.is_empty() {
                return Err(Failure::Protocol(
                    "invalid_review",
                    "A selected Material has no supported Word Practice probe".into(),
                ));
            }
            for asked in questions {
                let self_rated = asked.is_self_rated();
                let questions::Asked { probe, task, meant } = asked;
                use sha2::{Digest, Sha256};
                let identity = serde_json::to_vec(&(
                    &material.id,
                    material.revision,
                    package_id,
                    &revision,
                    &probe.id,
                ))
                .map_err(|e| Failure::Operation(e.to_string()))?;
                admissions.push(ReviewAdmission {
                    work_id: ReviewWorkId(format!("{:x}", Sha256::digest(identity))),
                    subject: mlearn_core::ReviewSubject::Material {
                        material_id: material.id.clone(),
                        material_revision: material.revision,
                    },
                    package_id: package_id.clone(),
                    package_version: package.manifest.version.clone(),
                    package_revision: revision.clone(),
                    item: material.content.target_id.clone(),
                    probe,
                    source: item
                        .source
                        .clone()
                        .or_else(|| material.content.source.clone()),
                    scheduler_version: REVIEW_POLICY_VERSION,
                    task: (!self_rated).then_some(task),
                    meant,
                });
            }
        }
        Ok(admissions)
    }
}
