use crate::{
    Runtime,
    execution::{Cancellation, Failure},
    guest::{GuestWork, LanguageAction, LanguageWork, Prepared},
};
use mlearn_core::{Request, Response};

impl Runtime {
    pub(crate) fn prepare(&mut self, request: Request, epoch: u64) -> Result<Prepared, Failure> {
        let cancellation = Cancellation::source(self.cancellation.clone(), epoch);
        self.prepare_cancellable(request, cancellation)
    }
    pub(crate) fn prepare_cancellable(
        &mut self,
        request: Request,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        let epoch = cancellation.epoch;
        match request {
            Request::PrepareCollection { .. }
            | Request::CollectionPreparationStatus { .. }
            | Request::CancelCollectionPreparation { .. }
            | Request::MaterialBulk { .. } => Err(Failure::Protocol(
                "requires_executor",
                "Task control requires the shared native executor".into(),
            )),
            Request::Conversation { command } => self.prepare_conversation(command, cancellation),
            Request::Speech { .. } => Err(Failure::Operation(
                "Speech requires the shared native executor".into(),
            )),
            Request::Devices { .. } => Err(Failure::Operation("Devices require the shared native executor".into())),
            Request::WatchTogether { .. } => Err(Failure::Protocol(
                "requires_executor",
                "Watch Together requires the shared native executor".into(),
            )),
            Request::Backup { .. } => Err(Failure::Operation(
                "Backup requires the shared native executor".into(),
            )),
            Request::Exchange { .. } => Err(Failure::Operation(
                "Exchange requires the shared native executor".into(),
            )),
            Request::ImportImageCollection {
                paths,
                title,
                package_id,
            } => {
                cancellation.check()?;
                self.language_work(
                    &package_id,
                    LanguageAction::OpenImageCollection {
                        root: self.root.clone(),
                        paths,
                        title,
                    },
                    cancellation,
                )
            }
            Request::AnalyzeOcr {
                source_id,
                resource_id,
                ocr_revision,
                region_ids,
            } => {
                cancellation.check()?;
                let input =
                    self.prepare_ocr_analysis(&source_id, &resource_id, ocr_revision, &region_ids)?;
                let package = input.package_id().to_owned();
                self.language_work(&package, LanguageAction::Analyze(input), cancellation)
            }
            Request::PostprocessOcr {
                source_id,
                resource_id,
                ocr_revision,
            } => {
                cancellation.check()?;
                let source = self.document_record(&source_id)?;
                let current = self
                    .current_ocr_page(&source_id, &resource_id)?
                    .ok_or_else(|| {
                        Failure::Operation(
                            "Recognize this page before package interpretation".into(),
                        )
                    })?;
                let page = self
                    .store
                    .ocr_base_page(&source_id, &resource_id)
                    .map_err(|error| Failure::Operation(error.to_string()))?
                    .ok_or_else(|| {
                        Failure::Operation("Original OCR evidence is unavailable".into())
                    })?;
                if ocr_revision != page.ocr_revision && ocr_revision != current.ocr_revision {
                    return Err(Failure::Operation(
                        "OCR page changed; refresh before package interpretation".into(),
                    ));
                }
                let evidence = self
                    .store
                    .ocr_evidence(&source_id, &resource_id, current.ocr_revision)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                if evidence.package.is_some() {
                    // current_ocr_page has already checked the package artifact.
                    return Ok(Prepared::Immediate(Box::new(Response::OcrPage {
                        page: current,
                    })));
                }
                self.language_work(
                    &source.package_id,
                    LanguageAction::PostprocessOcr(page),
                    cancellation,
                )
            }
            request @ (Request::ImagePageLocation { .. }
            | Request::PlanOcr { .. }
            | Request::OcrRecovery { .. }
            | Request::CompleteOcr { .. }
            | Request::CancelOcr { .. }
            | Request::ReadOcr { .. }
            | Request::OcrEvidence { .. }
            | Request::CorrectOcr { .. }
            | Request::ImagePage { .. }
            | Request::ImageReaderSettings { .. }
            | Request::SaveImageReaderSettings { .. }) => Ok(Prepared::Immediate(Box::new(
                self.ocr_request(request, &cancellation)?,
            ))),
            Request::OpenDocument { path, package_id } => {
                cancellation.check()?;
                self.language_work(
                    &package_id,
                    LanguageAction::OpenDocument {
                        root: self.root.clone(),
                        path,
                    },
                    cancellation,
                )
            }
            request @ (Request::ResumeDocument { .. }
            | Request::RecentDocuments
            | Request::DocumentWindow { .. }
            | Request::DocumentContents { .. }
            | Request::SearchDocument { .. }
            | Request::CheckpointDocument { .. }
            | Request::DocumentResource { .. }) => Ok(Prepared::Immediate(Box::new(
                self.document_request(request, &cancellation)?,
            ))),
            Request::ReturnSourceAnchor { anchor } => {
                cancellation.check()?;
                Ok(Prepared::Immediate(Box::new(
                    self.return_source_anchor(anchor, cancellation.epoch)?,
                )))
            }
            Request::AnalyzeDocument {
                source_id,
                position,
            } => {
                cancellation.check()?;
                let input = self.prepare_document_analysis(&source_id, position.as_ref())?;
                let package_id = input.package_id().to_owned();
                self.language_work(&package_id, LanguageAction::Analyze(input), cancellation)
            }
            Request::SetDocumentLanguage {
                source_id,
                package_id,
            } => {
                cancellation.check()?;
                let source = self.document_record(&source_id)?;
                if source.package_id == package_id
                    && self
                        .installed
                        .get(&package_id)
                        .is_some_and(|package| package.manifest.version == source.package_version)
                {
                    return Ok(Prepared::Immediate(Box::new(Response::Document {
                        window: self.document_window(&source_id, source.position.as_ref())?,
                    })));
                }
                self.language_work(
                    &package_id,
                    LanguageAction::SelectDocumentLanguage { source_id },
                    cancellation,
                )
            }
            Request::Review { command } => self.prepare_review(command, cancellation),
            Request::PreviewAuthoredPractice {
                material_id,
                material_revision,
            } => {
                let material = self
                    .store
                    .review_practice_materials(&[mlearn_core::PracticeItem {
                        material_id,
                        source: None,
                    }])
                    .map_err(crate::review::storage_failure)?
                    .pop()
                    .ok_or_else(|| Failure::Operation("Saved Material is unavailable".into()))?;
                if material.revision != material_revision {
                    return Err(Failure::Operation(
                        "Material changed; reload before authoring".into(),
                    ));
                }
                let package_id = material.content.package_id.clone();
                if !self.installed.get(&package_id).is_some_and(|package| {
                    package
                        .manifest
                        .capabilities
                        .iter()
                        .any(|id| id == "learning.probes.v1")
                }) {
                    return Err(Failure::Operation(
                        "Package does not support authored recall probes".into(),
                    ));
                }
                self.language_work(
                    &package_id,
                    LanguageAction::AuthoredPreview(Box::new(material)),
                    cancellation,
                )
            }
            Request::PrepareCalibration { query } => {
                cancellation.check()?;
                let package = self
                    .installed
                    .get(&query.package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if !package
                    .manifest
                    .capabilities
                    .iter()
                    .any(|id| id == "learning.probes.v2")
                {
                    return Err(Failure::Operation(
                        "Package does not support Word Sync tasks".into(),
                    ));
                }
                let revision = package.revision()?;
                if self
                    .store
                    .collection_catalog_revision(&query.package_id)
                    .map_err(crate::review::storage_failure)?
                    .as_deref()
                    != Some(revision.as_str())
                {
                    return Err(Failure::Operation(
                        "Language package changed; prepare its current Knowledge catalog".into(),
                    ));
                }
                let items = self
                    .store
                    .calibration_candidates(&query)
                    .map_err(crate::review::storage_failure)?;
                cancellation.check()?;
                Ok(Prepared::Immediate(Box::new(Response::Calibration {
                    items,
                })))
            }
            Request::ReviewSession { session_id } => {
                Ok(Prepared::Immediate(Box::new(Response::ReviewSession {
                    session: self
                        .store
                        .review_session(&session_id)
                        .map_err(crate::review::storage_failure)?,
                })))
            }
            Request::ReviewSessions => {
                Ok(Prepared::Immediate(Box::new(Response::ReviewSessions {
                    sessions: self
                        .store
                        .review_sessions()
                        .map_err(crate::review::storage_failure)?,
                })))
            }
            Request::ReturnReviewSource {
                session_id,
                encounter_id,
            } => {
                cancellation.check()?;
                let session = self
                    .store
                    .review_session(&session_id)
                    .map_err(crate::review::storage_failure)?;
                if !session.encounter.as_ref().is_some_and(|encounter| {
                    encounter.id == encounter_id
                        && encounter
                            .conditions
                            .assistance
                            .contains(&mlearn_core::ReviewAssistance::Source)
                }) {
                    return Err(Failure::Protocol(
                        "invalid_review",
                        "Record source assistance for the current Review encounter before returning".into(),
                    ));
                }
                let anchor = self
                    .store
                    .review_source(&session_id, &encounter_id)
                    .map_err(crate::review::storage_failure)?
                    .ok_or_else(|| {
                        Failure::Operation("This Review encounter has no source association".into())
                    })?;
                Ok(Prepared::Immediate(Box::new(
                    self.return_source_anchor(anchor, epoch)?,
                )))
            }
            Request::UpdateMaterial { command } => self.prepare_material_edit(command),
            Request::CreateMaterial { command } => self.prepare_material_capture(
                mlearn_core::MaterialCaptureBatch {
                    package_id: command.content.package_id.clone(),
                    commands: vec![command],
                },
                crate::capture::CaptureDelivery::Single,
            ),
            Request::CaptureMaterials { batch } => {
                self.prepare_material_capture(batch, crate::capture::CaptureDelivery::Batch)
            }
            Request::AnalyzeSource {
                source_id,
                position_ms,
            } => {
                cancellation.check()?;
                let input = self.prepare_analysis(&source_id, position_ms)?;
                let package_id = input.package_id().to_owned();
                self.language_work(&package_id, LanguageAction::Analyze(input), cancellation)
            }
            Request::AnalyzeTranscript {
                source_id,
                after_index,
                query,
            } => {
                cancellation.check()?;
                let input = self.prepare_transcript_analysis(&source_id, after_index, &query)?;
                let package_id = input.package_id().to_owned();
                self.language_work(&package_id, LanguageAction::Analyze(input), cancellation)
            }
            Request::OpenSource { path, package_id } => {
                cancellation.check()?;
                self.language_work(&package_id, LanguageAction::Open { path }, cancellation)
            }
            Request::SetSourceLanguage {
                source_id,
                package_id,
            } => {
                cancellation.check()?;
                let source = self.source_record(&source_id)?;
                if source.package_id == package_id
                    && self
                        .installed
                        .get(&package_id)
                        .is_some_and(|package| package.manifest.version == source.package_version)
                {
                    let position_ms = source.position_ms;
                    return Ok(Prepared::Immediate(Box::new(Response::Source {
                        window: self.window(source, position_ms)?,
                    })));
                }
                self.language_work(
                    &package_id,
                    LanguageAction::SelectSourceLanguage { source_id },
                    cancellation,
                )
            }
            Request::DescribeLanguage { package_id } => {
                self.language_work(&package_id, LanguageAction::Describe, cancellation)
            }
            Request::LookUp { word } => self.prepare_look_up(&word, cancellation),
            Request::Tap { tap } => self.prepare_tap(tap),
            Request::InspectTarget {
                package_id,
                target_id,
                expected_revision,
            } => {
                let package = self
                    .installed
                    .get(&package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if let Some(revision) = expected_revision
                    && package.revision()? != revision
                {
                    return Err(Failure::Operation(
                        "Language package changed; inspect the current source again".into(),
                    ));
                }
                self.language_work(
                    &package_id,
                    LanguageAction::Inspect { target_id },
                    cancellation,
                )
            }
            Request::PrepareSourcePractice {
                package_id,
                package_revision,
                targets,
            } => {
                if !(1..=128).contains(&targets.len())
                    || targets.iter().any(|target| {
                        target.target_id.is_empty()
                            || target.target_id.len() > 512
                            || target.target_id.contains('\0')
                            || target.source.package_id != package_id
                    })
                    || targets
                        .iter()
                        .map(|target| &target.target_id)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != targets.len()
                {
                    return Err(Failure::Operation(
                        "Invalid visible Practice target scope".into(),
                    ));
                }
                let package = self
                    .installed
                    .get(&package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if package.revision()? != package_revision {
                    return Err(Failure::Operation(
                        "Language package changed; refresh the selected source".into(),
                    ));
                }
                for target in &targets {
                    self.validate_capture_source(&target.source)?;
                }
                self.language_work(
                    &package_id,
                    LanguageAction::SourcePractice(targets),
                    cancellation,
                )
            }
            Request::GraphNeighborhood { query } => {
                if [&query.package_id, &query.target_id]
                    .iter()
                    .any(|value| value.is_empty() || value.len() > 512 || value.contains('\0'))
                    || query.after.as_ref().is_some_and(|cursor| {
                        cursor.after.is_empty()
                            || cursor.after.len() > 512
                            || cursor.after.contains('\0')
                    })
                {
                    return Err(Failure::Operation(
                        "Invalid graph neighborhood query".into(),
                    ));
                }
                let package = self
                    .installed
                    .get(&query.package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if !package
                    .manifest
                    .capabilities
                    .iter()
                    .any(|value| value == "graph.neighborhood.v1")
                {
                    return Err(Failure::Operation(
                        "Package does not provide related-entity inspection".into(),
                    ));
                }
                let revision = package.revision()?;
                let identity =
                    crate::graph::identity(&query.package_id, &revision, &query.target_id)?;
                if query
                    .expected_revision
                    .as_ref()
                    .is_some_and(|expected| expected != &revision)
                    || query
                        .after
                        .as_ref()
                        .is_some_and(|cursor| cursor.identity != identity)
                {
                    return Err(Failure::Operation(
                        "Language package or graph scope changed; refresh related entities".into(),
                    ));
                }
                let package_id = query.package_id.clone();
                self.language_work(&package_id, LanguageAction::Graph(query), cancellation)
            }
            Request::InspectTargets {
                source_id,
                subtitle_revision,
                package_revision,
                target_ids,
            } => {
                if target_ids.is_empty()
                    || target_ids.len() > 6
                    || target_ids.iter().any(|id| id.is_empty() || id.len() > 512)
                    || target_ids
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != target_ids.len()
                {
                    return Err(Failure::Operation(
                        "Dictionary batch requires one to six distinct targets".into(),
                    ));
                }
                let source = self.source_record(&source_id)?;
                let package = self
                    .installed
                    .get(&source.package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if source.subtitle_revision.as_deref() != Some(subtitle_revision.as_str())
                    || package.manifest.version != source.package_version
                    || package.revision()? != package_revision
                {
                    return Err(Failure::Operation(
                        "Dictionary source or language package changed".into(),
                    ));
                }
                let package_id = source.package_id.clone();
                self.language_work(
                    &package_id,
                    LanguageAction::Summaries {
                        source: Some(source),
                        targets: target_ids,
                    },
                    cancellation,
                )
            }
            Request::TargetSummaries {
                package_id,
                package_revision,
                target_ids,
            } => {
                if target_ids.is_empty()
                    || target_ids.len() > 6
                    || target_ids.iter().any(|id| id.is_empty() || id.len() > 512)
                    || target_ids
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != target_ids.len()
                {
                    return Err(Failure::Operation(
                        "Dictionary batch requires one to six distinct targets".into(),
                    ));
                }
                let package = self
                    .installed
                    .get(&package_id)
                    .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
                if package.revision()? != package_revision {
                    return Err(Failure::Operation("Language package changed".into()));
                }
                self.language_work(
                    &package_id,
                    LanguageAction::Summaries {
                        source: None,
                        targets: target_ids,
                    },
                    cancellation,
                )
            }
            Request::ChangeClaim { change } => {
                let package_id = change.key.package_id.clone();
                self.language_work(
                    &package_id,
                    LanguageAction::Claim(change, None),
                    Cancellation::durable(),
                )
            }
            Request::InvokePlugin {
                plugin_id,
                capability,
                input,
            } => self.language_work(
                &plugin_id,
                LanguageAction::Invoke { capability, input },
                cancellation,
            ),
            Request::InstallPlugin { plugin_id } => {
                let command = self.installs.legacy_command(plugin_id);
                self.prepare_install(command)
            }
            Request::InstallPackage { command } => {
                if command.command_id.starts_with("native:") {
                    return Err(Failure::Operation(
                        "Reserved install command identity".into(),
                    ));
                }
                self.prepare_install(command)
            }
            Request::PackageInstallStatus { command_id } => Ok(Prepared::Immediate(Box::new(
                self.installs.status(&command_id, false)?,
            ))),
            Request::RemovePackage { plugin_id } => {
                Ok(Prepared::Immediate(Box::new(self.remove_package(&plugin_id)?)))
            }
            Request::CurrentPackageInstall => Ok(Prepared::Immediate(Box::new(
                self.installs.current_status()?,
            ))),
            Request::CancelPackageInstall { command_id } => Ok(Prepared::Immediate(Box::new(
                self.installs.status(&command_id, true)?,
            ))),
            Request::AvailablePackages => {
                let catalog = self
                    .catalog
                    .as_ref()
                    .ok_or_else(|| Failure::Operation("No trusted catalog configured".into()))?
                    .clone();
                Ok(Prepared::Work(GuestWork::Catalog(catalog)))
            }
            request @ (Request::ResumeSource { .. }
            | Request::AttachSubtitles { .. }
            | Request::AttachEmbeddedSubtitles { .. }) => {
                cancellation.check()?;
                let response = self.watch(request, epoch);
                cancellation.check()?;
                Ok(Prepared::Immediate(Box::new(response?)))
            }
            request @ (Request::Collection { .. }
            | Request::Managed { .. }
            | Request::PlanGoals
            | Request::StorageUsage
            | Request::Progress { .. }
            | Request::CompactHistory { .. }
            | Request::LearningDecision { .. }
            | Request::SavePlanGoal { .. }
            | Request::RemovePlanGoal { .. }
            | Request::PlanCoverage { .. }
            | Request::PrepareAssessment { .. }
            | Request::AssessmentResult { .. }
            | Request::RefreshMaterialCollection { .. }
            | Request::CreateCollectionSelection { .. }
            | Request::CollectionSelection { .. }
            | Request::CollectionSelections
            | Request::CollectionSelectionMembership { .. }
            | Request::CollectionSelectionPage { .. }
            | Request::ReleaseCollectionSelection { .. }
            | Request::Snapshot
            | Request::PlanMaterialMedia { .. }
            | Request::MaterialMedia { .. }
            | Request::Materials { .. }
            | Request::Material { .. }
            | Request::MaterialProposals { .. }
            | Request::MaterialGeneration { .. }
            | Request::MaterialGenerations { .. }
            | Request::CollectMaterialGeneration { .. }
            | Request::MaterialProposal { .. }
            | Request::SuggestMaterial { .. }
            | Request::ReviewMaterialProposal { .. }
            | Request::ReturnMaterialProposalSource { .. }
            | Request::RemoveMaterial { .. }
            | Request::MaterialEligibility { .. }
            | Request::SetCaptureExclusion { .. }
            | Request::ReturnMaterialSource { .. }
            | Request::RecentSources
            | Request::SourceWindow { .. }
            | Request::Transcript { .. }
            | Request::CuePosition { .. }
            | Request::SetSubtitleOffset { .. }
            | Request::AlignSubtitleOffset { .. }
            | Request::SetPlaybackRate { .. }
            | Request::SourceTracks { .. }
            | Request::SetAudioTrack { .. }
            | Request::SetInspectionTrigger { .. }
            | Request::SavePosition { .. }
            | Request::Knowledge { .. }
            | Request::KnowledgeEvidence { .. }
            | Request::SaveTheme { .. }
            | Request::SaveInlineLevelScale { .. }
            | Request::SaveStarCollapse { .. }) => {
                Ok(Prepared::Immediate(Box::new(self.metadata(request)?)))
            }
        }
    }
    /// Uninstalls a downloaded package and deletes the stored files no remaining package uses.
    /// In-flight work keeps its own reference to the package; new work reports it not installed.
    fn remove_package(&mut self, plugin_id: &str) -> Result<Response, Failure> {
        if self.store.managed_accounts().map_err(crate::review::storage_failure)?
            .iter().any(|account| account.required.iter().any(|p| p == plugin_id)) {
            return Err(Failure::Operation("Required by a managed account".into()));
        }
        self.policy
            .authorize(mlearn_language_host::CodeOrigin::Download)?;
        if self.installs.active()? {
            return Err(Failure::Busy);
        }
        if !self
            .store
            .remove_plugin(plugin_id)
            .map_err(|e| Failure::Operation(e.to_string()))?
            && !self.installed.contains_key(plugin_id)
        {
            return Err(Failure::Protocol("not_found", "This language package is not installed".into()));
        }
        let retired = self.installed.remove(plugin_id);
        self.package_issues.remove(plugin_id);
        self.clear_analyses();
        if let Some(retired) = retired {
            let kept: std::collections::BTreeSet<&str> = self
                .installed
                .values()
                .flat_map(|package| {
                    std::iter::once(package.manifest.code.sha256.as_str())
                        .chain(package.manifest.assets.values().map(|a| a.sha256.as_str()))
                })
                .collect();
            let owned = std::iter::once(&retired.manifest.code).chain(retired.manifest.assets.values());
            for artifact in owned.filter(|a| !kept.contains(a.sha256.as_str())) {
                let path = self.root.join("plugin-blobs").join(&artifact.sha256);
                // The removal is already committed; a file another process holds open stays as an
                // unreferenced blob that a later install of the same artifact reuses.
                if let Err(error) = std::fs::remove_file(&path)
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    eprintln!("Package file cleanup: {error}");
                }
            }
        }
        Ok(Response::PackageRemoved { plugin_id: plugin_id.into() })
    }
    pub(crate) fn prepare_install(
        &self,
        command: mlearn_core::PackageInstallCommand,
    ) -> Result<Prepared, Failure> {
        self.policy
            .authorize(mlearn_language_host::CodeOrigin::Download)?;
        if !command.command_id.starts_with("native:")
            && let Some(receipt) = self
                .store
                .install_receipt(&command)
                .map_err(|e| Failure::Operation(e.to_string()))?
        {
            return Ok(Prepared::Immediate(Box::new(receipt)));
        }
        let catalog = self
            .catalog
            .as_ref()
            .ok_or_else(|| {
                Failure::Operation("No trusted desktop plugin catalog configured".into())
            })?
            .clone();
        let plugin_id = command.plugin_id.clone();
        match self.installs.begin(command)? {
            crate::packages::InstallStart::Started(transfer) => {
                Ok(Prepared::Work(GuestWork::Install {
                    root: self.root.clone(),
                    catalog,
                    plugin_id,
                    transfer,
                }))
            }
            crate::packages::InstallStart::Replay(response) => Ok(Prepared::Immediate(response)),
        }
    }
    pub(crate) fn language_work(
        &self,
        package_id: &str,
        action: LanguageAction,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        let package = self
            .installed
            .get(package_id)
            .ok_or_else(|| {
                Failure::Operation(
                    "Language package unavailable; install its compatible version and retry".into(),
                )
            })?
            .clone();
        Ok(Prepared::Work(GuestWork::Language(Box::new(
            LanguageWork {
                package,
                cancellation,
                action,
            },
        ))))
    }
}
