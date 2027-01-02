mod analysis;
mod anki_background;
mod anki_connect;
#[cfg(test)]
mod anki_connect_tests;
mod anki_rows;
mod backup;
#[cfg(test)]
mod backup_tests;
mod calls;
mod capture;
pub mod catalog;
mod changes;
mod collection;
mod conversation;
mod conversation_execution;
mod conversation_provider;
mod device_files;
mod device_relay;
mod devices;
mod document;
mod document_import;
mod document_projection;
mod document_recovery;
mod document_transport;
mod exchange;
mod exchange_anki;
mod exchange_archive;
mod exchange_export;
mod exchange_source;
mod exchange_write;
mod execution;
mod files;
mod guest;
mod guest_gate;
mod imported;
mod items;
mod language;
mod learner;
mod learning_decision;
mod linguistic;
mod log;
mod lookup;
mod managed;
mod material;
mod material_bulk;
mod material_generation;
mod material_media;
mod material_proposal;
mod material_source;
mod media_file;
mod media_format;
mod media_import;
mod media_recovery;
mod media_tracks;
mod meet;
pub mod native_ocr;
#[cfg(test)]
mod native_test_profile;
mod ocr;
pub mod ocr_package;
#[cfg(test)]
mod ocr_package_tests;
mod ocr_source;
mod operation_leases;
mod packages;
mod places;
mod plan;
mod review;
mod source_file;
mod speech;
#[cfg(test)]
mod speech_tests;
mod watch;
mod watch_together;
mod watch_together_transport;
pub use backup::ProfileProblem;
use catalog::verify_artifact;
use catalog::{CatalogClient, CatalogTrust, Manifest};
pub use changes::Changes;
pub use execution::RuntimeExecutor;
pub use log::logged;
use mlearn_core::PROTOCOL_VERSION;
use mlearn_core::{PackageIssue, PackageSummary, Request, Response, Snapshot, Topic};
use mlearn_language_host::{CodeOrigin, CodePolicy, CompiledPlugin};
use mlearn_storage::{ProfileStore, StorageError};
pub use operation_leases::{BoundedReadError, told};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct BundledPackage {
    pub manifest: Manifest,
    pub code: Vec<u8>,
    pub assets: BTreeMap<String, std::borrow::Cow<'static, [u8]>>,
}
#[derive(Clone)]
struct Installed {
    manifest: Manifest,
    compiled: Arc<CompiledPlugin>,
    items: Arc<items::Items>,
}
impl Installed {
    fn offers(&self, capability: &str) -> bool {
        self.manifest.capabilities.iter().any(|c| c == capability)
    }
    fn revision(&self) -> Result<String, execution::Failure> {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(&self.manifest)
            .map_err(|e| execution::Failure::Operation(e.to_string()))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

/// Independent of Tauri, Expo and React. Native hosts use RuntimeExecutor.
pub struct Runtime {
    learner: learner::LearnerWorker,
    guest: Arc<guest_gate::GuestGate>,
    store: ProfileStore,
    cancellation: Arc<std::sync::atomic::AtomicU64>,
    root: PathBuf,
    policy: CodePolicy,
    catalog: Option<Arc<CatalogClient>>,
    installs: Arc<packages::InstallOwner>,
    changes: Changes,
    installed: BTreeMap<String, Installed>,
    package_issues: BTreeMap<String, PackageIssue>,
    analysis_cache: std::collections::VecDeque<(String, Vec<Vec<mlearn_core::AnalyzedToken>>)>,
    passage_edges: std::collections::VecDeque<(String, analysis::PassageEdges)>,
    ocr_admission: Option<(String, u64)>,
    review_validations: BTreeMap<String, std::sync::Weak<std::sync::atomic::AtomicU64>>,
}
fn summary(manifest: &Manifest) -> PackageSummary {
    PackageSummary {
        id: manifest.id.clone(),
        display_name: manifest.display_name.clone(),
        writing: manifest.writing.clone(),
        version: manifest.version.clone(),
        capabilities: manifest.capabilities.clone(),
    }
}
impl Runtime {
    pub fn open(
        root: &Path,
        policy: CodePolicy,
        trust: Option<CatalogTrust>,
        bundled: Vec<BundledPackage>,
    ) -> Result<Self, String> {
        if policy == CodePolicy::MobileBundled && trust.is_some() {
            return Err("Mobile executable catalogs are prohibited".into());
        }
        if !bundled.is_empty() {
            policy.authorize(CodeOrigin::Bundle)?;
        }
        std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
        log::open(root);
        let mut store =
            ProfileStore::open(&root.join("profile.sqlite3")).map_err(|e| e.to_string())?;
        backup::settle(&mut store).map_err(|error| error.to_string())?;
        let catalog = trust.map(CatalogClient::new).transpose()?.map(Arc::new);
        let guest = Arc::default();
        let changes = Changes::default();
        let told = changes.clone();
        store.on_change(move |topic| told.tell(topic));
        let mut runtime = Self {
            learner: learner::LearnerWorker::start(root, Arc::clone(&guest)),
            guest,
            store,
            cancellation: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            root: root.into(),
            policy,
            catalog,
            installs: Arc::new(packages::InstallOwner::new(&changes, Topic::PackageInstall)),
            changes,
            installed: BTreeMap::new(),
            package_issues: BTreeMap::new(),
            analysis_cache: std::collections::VecDeque::new(),
            passage_edges: std::collections::VecDeque::new(),
            ocr_admission: None,
            review_validations: BTreeMap::new(),
        };
        if policy == CodePolicy::DesktopDownloaded {
            for (id, stored) in runtime
                .store
                .package_manifests()
                .map_err(|e| e.to_string())?
            {
                let restored = (|| -> Result<Installed, String> {
                    let manifest: Manifest =
                        serde_json::from_str(&stored).map_err(|e| e.to_string())?;
                    manifest.validate()?;
                    if manifest.id != id {
                        return Err("Stored package identity does not match its manifest".into());
                    }
                    let code = packages::read_blob(root, &manifest.code)?;
                    let compiled = Arc::new(packages::compile(root, &manifest, &code)?);
                    Ok(Installed {
                        manifest,
                        compiled,
                        items: Arc::default(),
                    })
                })();
                match restored {
                    Ok(installed) => {
                        runtime.installed.insert(id, installed);
                    }
                    Err(message) => {
                        let failure = log::logged("package", &message);
                        let stored = serde_json::from_str::<serde_json::Value>(&stored);
                        let name = stored.ok().and_then(|manifest| {
                            manifest["displayName"].as_str().map(str::to_owned)
                        });
                        let package_id = id.clone();
                        let issue = PackageIssue {
                            package_id,
                            name,
                            failure,
                        };
                        runtime.package_issues.insert(id, issue);
                    }
                }
            }
        }
        let mut bundled_ids = std::collections::BTreeSet::new();
        for plugin in bundled {
            let id = plugin.manifest.id.clone();
            let name = plugin.manifest.display_name.clone();
            if !bundled_ids.insert(id.clone()) {
                return Err("Duplicate bundled plugin id".into());
            }
            let restored = (|| -> Result<Installed, String> {
                plugin.manifest.validate()?;
                verify_artifact(&plugin.manifest.code, &plugin.code)?;
                for (key, artifact) in &plugin.manifest.assets {
                    let bytes = plugin.assets.get(key).ok_or("Bundled asset missing")?;
                    packages::write_blob(root, artifact, bytes)?;
                }
                let compiled = Arc::new(packages::compile(root, &plugin.manifest, &plugin.code)?);
                Ok(Installed {
                    manifest: plugin.manifest,
                    compiled,
                    items: Arc::default(),
                })
            })();
            match restored {
                Ok(installed) => {
                    runtime.installed.insert(id, installed);
                }
                Err(message) => {
                    let failure = log::logged("package", &message);
                    let package_id = id.clone();
                    let issue = PackageIssue {
                        package_id,
                        name,
                        failure,
                    };
                    runtime.package_issues.insert(id, issue);
                }
            }
        }
        runtime
            .recover_material_media()
            .map_err(|error| error.to_string())?;
        runtime
            .recover_document_files()
            .map_err(|error| error.to_string())?;
        if let Err(error) = backup::tidy(&runtime) {
            eprintln!("Old restore copies were not cleared: {error}");
        }
        runtime
            .settle_learning_language()
            .map_err(|error| error.to_string())?;
        runtime.learner.learner.wake(Some(&runtime.installed));
        Ok(runtime)
    }
    /// The first language that is installed is the one being learned until the learner chooses.
    fn settle_learning_language(&mut self) -> Result<(), StorageError> {
        if self.store.view_preferences()?.learning_language.is_some() {
            return Ok(());
        }
        let first = self.installed.values().find(|package| {
            summary(&package.manifest)
                .capabilities
                .iter()
                .any(|c| c == "read")
        });
        match first {
            Some(package) => self.store.save_learning_language(&package.manifest.id),
            None => Ok(()),
        }
    }
    fn view_preferences(&self) -> Result<Response, execution::Failure> {
        let preferences = self
            .store
            .view_preferences()
            .map_err(|e| execution::Failure::Operation(e.to_string()))?;
        Ok(Response::ViewPreferences { preferences })
    }
    /// Who tells that something changed, for owners that a host keeps beside the runtime.
    pub fn changes(&self) -> Changes {
        self.changes.clone()
    }
    pub fn cancellation_handle(&self) -> Arc<std::sync::atomic::AtomicU64> {
        self.cancellation.clone()
    }
    /// Runs one request to its end, with the same preparation and completion as native hosts.
    pub fn execute(&mut self, request: &str) -> String {
        let response = execution::encode(execution::parse(request).and_then(|request| {
            let epoch = self.cancellation.load(std::sync::atomic::Ordering::Relaxed);
            match self.prepare(request, epoch)? {
                guest::Prepared::Immediate(response) => Ok(*response),
                guest::Prepared::Work(work) => {
                    let result = (|| {
                        let mut output = work.run()?;
                        #[cfg(test)]
                        watch::source_execution_tests::hold_guest_result(work.capability());
                        let (response, retired) = self.complete(&work, &mut output)?;
                        drop(retired);
                        Ok(response)
                    })();
                    self.finish_work(&work, result)
                }
            }
        }));
        self.learner.learner.wake(None);
        response
    }
    fn finish_work(
        &mut self,
        work: &guest::GuestWork,
        result: Result<Response, execution::Failure>,
    ) -> Result<Response, execution::Failure> {
        let result = work.finish(result);
        if let (guest::GuestWork::Install { transfer, .. }, Err(error)) = (work, &result) {
            let command = transfer.command()?;
            if !command.command_id.starts_with("native:") {
                let response = execution::error_response(error);
                self.store.record_install_failure(&command, &response)?;
                // What is kept and what is shown are one failure, with one number in the log.
                if let Response::Error { failure, .. } = response {
                    return Err(failure.into());
                }
            }
        }
        result
    }
    fn metadata(&mut self, request: Request) -> Result<Response, execution::Failure> {
        use execution::Failure;
        match request {
            request @ (Request::PlanGoals
            | Request::SavePlanGoal { .. }
            | Request::RemovePlanGoal { .. }
            | Request::PlanCoverage { .. }
            | Request::PrepareAssessment { .. }
            | Request::AssessmentResult { .. }) => self.plan(request),
            Request::Progress { query } => {
                if let Some(scope) = &query.scope {
                    if scope.list == mlearn_core::CollectionList::Knowledge
                        && scope
                            .package_id
                            .as_ref()
                            .is_none_or(|id| !self.installed.contains_key(id))
                    {
                        return Err(Failure::Operation(
                            "Install the selected language package".into(),
                        ));
                    }
                    self.refresh_item_lists(scope)?;
                }
                Ok(Response::Progress {
                    page: self
                        .store
                        .progress(&query)
                        .map_err(|e| Failure::Operation(e.to_string()))?,
                })
            }
            Request::StorageUsage => {
                let mut seen = std::collections::BTreeSet::new();
                let mut bytes = 0_u64;
                for package in self.installed.values() {
                    let manifest = &package.manifest;
                    let code =
                        (self.policy == CodePolicy::DesktopDownloaded).then_some(&manifest.code);
                    for artifact in code.into_iter().chain(manifest.assets.values()) {
                        if seen.insert(&artifact.sha256) {
                            bytes = bytes.checked_add(artifact.byte_length as u64).ok_or_else(
                                || Failure::Operation("Package size overflow".into()),
                            )?;
                        }
                    }
                }
                Ok(Response::StorageUsage {
                    categories: self
                        .store
                        .storage_usage(bytes)
                        .map_err(|e| Failure::Operation(e.to_string()))?,
                })
            }
            Request::Collection { query } => self.collection_query(query, false),
            Request::RefreshMaterialCollection { query } => self.collection_query(query, true),
            Request::CreateCollectionSelection { command } => {
                self.create_collection_selection(command)
            }
            Request::CollectionSelection { id } => Ok(Response::CollectionSelection {
                selection: self
                    .store
                    .collection_selection(&id)
                    .map_err(|error| Failure::Operation(error.to_string()))?,
            }),
            Request::CollectionSelections => Ok(Response::CollectionSelections {
                selections: self
                    .store
                    .collection_selections()
                    .map_err(|error| Failure::Operation(error.to_string()))?,
            }),
            Request::CollectionSelectionMembership {
                id,
                package_id,
                list,
                items,
            } => Ok(Response::CollectionSelectionMembership {
                items: self
                    .store
                    .collection_selection_membership(&id, package_id.as_deref(), list, &items)
                    .map_err(|error| Failure::Operation(error.to_string()))?,
                id,
            }),
            Request::CollectionSelectionPage { id, after } => {
                Ok(Response::CollectionSelectionPage {
                    page: self
                        .store
                        .collection_selection_page(&id, after.as_deref())
                        .map_err(|error| Failure::Operation(error.to_string()))?,
                    id,
                })
            }
            Request::ReleaseCollectionSelection { id } => {
                self.store
                    .release_collection_selection(&id)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                Ok(Response::CollectionSelectionReleased { id })
            }
            Request::Snapshot => {
                let (revision, theme) = self
                    .store
                    .preferences()
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                Ok(Response::Snapshot {
                    snapshot: Snapshot {
                        protocol_version: PROTOCOL_VERSION,
                        revision,
                        theme,
                        view_preferences: Some(
                            self.store
                                .view_preferences()
                                .map_err(|e| Failure::Operation(e.to_string()))?,
                        ),
                        code_policy: self.policy.label().into(),
                        catalog_configured: self.catalog.is_some(),
                        installed_packages: self
                            .installed
                            .values()
                            .map(|p| summary(&p.manifest))
                            .collect(),
                        package_issues: self.package_issues.values().cloned().collect(),
                    },
                })
            }
            Request::SaveTheme {
                document,
                expected_revision,
                command_id,
            } => {
                let revision = self
                    .store
                    .save_theme(&document, expected_revision, &command_id)
                    .map_err(execution::declined)?;
                Ok(Response::Saved { revision })
            }
            Request::SaveInlineLevelScale {
                scale_id,
                language_default,
                expected_revision,
                command_id,
            } => {
                if language_default && scale_id.is_some() {
                    return Err(Failure::Declined(
                        "A language default carries no scale".into(),
                    ));
                }
                let saved = if language_default {
                    self.store
                        .reset_inline_level_scale(expected_revision, &command_id)
                } else {
                    self.store.save_inline_level_scale(
                        scale_id.as_deref(),
                        expected_revision,
                        &command_id,
                    )
                };
                let revision = saved.map_err(execution::declined)?;
                Ok(Response::Saved { revision })
            }
            Request::ChooseLearningLanguage { package_id } => {
                if !self.installed.contains_key(&package_id) {
                    return Err(Failure::Told(mlearn_core::Failure::Missing {
                        what: mlearn_core::Thing::Package,
                    }));
                }
                self.store
                    .save_learning_language(&package_id)
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                self.view_preferences()
            }
            Request::ChooseInterfaceLanguage { language } => {
                self.store
                    .save_interface_language(language.as_deref())
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                self.view_preferences()
            }
            Request::KeepFailure { sentence } => Err(log::logged("client", &sentence).into()),
            Request::ShowWordMark {
                environment,
                mark,
                shown,
            } => {
                self.store
                    .save_word_mark(environment, mark, shown)
                    .map_err(execution::declined)?;
                self.view_preferences()
            }
            Request::ShowPageRail { shown } => {
                self.store
                    .save_page_rail(shown)
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                self.view_preferences()
            }
            Request::SaveStarCollapse {
                collapse,
                expected_revision,
                command_id,
            } => {
                let revision = self
                    .store
                    .save_star_collapse(collapse, expected_revision, &command_id)
                    .map_err(execution::declined)?;
                Ok(Response::Saved { revision })
            }
            request @ (Request::MaterialProposals { .. }
            | Request::MaterialGeneration { .. }
            | Request::MaterialGenerations { .. }
            | Request::CollectMaterialGeneration { .. }
            | Request::MaterialProposal { .. }
            | Request::SuggestMaterial { .. }
            | Request::ReviewMaterialProposal { .. }
            | Request::ReturnMaterialProposalSource { .. }) => self.material_proposal_metadata(
                request,
                self.cancellation.load(std::sync::atomic::Ordering::Relaxed),
            ),
            request @ (Request::Materials { .. }
            | Request::PlanMaterialMedia { .. }
            | Request::MaterialMedia { .. }
            | Request::Material { .. }
            | Request::UpdateMaterial { .. }
            | Request::RemoveMaterial { .. }
            | Request::MaterialEligibility { .. }
            | Request::SetCaptureExclusion { .. }
            | Request::ReturnMaterialSource { .. }) => self.material_metadata(
                request,
                self.cancellation.load(std::sync::atomic::Ordering::Relaxed),
            ),
            request => self.watch(
                request,
                self.cancellation.load(std::sync::atomic::Ordering::Relaxed),
            ),
        }
    }
}
