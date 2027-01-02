use crate::{
    Installed, Runtime,
    execution::{Failure, declined},
    guest::{GuestOutput, GuestWork, LanguageAction},
};
use mlearn_core::{Request, Response};
use std::sync::Arc;

impl Runtime {
    pub(crate) fn complete(
        &mut self,
        work: &GuestWork,
        output: &mut GuestOutput,
    ) -> Result<(Response, Option<Installed>), Failure> {
        self.learn_names()?;
        match work {
            GuestWork::Review(work) => {
                let GuestOutput::Review(ready) = output else {
                    return Err(Failure::Operation("Missing Review question result".into()));
                };
                Ok((self.complete_review(work, ready)?, None))
            }
            GuestWork::Learner(_) => {
                let GuestOutput::Learner(response) = output else {
                    return Err(Failure::Operation("Missing learner result".into()));
                };
                Ok((response.as_ref().clone(), None))
            }
            GuestWork::Language(work) => {
                if let LanguageAction::ReviewCapture { command, .. } = &work.action
                    && let Some(commit) = self.store.review_receipt(command).map_err(declined)?
                {
                    return Ok((Response::Review { commit }, None));
                }
                work.cancellation.check()?;
                let current = self
                    .installed
                    .get(&work.package.manifest.id)
                    .ok_or(Failure::Cancelled)?;
                if current.manifest.version != work.package.manifest.version
                    || !Arc::ptr_eq(&current.compiled, &work.package.compiled)
                {
                    return Err(Failure::Cancelled);
                }
                if let LanguageAction::Analyze(input) = &work.action {
                    self.validate_analysis_source(input)?;
                }
                let source = match &work.action {
                    LanguageAction::Summaries { source, .. } => source.as_ref(),
                    _ => None,
                };
                if let Some(source) = source {
                    let current = self.source_record(&source.id)?;
                    if current.id != source.id
                        || current.media_revision != source.media_revision
                        || current.subtitle_revision != source.subtitle_revision
                        || current.package_id != source.package_id
                        || current.package_version != source.package_version
                        || current.subtitle_offset_ms != source.subtitle_offset_ms
                    {
                        return Err(Failure::Cancelled);
                    }
                }
                let response = match (&work.action, output) {
                    (
                        LanguageAction::ReviewCapture { command, admission },
                        GuestOutput::Validation(output),
                    ) => self.complete_review_capture(work, command, admission, output)?,
                    (
                        LanguageAction::OpenDocument { .. }
                        | LanguageAction::OpenImageCollection { .. },
                        GuestOutput::Document(prepared),
                    ) => {
                        prepared.publish(&self.root, &work.cancellation)?;
                        let projection = &prepared.projection;
                        let mut source = self
                            .store
                            .import_document(
                                &projection.record,
                                &projection.blocks,
                                &projection.contents,
                                &projection.resources,
                            )
                            .map_err(|error| Failure::Operation(error.to_string()))?;
                        prepared.committed();
                        if source.package_id != work.package.manifest.id
                            || source.package_version != work.package.manifest.version
                        {
                            source = self
                                .store
                                .set_document_language(
                                    &source.id,
                                    &work.package.manifest.id,
                                    &work.package.manifest.version,
                                )
                                .map_err(|error| Failure::Operation(error.to_string()))?;
                            self.forget_analyses(&source.id);
                        }
                        Response::Document {
                            window: self.document_window(&source.id, source.position.as_ref())?,
                        }
                    }
                    (LanguageAction::PostprocessOcr(page), GuestOutput::OcrRegions(regions)) => {
                        Response::OcrPage {
                            page: self
                                .store
                                .project_ocr(
                                    page,
                                    regions,
                                    &mlearn_core::OcrPackageProjection {
                                        package_id: work.package.manifest.id.clone(),
                                        package_version: work.package.manifest.version.clone(),
                                        package_revision: work.package.revision()?,
                                    },
                                )
                                .map_err(|error| Failure::Operation(error.to_string()))?,
                        }
                    }
                    (LanguageAction::EditMaterial(command), GuestOutput::Item(_)) => {
                        Response::MaterialWritten {
                            outcome: self.write_material_edit(command)?,
                        }
                    }
                    (
                        LanguageAction::Capture { inputs, delivery },
                        GuestOutput::Capture(checks),
                    ) => {
                        self.complete_material_capture(inputs, std::mem::take(checks), *delivery)?
                    }
                    (LanguageAction::SelectSourceLanguage { source_id }, GuestOutput::Open) => {
                        let mut source = self.source_record(source_id)?;
                        source.package_id = work.package.manifest.id.clone();
                        source.package_version = work.package.manifest.version.clone();
                        let window = self.window(source.clone(), source.position_ms)?;
                        self.store
                            .save_source(&source)
                            .map_err(|e| Failure::Operation(e.to_string()))?;
                        self.forget_analyses(source_id);
                        Response::Source { window }
                    }
                    (LanguageAction::SelectDocumentLanguage { source_id }, GuestOutput::Open) => {
                        let source = self
                            .store
                            .set_document_language(
                                source_id,
                                &work.package.manifest.id,
                                &work.package.manifest.version,
                            )
                            .map_err(|error| Failure::Operation(error.to_string()))?;
                        self.forget_analyses(source_id);
                        Response::Document {
                            window: self.document_window(source_id, source.position.as_ref())?,
                        }
                    }
                    (LanguageAction::Open { path }, GuestOutput::Open) => {
                        let response = self.watch(
                            Request::OpenSource {
                                path: path.clone(),
                                package_id: work.package.manifest.id.clone(),
                            },
                            work.cancellation.epoch,
                        );
                        work.cancellation.check()?;
                        response?
                    }
                    (LanguageAction::Describe, GuestOutput::Description(description)) => {
                        Response::Language {
                            description: Box::new(description.as_ref().clone()),
                        }
                    }
                    (LanguageAction::LookUp(_), GuestOutput::Item(item)) => Response::Item {
                        item: Box::new(self.known_item(&work.package, item)?),
                    },
                    (LanguageAction::Tap(tap, _), GuestOutput::Item(item)) => Response::Item {
                        item: Box::new(self.complete_tap(tap, &work.package, item)?),
                    },
                    (LanguageAction::Related(..), GuestOutput::Related(near)) => {
                        Response::Related {
                            page: Box::new(self.complete_related(&work.package, near)?),
                        }
                    }
                    (LanguageAction::WordSync(query, _), GuestOutput::WordSync(words)) => {
                        let learner = &self.learner.learner;
                        learner.refresh()?;
                        let now = crate::exchange_write::now_ms();
                        let worth =
                            |words: &[mlearn_storage::SyncWord]| learner.worth_asking(words, now);
                        let words = std::mem::take(words);
                        let items = self.store.word_sync_candidates(query, words, &worth);
                        Response::WordSync {
                            items: items.map_err(declined)?,
                        }
                    }
                    (LanguageAction::SourcePractice(_), GuestOutput::SourcePractice(items)) => {
                        self.validate_item_practice(
                            items,
                            &[mlearn_core::history::ScaffoldKind::Source],
                        )?;
                        Response::SourcePractice {
                            items: std::mem::take(items),
                        }
                    }
                    (
                        LanguageAction::MaterialPreview(material),
                        GuestOutput::MaterialPreview(preview),
                    ) => {
                        let current = self
                            .store
                            .review_practice_materials(&[mlearn_core::PracticeItem {
                                material_id: material.id.clone(),
                                source: None,
                            }])
                            .map_err(declined)?
                            .pop()
                            .ok_or_else(|| Failure::Operation("Material is unavailable".into()))?;
                        if current.revision != material.revision {
                            return Err(Failure::Operation(
                                "Material changed during the preview of its questions".into(),
                            ));
                        }
                        Response::MaterialPracticePreview {
                            preview: preview.as_ref().clone(),
                        }
                    }
                    (
                        LanguageAction::Summaries { source: None, .. },
                        GuestOutput::Dictionary(items),
                    ) => Response::ItemSummaries {
                        package_id: work.package.manifest.id.clone(),
                        package_revision: work.package.revision()?,
                        items: items.clone(),
                    },
                    (
                        LanguageAction::Summaries {
                            source: Some(source),
                            ..
                        },
                        GuestOutput::Dictionary(items),
                    ) => Response::Dictionary {
                        batch: mlearn_core::DictionaryBatch {
                            source_id: source.id.clone(),
                            subtitle_revision: source
                                .subtitle_revision
                                .clone()
                                .ok_or(Failure::Cancelled)?,
                            package_id: source.package_id.clone(),
                            package_version: source.package_version.clone(),
                            package_revision: work.package.revision()?,
                            items: items.clone(),
                        },
                    },
                    (LanguageAction::Analyze(input), GuestOutput::Analysis(tokens)) => {
                        self.complete_analysis(input, tokens, &work.cancellation)?
                    }
                    (LanguageAction::Invoke { .. }, GuestOutput::Plugin(value)) => {
                        Response::PluginResult {
                            output: value.clone(),
                        }
                    }
                    _ => {
                        return Err(Failure::Operation(
                            "Guest result does not match prepared action".into(),
                        ));
                    }
                };
                Ok((response, None))
            }
            GuestWork::Install { transfer, .. } => {
                let command = transfer.command()?;
                transfer.commit(|| {
                    let GuestOutput::Installed(pending) = output else {
                        return Err(Failure::Operation(
                            "Missing installed package result".into(),
                        ));
                    };
                    let installed = pending.as_ref().ok_or_else(|| {
                        Failure::Operation("Installed package already committed".into())
                    })?;
                    let package = crate::summary(&installed.manifest);
                    let manifest = serde_json::to_string(&installed.manifest)
                        .map_err(|e| Failure::Operation(e.to_string()))?;
                    if command.command_id.starts_with("native:") {
                        self.store
                            .activate_package(&installed.manifest.id, &manifest)
                    } else {
                        self.store
                            .activate_package_command(&command, &manifest, package.clone())
                    }
                    .map_err(|e| Failure::Operation(e.to_string()))?;
                    let installed = pending.take().ok_or_else(|| {
                        Failure::Operation("Installed package already committed".into())
                    })?;
                    self.package_issues.remove(&installed.manifest.id);
                    let retired = self
                        .installed
                        .insert(installed.manifest.id.clone(), installed);
                    if let Err(error) = self.settle_learning_language() {
                        eprintln!("The learning language was not kept: {error}");
                    }
                    self.learner.learner.wake(Some(&self.installed));
                    // Versions are not artifact identities: an authenticated replacement
                    // may keep its version while changing code or resource semantics.
                    self.clear_analyses();
                    Ok((Response::Installed { package }, retired))
                })
            }
            GuestWork::Catalog(_) => {
                let GuestOutput::Catalog(manifests) = output else {
                    return Err(Failure::Operation("Missing catalog result".into()));
                };
                Ok((
                    Response::Packages {
                        packages: manifests.iter().map(crate::summary).collect(),
                    },
                    None,
                ))
            }
        }
    }
}
