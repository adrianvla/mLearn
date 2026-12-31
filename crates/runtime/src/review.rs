//! Package-owned questions, what is chosen from them, and durable Review admission.
use crate::{
    Installed, Runtime,
    exchange_write::now_ms,
    execution::{Cancellation, Failure},
    guest::{GuestWork, LanguageAction, LanguageWork, Prepared},
    guest_gate::GuestGate,
    learner::Learner,
};
use mlearn_core::{
    Material, MaterialMediaKind, MixUpQuestion, Response, ReviewAdmission, ReviewCommand,
    ReviewMode, ReviewProbe, ReviewSessionState, ReviewWorkId,
};
use mlearn_storage::{Chosen, ProfileStore, StorageError};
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
pub(crate) use questions::Asked;

pub(super) struct ReviewWork {
    command: ReviewCommand,
    packages: BTreeMap<String, Installed>,
    profile: PathBuf,
    learner: Learner,
    guest: Arc<GuestGate>,
    /// The question that was just missed again, without its guesses.
    missed: Option<MixUpQuestion>,
}

/// What a Review command has to save.
pub(super) enum ReviewReady {
    /// Work that is fixed when its session begins.
    Queue(Vec<ReviewAdmission>),
    Chosen(Box<Chosen>),
    /// An answer, and what to ask about the miss if there is a sensible guess.
    Answer(Option<MixUpQuestion>),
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
        // A committed retry does not depend on today's package, choice or revision.
        if let Some(commit) = self
            .store
            .review_receipt(&command)
            .map_err(storage_failure)?
        {
            return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
        }
        let now = now()?;
        let mut missed = None;
        match &command {
            ReviewCommand::CaptureResponse { .. } => {
                return self.prepare_review_capture(command, cancellation);
            }
            ReviewCommand::Start { start } => match &start.mode {
                ReviewMode::Continuous => {}
                ReviewMode::Finite { limit } if (1..=128).contains(limit) => {}
                ReviewMode::Finite { .. } => {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Finite Review requires one to 128 encounters".into(),
                    ));
                }
                ReviewMode::Practice { items } => {
                    self.validate_practice(items)?;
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
                }
                ReviewMode::TargetPractice { items, assistance } => {
                    self.validate_target_practice(
                        items,
                        assistance.as_deref().unwrap_or_default(),
                    )?;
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
                        .review_next(mutation, now)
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
                    ReviewMode::Continuous | ReviewMode::Finite { .. } => {}
                    ReviewMode::CollectionPractice { .. } => {
                        if self
                            .store
                            .review_collection_pending(&session.id)
                            .map_err(storage_failure)?
                        {
                            let commit = self
                                .store
                                .review_next(mutation, now)
                                .map_err(storage_failure)?;
                            self.cancel_review_validation(&commit.session.id);
                            return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
                        }
                    }
                    ReviewMode::Practice { .. }
                    | ReviewMode::TargetPractice { .. }
                    | ReviewMode::Calibration { .. }
                    | ReviewMode::Assessment { .. }
                    | ReviewMode::AuthoredPractice { .. } => {
                        let commit = self
                            .store
                            .review_next(mutation, now)
                            .map_err(storage_failure)?;
                        self.cancel_review_validation(&commit.session.id);
                        return Ok(Prepared::Immediate(Box::new(Response::Review { commit })));
                    }
                }
            }
            ReviewCommand::Submit { mutation, response }
                if let Some(question) = self.missed_again(mutation, response)? =>
            {
                missed = Some(question);
            }
            ReviewCommand::Submit { .. }
            | ReviewCommand::Reveal { .. }
            | ReviewCommand::Delivery { .. }
            | ReviewCommand::Assistance { .. }
            | ReviewCommand::Undo { .. }
            | ReviewCommand::Correct { .. }
            | ReviewCommand::MixUp { .. }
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
        }
        Ok(Prepared::Work(GuestWork::Review(Box::new(ReviewWork {
            command,
            packages: self.installed.clone(),
            profile: self.root.join("profile.sqlite3"),
            learner: self.learner.learner.clone(),
            guest: Arc::clone(&self.guest),
            missed,
        }))))
    }

    fn missed_again(
        &self,
        mutation: &mlearn_core::ReviewMutation,
        response: &mlearn_core::ReviewResponse,
    ) -> Result<Option<MixUpQuestion>, Failure> {
        let session = self.store.review_session(&mutation.session_id);
        let session = session.map_err(storage_failure)?;
        let link = self.store.review_missed_again(&session, response);
        let link = link.map_err(storage_failure)?;
        let missed = link.zip(session.encounter);
        Ok(missed.map(|(link, encounter)| MixUpQuestion {
            encounter_id: encounter.id,
            link,
            cue: encounter.cue,
            answer: encounter.answer,
            answer_writing: encounter.answer_writing,
            writing: encounter.cue_writing,
            guesses: Vec::new(),
        }))
    }

    pub(super) fn complete_review(
        &mut self,
        work: &ReviewWork,
        ready: &ReviewReady,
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
        let admissions = match ready {
            ReviewReady::Queue(admissions) => admissions.as_slice(),
            ReviewReady::Chosen(chosen) => chosen.admission.as_slice(),
            ReviewReady::Answer(_) => &[],
        };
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
        let commit = match (ready, &work.command) {
            (ReviewReady::Chosen(chosen), command) => {
                self.store.review_choose(command, chosen, now()?)
            }
            (ReviewReady::Answer(Some(question)), command) => {
                self.store
                    .review_submit_asking(command, question.clone(), now()?)
            }
            (ReviewReady::Answer(None), command) => self.store.review_apply(command, now()?),
            (ReviewReady::Queue(admissions), ReviewCommand::Start { start }) => {
                self.store.review_start(start, admissions, now()?)
            }
            (ReviewReady::Queue(admissions), ReviewCommand::Next { mutation }) => self
                .store
                .review_collection_next(mutation, admissions, now()?),
            _ => return Err(Failure::Operation("Invalid Review admission action".into())),
        }
        .map_err(storage_failure)?;
        Ok(Response::Review { commit })
    }
}

impl ReviewWork {
    pub(super) fn run(&self) -> Result<ReviewReady, Failure> {
        if let Some(missed) = &self.missed {
            let guesses = self.learner.guesses(&missed.link);
            return Ok(ReviewReady::Answer((!guesses.is_empty()).then(|| {
                MixUpQuestion {
                    guesses,
                    ..missed.clone()
                }
            })));
        }
        let queue = {
            let _slot = self.guest.lock()?;
            self.queue()?
        };
        Ok(match queue {
            Some(admissions) => ReviewReady::Queue(admissions),
            None => {
                let command_id = match &self.command {
                    ReviewCommand::Start { start } => &start.command_id,
                    ReviewCommand::Next { mutation } => &mutation.command_id,
                    _ => return Err(Failure::Operation("Invalid Review admission action".into())),
                };
                let chosen = self.learner.choose(&self.packages, command_id, now_ms())?;
                ReviewReady::Chosen(Box::new(chosen))
            }
        })
    }

    /// The fixed work of a mode the learner filled. Nothing: Review chooses.
    fn queue(&self) -> Result<Option<Vec<ReviewAdmission>>, Failure> {
        let store = ProfileStore::open(&self.profile).map_err(storage_failure)?;
        if let ReviewCommand::Start { start } = &self.command {
            match &start.mode {
                ReviewMode::Practice { items } => {
                    return self.run_practice(&store, items).map(Some);
                }
                ReviewMode::AuthoredPractice {
                    material_id,
                    material_revision,
                    package_revision,
                    fingerprint,
                } => {
                    return self
                        .run_authored_practice(
                            &store,
                            material_id,
                            *material_revision,
                            package_revision,
                            fingerprint,
                        )
                        .map(Some);
                }
                ReviewMode::TargetPractice { items, assistance } => {
                    return self
                        .run_target_practice(
                            &store,
                            items,
                            assistance.as_deref().unwrap_or_default(),
                            &[],
                        )
                        .map(Some);
                }
                ReviewMode::CollectionPractice {
                    selection_id,
                    capabilities,
                } => {
                    let item = store
                        .review_collection_first(selection_id, capabilities)
                        .map_err(storage_failure)?;
                    return self
                        .run_target_practice(
                            &store,
                            &[item],
                            &[mlearn_core::ReviewAssistance::Source],
                            &[],
                        )
                        .map(Some);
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
                        let before = asked.len();
                        let targets = question.probe.targets.iter();
                        asked.extend(targets.map(|target| target.link.clone()));
                        asked.len() > before
                    });
                    return Ok(Some(questions));
                }
                ReviewMode::Assessment { query, sections } => {
                    store
                        .validate_assessment(query, sections)
                        .map_err(storage_failure)?;
                    let choices: Vec<_> = sections
                        .iter()
                        .flat_map(|draw| draw.choices.iter().cloned())
                        .collect();
                    return self
                        .run_target_practice(
                            &store,
                            &ReviewMode::assessment_items(sections),
                            &[],
                            &choices,
                        )
                        .map(Some);
                }
                ReviewMode::Continuous | ReviewMode::Finite { .. } => {}
            }
        }
        let ReviewCommand::Next { mutation } = &self.command else {
            return Ok(None);
        };
        let session = &mutation.session_id;
        let mode = store.review_session(session).map_err(storage_failure)?.mode;
        if !matches!(mode, ReviewMode::CollectionPractice { .. }) {
            return Ok(None);
        }
        let item = store
            .review_collection_candidate(session)
            .map_err(storage_failure)?;
        let source = [mlearn_core::ReviewAssistance::Source];
        let items = item.as_slice();
        if items.is_empty() {
            return Ok(Some(Vec::new()));
        }
        self.run_target_practice(&store, items, &source, &[])
            .map(Some)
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
        // When Review goes on until nothing helps any more.
        let mut review = |command: serde_json::Value| -> serde_json::Value {
            let request = json!({"type": "review", "command": command}).to_string();
            let reply: serde_json::Value =
                serde_json::from_str(&runtime.execute(&request)).unwrap();
            assert_eq!(reply["type"], "review", "{reply}");
            reply["commit"]["session"].clone()
        };
        let mut session = review(serde_json::to_value(start_command()).unwrap());
        let mut grammar = Vec::new();
        while session["state"] != "complete" {
            let shown = session["encounter"].clone();
            assert!(shown["task"].is_null(), "{shown}");
            let targets = shown["targets"].as_array().unwrap().clone();
            grammar.extend(targets.iter().filter_map(|target| {
                let ability = target["ability"].as_str()?;
                ability.contains("grammar").then(|| ability.to_owned())
            }));
            let mut send = |kind: &str, more: serde_json::Value| {
                let id = format!("{kind}-{}", session["revision"]);
                let mut command = json!({"kind": kind, "mutation": {"commandId": id,
                    "sessionId": "review", "expectedRevision": session["revision"]}});
                for (key, value) in more.as_object().unwrap() {
                    command[key] = value.clone();
                }
                session = review(command);
            };
            send("reveal", json!({"encounterId": shown["id"]}));
            let grades = targets.iter().map(|target| {
                json!({"targetId": target["id"], "quality": "fluent",
                    "method": "remembered", "easy": false})
            });
            let grades: Vec<_> = grades.collect();
            let response = json!({"encounterId": shown["id"], "grades": grades});
            send("submit", json!({"response": response}));
            send("next", json!({}));
        }
        // Then the typed and the checked question stay deliberate Practice.
        grammar.dedup();
        assert_eq!(grammar.len(), 1, "{grammar:?}");
    }

    #[test]
    fn admitted_review_commit_is_independent_of_source_navigation_cancellation() {
        for practice in [false, true] {
            // Given genuine package output already admitted for durable Review work.
            let directory = NativeTestProfile::new();
            let mut runtime = runtime_with_package(directory.path());
            let mut command = start_command();
            if practice {
                let candidate = runtime.store.candidates().unwrap().remove(0);
                let mlearn_storage::Candidate::Card { material_id, .. } = candidate else {
                    panic!("a saved card")
                };
                let ReviewCommand::Start { start } = &mut command else {
                    unreachable!()
                };
                start.mode = ReviewMode::Practice {
                    items: vec![mlearn_core::PracticeItem {
                        material_id,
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
            let cue = commit.session.encounter.unwrap().cue;
            assert!(["a phrase", "a meaning"].contains(&cue.as_str()), "{cue}");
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
        let crate::guest::GuestOutput::Review(ready) = &output else {
            panic!("Expected probes")
        };
        let ReviewReady::Chosen(chosen) = &**ready else {
            panic!("Expected a choice")
        };
        let admission = chosen.admission.as_ref().unwrap();
        let current = runtime
            .store
            .material(admission.subject.material().unwrap().0)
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
