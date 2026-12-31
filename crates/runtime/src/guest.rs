use crate::{
    Installed,
    analysis::AnalysisInput,
    catalog::CatalogClient,
    execution::{Cancellation, Failure},
    guest_gate::GuestGate,
};
use mlearn_core::{AnalyzedToken, DictionaryResult, ItemSummary, Response, SourceRecord};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc};

pub(super) enum Prepared {
    Immediate(Box<Response>),
    Work(GuestWork),
}
pub(super) enum GuestWork {
    Review(Box<crate::review::ReviewWork>),
    Learner(Box<crate::learning_decision::LearnerWork>),
    Language(Box<LanguageWork>),
    Install {
        root: PathBuf,
        catalog: Arc<CatalogClient>,
        guest: Arc<GuestGate>,
        plugin_id: String,
        transfer: crate::packages::InstallTransfer,
    },
    Catalog(Arc<CatalogClient>),
}
pub(super) struct LanguageWork {
    pub package: Installed,
    pub cancellation: Cancellation,
    pub action: LanguageAction,
}
pub(super) enum LanguageAction {
    ReviewCapture {
        command: Box<mlearn_core::ReviewCommand>,
        admission: Box<mlearn_core::ReviewAdmission>,
    },
    EditMaterial(Box<mlearn_core::MaterialEdit>),
    Capture {
        inputs: Vec<crate::capture::CaptureInput>,
        delivery: crate::capture::CaptureDelivery,
    },
    Open {
        path: String,
    },
    OpenDocument {
        root: PathBuf,
        path: String,
    },
    OpenImageCollection {
        root: PathBuf,
        paths: Vec<String>,
        title: String,
    },
    SelectSourceLanguage {
        source_id: String,
    },
    SelectDocumentLanguage {
        source_id: String,
    },
    Describe,
    LookUp(crate::items::Met),
    /// The word it is about, and the one its panel was opened from.
    Tap(Box<mlearn_core::Tap>, Vec<crate::items::Met>),
    SourcePractice(Vec<mlearn_core::SourcePracticeTarget>),
    AuthoredPreview(Box<mlearn_core::Material>),
    Related(crate::items::Met, Option<String>),
    /// A video source window checks its subtitle/package identity on completion; without one the
    /// package revision alone scopes the result.
    Summaries {
        source: Option<SourceRecord>,
        targets: Vec<crate::items::Met>,
    },
    PostprocessOcr(mlearn_core::OcrPage),
    Analyze(AnalysisInput),
    Invoke {
        capability: String,
        input: Value,
    },
}
pub(super) enum GuestOutput {
    Validation(mlearn_core::package::CheckResult),
    Review(Box<crate::review::ReviewReady>),
    Learner(Box<Response>),
    Capture(Vec<Result<(), String>>),
    Open,
    Document(Box<crate::document_import::PreparedDocument>),
    Description(Arc<mlearn_core::package::Description>),
    Item(Arc<mlearn_core::package::Item>),
    SourcePractice(Vec<mlearn_core::TargetPracticeItem>),
    AuthoredPreview(Box<mlearn_core::AuthoredPracticePreview>),
    Related(Box<crate::lookup::Near>),
    Dictionary(Vec<DictionaryResult>),
    Analysis(Option<Vec<Vec<AnalyzedToken>>>),
    Plugin(Value),
    OcrRegions(Vec<mlearn_core::OcrRegion>),
    Installed(Option<Installed>),
    Catalog(Vec<crate::catalog::Manifest>),
}
impl GuestWork {
    pub fn run(&self) -> Result<GuestOutput, Failure> {
        match self {
            Self::Review(work) => Ok(GuestOutput::Review(Box::new(work.run()?))),
            Self::Learner(work) => Ok(GuestOutput::Learner(Box::new(work.run()?))),
            Self::Language(work) => {
                work.cancellation.check()?;
                let output = match &work.action {
                    LanguageAction::ReviewCapture { command, admission } => {
                        GuestOutput::Validation(work.validate_review_response(command, admission)?)
                    }
                    LanguageAction::OpenImageCollection { root, paths, title } => {
                        work.language()?;
                        GuestOutput::Document(Box::new(crate::document_import::prepare_images(
                            root,
                            paths,
                            title,
                            &work.package.manifest.id,
                            &work.package.manifest.version,
                            &work.cancellation,
                        )?))
                    }
                    LanguageAction::PostprocessOcr(page) => GuestOutput::OcrRegions(
                        serde_json::from_value(work.invoke(
                            "image.ocr.postprocess.v1",
                            serde_json::json!({"page":page}),
                        )?)
                        .map_err(|error| Failure::Operation(error.to_string()))?,
                    ),
                    LanguageAction::OpenDocument { root, path } => {
                        work.language()?;
                        GuestOutput::Document(Box::new(crate::document_import::prepare(
                            root,
                            path,
                            &work.package.manifest.id,
                            &work.package.manifest.version,
                            &work.cancellation,
                        )?))
                    }
                    LanguageAction::EditMaterial(command) => {
                        let target = command.content.target_id.as_deref().ok_or_else(|| {
                            Failure::Operation("Missing edited target identity".into())
                        })?;
                        let item = work.item(target)?;
                        if let Some(sense) = &command.content.sense
                            && !item.senses.contains(sense)
                        {
                            return Err(Failure::Operation(
                                "Selected dictionary sense changed; inspect the item again".into(),
                            ));
                        }
                        GuestOutput::Item(item)
                    }
                    LanguageAction::Capture { inputs, .. } => {
                        GuestOutput::Capture(work.check_capture_targets(inputs))
                    }
                    LanguageAction::Open { .. }
                    | LanguageAction::SelectSourceLanguage { .. }
                    | LanguageAction::SelectDocumentLanguage { .. } => {
                        work.language()?;
                        GuestOutput::Open
                    }
                    LanguageAction::Describe => GuestOutput::Description(work.language()?),
                    LanguageAction::LookUp(met) => {
                        GuestOutput::Item(work.items(std::slice::from_ref(met))?.remove(0))
                    }
                    LanguageAction::Tap(_, met) => GuestOutput::Item(work.items(met)?.remove(0)),
                    LanguageAction::SourcePractice(targets) => {
                        GuestOutput::SourcePractice(work.source_practice(targets)?)
                    }
                    LanguageAction::AuthoredPreview(material) => {
                        GuestOutput::AuthoredPreview(Box::new(work.authored_preview(material)?))
                    }
                    LanguageAction::Related(met, after) => {
                        GuestOutput::Related(Box::new(work.near(met, after.as_ref())?))
                    }
                    LanguageAction::Summaries { targets, .. } => {
                        let mut items = Vec::new();
                        for target in targets {
                            work.cancellation.check()?;
                            items.push(match work.items(std::slice::from_ref(target)) {
                                Ok(found) => DictionaryResult::Available {
                                    summary: ItemSummary::new(&found[0], &*work.language()?),
                                },
                                Err(Failure::Cancelled) => return Err(Failure::Cancelled),
                                Err(error) => DictionaryResult::Unavailable {
                                    target_id: target.item.to_string(),
                                    message: error.to_string().chars().take(256).collect(),
                                },
                            });
                        }
                        GuestOutput::Dictionary(items)
                    }
                    LanguageAction::Analyze(input) => GuestOutput::Analysis(input.analyze(work)?),
                    LanguageAction::Invoke { capability, input } => {
                        GuestOutput::Plugin(work.invoke(capability, input.clone())?)
                    }
                };
                work.cancellation.check()?;
                Ok(output)
            }
            Self::Install {
                root,
                catalog,
                guest,
                plugin_id,
                transfer,
            } => Ok(GuestOutput::Installed(Some(crate::packages::install(
                root, catalog, guest, plugin_id, transfer,
            )?))),
            Self::Catalog(catalog) => Ok(GuestOutput::Catalog(catalog.manifests()?)),
        }
    }
    pub fn finish(&self, result: Result<Response, Failure>) -> Result<Response, Failure> {
        match self {
            Self::Install { transfer, .. } => transfer.finish(result),
            Self::Language(_) | Self::Review(_) | Self::Learner(_) | Self::Catalog(_) => result,
        }
    }
    pub fn capability(&self) -> &str {
        match self {
            Self::Review(_) => "ask",
            Self::Learner(_) => "learner",
            Self::Language(work) => match &work.action {
                LanguageAction::ReviewCapture { .. } => "check",
                LanguageAction::AuthoredPreview(_) | LanguageAction::SourcePractice(_) => "ask",
                LanguageAction::Analyze(_) => "read",
                LanguageAction::LookUp(_)
                | LanguageAction::Tap(..)
                | LanguageAction::Related(..)
                | LanguageAction::EditMaterial(_)
                | LanguageAction::Capture { .. }
                | LanguageAction::Summaries { .. } => "links",
                LanguageAction::OpenDocument { .. }
                | LanguageAction::OpenImageCollection { .. } => "document.parse",
                LanguageAction::PostprocessOcr(_) => "image.ocr.postprocess.v1",
                LanguageAction::Open { .. }
                | LanguageAction::SelectSourceLanguage { .. }
                | LanguageAction::SelectDocumentLanguage { .. }
                | LanguageAction::Describe => "describe",
                LanguageAction::Invoke { capability, .. } => capability,
            },
            Self::Install { .. } => "package.install",
            Self::Catalog(_) => "package.catalog",
        }
    }
}
#[path = "completion.rs"]
mod completion;
#[path = "preparation.rs"]
mod preparation;
