//! Package-owned probes, bounded native due reads and durable Review admission.
use crate::{
    Installed, Runtime,
    execution::{Cancellation, Failure},
    guest::{GuestWork, LanguageAction, LanguageWork, Prepared},
};
use mlearn_core::{
    Material, MaterialMediaKind, REVIEW_POLICY_VERSION, Response, ReviewAdmission, ReviewCommand,
    ReviewMode, ReviewProbe, ReviewSessionState, ReviewWorkId, review_compatible,
};
use mlearn_storage::{ProfileStore, StorageError};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "review_capture.rs"]
mod capture;
#[cfg(test)]
#[path = "review_capture_tests.rs"]
mod capture_tests;
#[path = "review_copied.rs"]
mod copied;
#[path = "review_practice.rs"]
mod practice;
#[path = "review_questions.rs"]
mod questions;
#[path = "review_source.rs"]
mod source;
#[path = "review_target_practice.rs"]
mod target_practice;

pub(super) struct ReviewWork {
    command: ReviewCommand,
    packages: BTreeMap<String, Installed>,
    profile: PathBuf,
    limit: usize,
    now: i64,
}

pub(super) fn storage_failure(error: StorageError) -> Failure {
    match error {
        StorageError::Conflict => Failure::Protocol("conflict", error.to_string()),
        StorageError::Invalid(_) => Failure::Protocol("invalid_review", error.to_string()),
        StorageError::Sql(_)
        | StorageError::Json(_)
        | StorageError::Newer
        | StorageError::Older => Failure::Operation(error.to_string()),
    }
}

pub(crate) fn now() -> Result<i64, Failure> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Failure::Operation(e.to_string()))?
        .as_secs();
    i64::try_from(seconds).map_err(|e| Failure::Operation(e.to_string()))
}

impl Runtime {
    pub(super) fn prepare_review(
        &mut self,
        command: ReviewCommand,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        // A committed retry does not depend on today's package, due queue or revision.
        if let Some(commit) = self
            .store
            .review_receipt(&command)
            .map_err(storage_failure)?
        {
            return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
        }
        let now = now()?;
        let limit = match &command {
            ReviewCommand::CaptureResponse { .. } => {
                return self.prepare_review_capture(command, cancellation);
            }
            ReviewCommand::Start { start } => match &start.mode {
                ReviewMode::Continuous => 1,
                ReviewMode::Finite { limit } if (1..=128).contains(limit) => {
                    usize::try_from(*limit).map_err(|e| Failure::Operation(e.to_string()))?
                }
                ReviewMode::Finite { .. } => {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Finite Review requires one to 128 encounters".into(),
                    ));
                }
                ReviewMode::Practice { items } => {
                    self.validate_practice(items)?;
                    items.len() * 8
                }
                ReviewMode::AuthoredPractice {
                    material_id,
                    material_revision,
                    package_revision,
                    fingerprint,
                } => {
                    self.validate_authored_practice(
                        material_id,
                        *material_revision,
                        package_revision,
                        fingerprint,
                    )?;
                    8
                }
                ReviewMode::TargetPractice { items, assistance } => {
                    self.validate_target_practice(
                        items,
                        assistance.as_deref().unwrap_or_default(),
                    )?;
                    items.len() * 8
                }
                ReviewMode::CollectionPractice {
                    selection_id,
                    capabilities,
                } => {
                    self.store
                        .review_collection_first(selection_id, capabilities)
                        .map_err(storage_failure)?;
                    8
                }
                ReviewMode::Calibration { query, items } => {
                    self.store
                        .validate_calibration(query, items)
                        .map_err(storage_failure)?;
                    self.validate_target_practice(items, &[])?;
                    items.len() * 8
                }
                ReviewMode::Assessment { query, sections } => {
                    self.validate_assessment(query, sections)?;
                    ReviewMode::assessment_items(sections).len()
                }
            },
            ReviewCommand::Next { mutation } => {
                let session = self
                    .store
                    .review_session(&mutation.session_id)
                    .map_err(storage_failure)?;
                if session.revision != mutation.expected_revision {
                    return Err(storage_failure(StorageError::Conflict));
                }
                if session
                    .encounter
                    .as_ref()
                    .is_some_and(|shown| shown.correction)
                {
                    let commit = self
                        .store
                        .review_next(mutation, None, now)
                        .map_err(storage_failure)?;
                    return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
                }
                if session.encounter.is_some()
                    || !matches!(
                        session.state,
                        ReviewSessionState::Active | ReviewSessionState::Unavailable
                    )
                {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Finish the active encounter and resume Review before advancing".into(),
                    ));
                }
                match session.mode {
                    ReviewMode::Continuous => 1,
                    ReviewMode::CollectionPractice { .. } => {
                        if self
                            .store
                            .review_collection_pending(&session.id)
                            .map_err(storage_failure)?
                        {
                            let commit = self
                                .store
                                .review_next(mutation, None, now)
                                .map_err(storage_failure)?;
                            self.cancel_review_validation(&commit.session.id);
                            return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
                        }
                        8
                    }
                    ReviewMode::Finite { .. }
                    | ReviewMode::Practice { .. }
                    | ReviewMode::TargetPractice { .. }
                    | ReviewMode::Calibration { .. }
                    | ReviewMode::Assessment { .. }
                    | ReviewMode::AuthoredPractice { .. } => {
                        let commit = self
                            .store
                            .review_next(mutation, None, now)
                            .map_err(storage_failure)?;
                        self.cancel_review_validation(&commit.session.id);
                        return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
                    }
                }
            }
            ReviewCommand::Reveal { .. }
            | ReviewCommand::Delivery { .. }
            | ReviewCommand::Assistance { .. }
            | ReviewCommand::Submit { .. }
            | ReviewCommand::Undo { .. }
            | ReviewCommand::Correct { .. }
            | ReviewCommand::Pause { .. }
            | ReviewCommand::Stop { .. }
            | ReviewCommand::Resume { .. } => {
                let commit = self
                    .store
                    .review_apply(&command, now)
                    .map_err(storage_failure)?;
                self.cancel_review_validation(&commit.session.id);
                return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
            }
        };
        Ok(Prepared::Work(GuestWork::Review(Box::new(ReviewWork {
            command,
            packages: self.installed.clone(),
            profile: self.root.join("profile.sqlite3"),
            limit,
            now,
        }))))
    }

    pub(super) fn complete_review(
        &mut self,
        work: &ReviewWork,
        admissions: &[ReviewAdmission],
    ) -> Result<Response, Failure> {
        if let Some(commit) = self
            .store
            .review_receipt(&work.command)
            .map_err(storage_failure)?
        {
            return Ok(Response::Review { commit });
        }
        if let ReviewCommand::Start { start } = &work.command {
            match &start.mode {
                ReviewMode::Practice { items } => self.validate_practice(items)?,
                ReviewMode::AuthoredPractice {
                    material_id,
                    material_revision,
                    package_revision,
                    fingerprint,
                } => {
                    self.validate_authored_practice(
                        material_id,
                        *material_revision,
                        package_revision,
                        fingerprint,
                    )?;
                }
                ReviewMode::TargetPractice { items, assistance } => {
                    self.validate_target_practice(items, assistance.as_deref().unwrap_or_default())?
                }
                ReviewMode::CollectionPractice {
                    selection_id,
                    capabilities,
                } => {
                    self.store
                        .review_collection_first(selection_id, capabilities)
                        .map_err(storage_failure)?;
                }
                ReviewMode::Calibration { query, items } => {
                    self.store
                        .validate_calibration(query, items)
                        .map_err(storage_failure)?;
                    self.validate_target_practice(items, &[])?;
                }
                ReviewMode::Assessment { query, sections } => {
                    self.validate_assessment(query, sections)?;
                }
                ReviewMode::Continuous | ReviewMode::Finite { .. } => {}
            }
        }
        for admission in admissions {
            let package = self.installed.get(&admission.package_id).ok_or_else(|| {
                Failure::Operation("Review language package became unavailable; retry".into())
            })?;
            let prepared = work
                .packages
                .get(&admission.package_id)
                .ok_or_else(|| Failure::Operation("Missing admitted Review package".into()))?;
            let changed = match admission.subject.material() {
                Some((material_id, material_revision)) => {
                    let current = self.store.material(material_id).map_err(storage_failure)?;
                    current.revision != material_revision || current.excluded
                }
                None => false,
            };
            if !Arc::ptr_eq(&package.compiled, &prepared.compiled)
                || package.revision()? != admission.package_revision
                || changed
            {
                return Err(Failure::Protocol(
                    "conflict",
                    "Review content changed while preparing; retry the action".into(),
                ));
            }
        }
        let commit = match &work.command {
            ReviewCommand::Start { start } => self.store.review_start(start, admissions, now()?),
            ReviewCommand::Next { mutation } => {
                let session = self
                    .store
                    .review_session(&mutation.session_id)
                    .map_err(storage_failure)?;
                if matches!(session.mode, ReviewMode::CollectionPractice { .. }) {
                    self.store
                        .review_collection_next(mutation, admissions, now()?)
                } else {
                    self.store.review_next(mutation, admissions.first(), now()?)
                }
            }
            _ => return Err(Failure::Operation("Invalid Review admission action".into())),
        }
        .map_err(storage_failure)?;
        Ok(Response::Review { commit })
    }
}

impl ReviewWork {
    pub(super) fn run(&self) -> Result<Vec<ReviewAdmission>, Failure> {
        let store = ProfileStore::open(&self.profile).map_err(storage_failure)?;
        if let ReviewCommand::Start { start } = &self.command {
            match &start.mode {
                ReviewMode::Practice { items } => return self.run_practice(&store, items),
                ReviewMode::AuthoredPractice {
                    material_id,
                    material_revision,
                    package_revision,
                    fingerprint,
                } => {
                    return self.run_authored_practice(
                        &store,
                        material_id,
                        *material_revision,
                        package_revision,
                        fingerprint,
                    );
                }
                ReviewMode::TargetPractice { items, assistance } => {
                    return self.run_target_practice(
                        &store,
                        items,
                        assistance.as_deref().unwrap_or_default(),
                        &[],
                    );
                }
                ReviewMode::CollectionPractice {
                    selection_id,
                    capabilities,
                } => {
                    let item = store
                        .review_collection_first(selection_id, capabilities)
                        .map_err(storage_failure)?;
                    return self.run_target_practice(
                        &store,
                        &[item],
                        &[mlearn_core::ReviewAssistance::Source],
                        &[],
                    );
                }
                ReviewMode::Calibration { query, items } => {
                    store
                        .validate_calibration(query, items)
                        .map_err(storage_failure)?;
                    let mut questions = self.run_target_practice(&store, items, &[], &[])?;
                    // It measures what the learner knows, so nothing is asked again after its
                    // answer was shown.
                    let mut asked = BTreeSet::new();
                    questions.retain(|question| {
                        let links = question.probe.targets.iter().map(|target| &target.link);
                        links.fold(false, |fresh, link| asked.insert(link.clone()) || fresh)
                    });
                    return Ok(questions);
                }
                ReviewMode::Assessment { query, sections } => {
                    store
                        .validate_assessment(query, sections)
                        .map_err(storage_failure)?;
                    let choices: Vec<_> = sections
                        .iter()
                        .flat_map(|draw| draw.choices.iter().cloned())
                        .collect();
                    return self.run_target_practice(
                        &store,
                        &ReviewMode::assessment_items(sections),
                        &[],
                        &choices,
                    );
                }
                ReviewMode::Continuous | ReviewMode::Finite { .. } => {}
            }
        }
        let session_id = match &self.command {
            ReviewCommand::Start { start } => &start.session_id,
            ReviewCommand::Next { mutation } => &mutation.session_id,
            _ => return Err(Failure::Operation("Invalid Review admission action".into())),
        };
        if let ReviewCommand::Next { .. } = &self.command {
            let session = store.review_session(session_id).map_err(storage_failure)?;
            if matches!(session.mode, ReviewMode::CollectionPractice { .. }) {
                return match store
                    .review_collection_candidate(session_id)
                    .map_err(storage_failure)?
                {
                    Some(item) => self.run_target_practice(
                        &store,
                        &[item],
                        &[mlearn_core::ReviewAssistance::Source],
                        &[],
                    ),
                    None => Ok(Vec::new()),
                };
            }
        }
        let mut admissions = Vec::new();
        let mut after = None;
        let mut unavailable = None;
        loop {
            // Memory is bounded by one native page and the explicitly finite work set.
            let page = store
                .review_due_materials(after.as_ref(), self.now, 32)
                .map_err(storage_failure)?;
            if page.is_empty() {
                if admissions.is_empty()
                    && let Some(error) = unavailable
                {
                    return Err(error);
                }
                return Ok(admissions);
            }
            for due in &page {
                after = Some(due.material.id.clone());
                let package_id = &due.material.content.package_id;
                let Some(package) = self.packages.get(package_id) else {
                    unavailable.get_or_insert_with(|| Failure::Operation(format!(
                        "Review language package {package_id} is unavailable; install it and retry"
                    )));
                    continue;
                };
                let work = LanguageWork {
                    package: package.clone(),
                    cancellation: Cancellation::durable(),
                    action: LanguageAction::Describe,
                };
                let revision = package.revision()?;
                // Scheduled Review is rated by the learner.
                // One card that cannot be asked does not hold up the others.
                let questions = match work.card_questions(&due.material) {
                    Ok(questions) => questions.into_iter(),
                    Err(error) => {
                        unavailable.get_or_insert(error);
                        continue;
                    }
                };
                for questions::Asked { probe, meant, .. } in
                    questions.filter(questions::Asked::is_self_rated)
                {
                    if due
                        .schedules
                        .iter()
                        .any(|(id, schedule)| id == &probe.id && schedule.due_at > self.now)
                    {
                        continue;
                    }
                    let identity = serde_json::to_vec(&(
                        &due.material.id,
                        due.material.revision,
                        package_id,
                        &revision,
                        &probe.id,
                    ))
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                    use sha2::{Digest, Sha256};
                    let work_id = ReviewWorkId(format!("{:x}", Sha256::digest(identity)));
                    if store
                        .review_work_untested(session_id, &work_id)
                        .map_err(storage_failure)?
                    {
                        continue;
                    }
                    admissions.push(ReviewAdmission {
                        work_id,
                        subject: mlearn_core::ReviewSubject::Material {
                            material_id: due.material.id.clone(),
                            material_revision: due.material.revision,
                        },
                        package_id: package_id.clone(),
                        package_version: package.manifest.version.clone(),
                        package_revision: revision.clone(),
                        item: due.material.content.target_id.clone(),
                        probe,
                        source: due.material.content.source.clone(),
                        scheduler_version: REVIEW_POLICY_VERSION,
                        task: None,
                        meant,
                    });
                    if admissions.len() == self.limit {
                        return Ok(admissions);
                    }
                }
            }
        }
    }
}

impl Runtime {
    fn validate_authored_practice(
        &self,
        material_id: &mlearn_core::MaterialId,
        material_revision: u32,
        package_revision: &str,
        fingerprint: &str,
    ) -> Result<(), Failure> {
        let material = self
            .store
            .review_practice_materials(&[mlearn_core::PracticeItem {
                material_id: material_id.clone(),
                source: None,
            }])
            .map_err(storage_failure)?
            .pop()
            .ok_or_else(|| Failure::Operation("Material is unavailable".into()))?;
        let package = self
            .installed
            .get(&material.content.package_id)
            .ok_or_else(|| Failure::Operation("Authoring package is unavailable".into()))?;
        if material.revision != material_revision
            || package.revision()? != package_revision
            || fingerprint.len() != 64
            || !fingerprint.bytes().all(|value| value.is_ascii_hexdigit())
        {
            return Err(Failure::Protocol(
                "stale_authored_preview",
                "Authored preview changed; preview again".into(),
            ));
        }
        Ok(())
    }
}

impl LanguageWork {
    pub(super) fn authored_preview(
        &self,
        material: &Material,
    ) -> Result<mlearn_core::AuthoredPracticePreview, Failure> {
        let revision = self.package.revision()?;
        let questions = self.card_questions(material)?.into_iter();
        // The learner practises what they wrote, not a question the package brings along.
        let theirs = [&material.content.phrase, &material.content.meaning].map(|text| text.trim());
        let self_rated = questions.filter(|asked| {
            let plays_theirs = asked.probe.required_media.is_some();
            asked.is_self_rated() && (plays_theirs || theirs.contains(&asked.probe.cue.trim()))
        });
        let probes: Vec<_> = self_rated.map(|asked| asked.probe).collect();
        if probes.is_empty() {
            return Err(Failure::Operation(
                "Package does not support authored recall for this Material".into(),
            ));
        }
        Ok(mlearn_core::AuthoredPracticePreview {
            material_id: material.id.clone(),
            material_revision: material.revision,
            package_revision: revision,
            fingerprint: mlearn_core::authored_probe_fingerprint(&probes)
                .map_err(|error| Failure::Operation(error.to_string()))?,
            probes,
        })
    }
}

fn target_bound_audio(material: &Material, id: &mlearn_core::AuthoredMediaId) -> bool {
    if !material
        .media
        .iter()
        .any(|media| &media.id == id && media.kind == MaterialMediaKind::Audio)
    {
        return false;
    }
    material.content.attachments.iter().any(|attachment| {
        &attachment.media_id == id
            && attachment.audio_binding.as_ref().is_some_and(|binding| {
                binding.package_id == material.content.package_id
                    && binding.target_id == material.content.target_id
                    && binding.phrase == material.content.phrase
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_test_profile::NativeTestProfile;
    use mlearn_core::AuthoredMediaId;
    use serde_json::json;

    pub(super) fn runtime_with_package(root: &std::path::Path) -> Runtime {
        let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
        let manifests: Vec<crate::catalog::Manifest> =
            serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
        let manifest = manifests
            .into_iter()
            .find(|m| m.id == "org.mlearn.english")
            .unwrap();
        let package = crate::BundledPlugin {
            code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
            assets: manifest
                .assets
                .iter()
                .map(|(key, artifact)| {
                    (
                        key.clone(),
                        std::fs::read(artifacts.join(&artifact.path))
                            .unwrap()
                            .into(),
                    )
                })
                .collect(),
            manifest,
        };
        let mut runtime = Runtime::open(
            root,
            mlearn_language_host::CodePolicy::MobileBundled,
            None,
            vec![package],
        )
        .unwrap();
        let mut content = material().content;
        content.package_id = "org.mlearn.english".into();
        let response: Response = serde_json::from_str(
            &runtime.execute(
                &json!({
                    "type":"create_material","command":{
                        "commandId":"material","content":content,"distinct":true
                    }
                })
                .to_string(),
            ),
        )
        .unwrap();
        assert!(
            matches!(response, Response::MaterialWritten { .. }),
            "{response:?}"
        );
        runtime
    }

    fn start_command() -> ReviewCommand {
        serde_json::from_value(json!({"kind":"start","start":{
            "commandId":"start","sessionId":"review","mode":{"kind":"continuous"}
        }}))
        .unwrap()
    }

    #[test]
    fn a_saved_grammar_card_is_reviewed_by_its_self_rated_question_only() {
        // Given ordinary saved vocabulary and a real package-owned grammar target.
        let directory = NativeTestProfile::new();
        let mut runtime = runtime_with_package(directory.path());
        let mut content = material().content;
        content.package_id = "org.mlearn.english".into();
        content.target_id = Some("org.mlearn.english:grammar/past-simple-negative".into());
        content.package_revision = Some(
            runtime
                .installed
                .get("org.mlearn.english")
                .unwrap()
                .revision()
                .unwrap(),
        );
        content.phrase = "Past simple negative".into();
        let written: Response = serde_json::from_str(
            &runtime.execute(
                &json!({
                    "type":"create_material","command":{
                        "commandId":"grammar-material","content":content,"distinct":true
                    }
                })
                .to_string(),
            ),
        )
        .unwrap();
        assert!(
            matches!(written, Response::MaterialWritten { .. }),
            "{written:?}"
        );
        let mut command = start_command();
        let ReviewCommand::Start { start } = &mut command else {
            unreachable!()
        };
        start.mode = ReviewMode::Finite { limit: 128 };
        // When the real due owner scans the whole finite candidate set and commits it.
        let Prepared::Work(GuestWork::Review(work)) = runtime
            .prepare_review(command, Cancellation::durable())
            .unwrap()
        else {
            unreachable!()
        };
        let admissions = work.run().unwrap();
        let Response::Review { commit } = runtime.complete_review(&work, &admissions).unwrap()
        else {
            unreachable!()
        };
        // Then the typed and the checked question stay deliberate Practice.
        let grammar = |admission: &&ReviewAdmission| {
            let mut rows = admission.probe.targets.iter();
            rows.any(|row| {
                row.ability
                    .as_deref()
                    .is_some_and(|ability| ability.contains("grammar"))
            })
        };
        assert_eq!(admissions.len(), 3);
        assert_eq!(admissions.iter().filter(grammar).count(), 1);
        assert!(admissions.iter().all(|admission| admission.task.is_none()));
        assert_eq!(commit.session.total, Some(3));
    }

    #[test]
    fn admitted_review_commit_is_independent_of_source_navigation_cancellation() {
        for practice in [false, true] {
            // Given genuine package output already admitted for durable Review work.
            let directory = NativeTestProfile::new();
            let mut runtime = runtime_with_package(directory.path());
            let mut command = start_command();
            if practice {
                let material = runtime
                    .store
                    .review_due_materials(None, 0, 1)
                    .unwrap()
                    .remove(0)
                    .material;
                let ReviewCommand::Start { start } = &mut command else {
                    unreachable!()
                };
                start.mode = ReviewMode::Practice {
                    items: vec![mlearn_core::PracticeItem {
                        material_id: material.id,
                        source: None,
                    }],
                };
            }
            let Prepared::Work(work) = runtime
                .prepare_review(command, Cancellation::durable())
                .unwrap()
            else {
                panic!("Expected real package work");
            };
            let mut output = work.run().unwrap();
            runtime
                .cancellation_handle()
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // When completing after an unrelated source navigation cancels source work.
            let (response, retired) = runtime.complete(&work, &mut output).unwrap();
            drop(retired);
            // Then the durable Review action still commits its genuine admitted content.
            let Response::Review { commit } = response else {
                panic!("Expected Review commit")
            };
            assert_eq!(commit.session.encounter.unwrap().cue, "a phrase");
        }
    }

    #[test]
    fn authored_edit_during_package_work_rejects_stale_admission_without_receipt() {
        // Given package-generated content computed before an authored revision changes.
        let directory = NativeTestProfile::new();
        let mut runtime = runtime_with_package(directory.path());
        let command = start_command();
        let Prepared::Work(work) = runtime
            .prepare_review(command.clone(), Cancellation::durable())
            .unwrap()
        else {
            panic!("Expected real package work");
        };
        let mut output = work.run().unwrap();
        let crate::guest::GuestOutput::Review(admissions) = &output else {
            panic!("Expected probes")
        };
        let current = runtime
            .store
            .material(admissions[0].subject.material().unwrap().0)
            .unwrap();
        let mut content = current.content;
        content.phrase = "changed phrase".into();
        let updated: serde_json::Value = serde_json::from_str(
            &runtime.execute(
                &json!({
                    "type":"update_material","command":{
                        "commandId":"edit","id":current.id,"expectedRevision":current.revision,
                        "content":content,"excluded":false
                    }
                })
                .to_string(),
            ),
        )
        .unwrap();
        assert_eq!(updated["type"], "material_written");
        // When the old guest result attempts to publish.
        let result = runtime.complete(&work, &mut output);
        // Then the stale question does not commit a session or consume retry identity.
        assert!(matches!(result, Err(Failure::Protocol("conflict", _))));
        assert!(runtime.store.review_receipt(&command).unwrap().is_none());
    }

    pub(super) fn material() -> Material {
        serde_json::from_value(json!({
            "id":"material","revision":1,"excluded":false,
            "content":{"packageId":"example.language","targetId":null,"packageRevision":null,
                "sense":null,"phrase":"a phrase","sound":"","meaning":"a meaning",
                "context":"","notes":"","examples":[],"source":null,"attachments":[]},
            "media":[]
        }))
        .unwrap()
    }

    #[test]
    fn explicit_audio_binding_does_not_survive_target_content_change() {
        // Given audio explicitly bound to the exact authored phrase and package.
        let mut material = material();
        material.media = serde_json::from_value(json!([{
            "id":"clip","kind":"audio","name":"clip.wav","mimeType":"audio/wav","byteLength":48
        }]))
        .unwrap();
        material.content.attachments = serde_json::from_value(json!([{
            "mediaId":"clip","segment":null,"audioBinding":{
                "packageId":"example.language","targetId":null,"phrase":"a phrase"
            }
        }]))
        .unwrap();
        assert!(target_bound_audio(
            &material,
            &AuthoredMediaId("clip".into())
        ));
        material.content.phrase = "different phrase".into();
        // When deriving media eligibility after an authored edit.
        let bound = target_bound_audio(&material, &AuthoredMediaId("clip".into()));
        // Then the historical binding cannot silently authorize new audio semantics.
        assert!(!bound);
    }

    fn english(runtime: &Runtime) -> LanguageWork {
        LanguageWork {
            package: runtime.installed["org.mlearn.english"].clone(),
            cancellation: Cancellation::durable(),
            action: LanguageAction::Describe,
        }
    }

    #[test]
    fn a_typed_grammar_answer_is_judged_by_the_package() {
        use mlearn_core::{TaskResponse, history::Got, package::CheckRequest};
        let directory = NativeTestProfile::new();
        let runtime = runtime_with_package(directory.path());
        let work = english(&runtime);
        let form = ["org.mlearn.english:grammar-form".to_owned()];
        let target = "org.mlearn.english:grammar/past-simple-negative";
        let asked = work.item_questions(target, Some(&form), None).unwrap();
        let mut typed = asked.iter().filter(|asked| !asked.is_self_rated());
        let question = typed.next().unwrap();
        assert!(typed.next().is_none());
        assert_eq!(question.probe.targets[0].ability.as_ref(), form.first());
        let judged = [" DID NOT FOLD ", "did not folded", "never folded"].map(|typed| {
            let response = TaskResponse::TypedText { text: typed.into() };
            let request = CheckRequest {
                task: question.task.question.clone(),
                response: response.given(&question.task.response_spec).unwrap(),
            };
            let parts = question.probe.targets.iter().map(|row| row.id.as_str());
            work.check(parts, &request).unwrap().parts[0].got
        });
        assert_eq!(judged, [Got::Right, Got::Wrong, Got::Unjudged]);
    }

    #[test]
    fn an_unknown_item_is_an_error_and_never_another_question() {
        let directory = NativeTestProfile::new();
        let runtime = runtime_with_package(directory.path());
        let form = ["org.mlearn.english:grammar-form".to_owned()];
        let target = "org.mlearn.english:grammar/present-perfect";
        let asked = english(&runtime).item_questions(target, Some(&form), None);
        assert!(matches!(asked, Err(Failure::Operation(_))));
    }

    #[test]
    fn only_a_recording_tied_to_the_card_is_played_as_its_question() {
        let directory = NativeTestProfile::new();
        let runtime = runtime_with_package(directory.path());
        let work = english(&runtime);
        let mut card = material();
        card.content.package_id = "org.mlearn.english".into();
        card.media = serde_json::from_value(json!([{
            "id":"clip","kind":"audio","name":"clip.wav","mimeType":"audio/wav","byteLength":48
        }]))
        .unwrap();
        let mut played = |binding: serde_json::Value| {
            card.content.attachments = serde_json::from_value(json!([{
                "mediaId":"clip","segment":null,"audioBinding":binding
            }]))
            .unwrap();
            let asked = work.card_questions(&card).unwrap();
            let media = asked
                .into_iter()
                .filter_map(|asked| asked.probe.required_media);
            media.map(|id| id.0).collect::<Vec<_>>()
        };
        assert_eq!(played(json!(null)), Vec::<String>::new());
        let bound = json!({"packageId":"org.mlearn.english","targetId":null,"phrase":"a phrase"});
        assert_eq!(played(bound), ["clip"]);
    }
}
