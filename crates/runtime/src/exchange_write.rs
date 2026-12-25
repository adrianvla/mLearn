use crate::{
    exchange_source::{Issues, StagedItem},
    execution::{Cancellation, Failure},
    guest::{LanguageAction, LanguageWork},
    media_import::fitting,
    Runtime,
};
use mlearn_core::{
    ExchangeFormat, ExchangeIssueReason, ExchangeTally, ExternalStorageRef, ImportedReview,
    MaterialContent, MaterialId, MaterialMediaImport,
};
use mlearn_storage::{ExchangeOutcome, ExchangeRecord};

pub(crate) const ANKI_PROVIDER: &str = "anki";
pub(crate) const ANKI_LABEL: &str = "Anki";

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

pub(crate) fn record(
    item: &StagedItem,
    format: ExchangeFormat,
    package_id: &str,
    linked_peer: bool,
) -> ExchangeRecord {
    let content = match &item.full {
        Some(full) => full.clone(),
        None => MaterialContent {
            package_id: package_id.to_owned(),
            target_id: None,
            package_revision: None,
            sense: None,
            phrase: item.text.phrase.clone(),
            sound: item.text.sound.clone().unwrap_or_default(),
            meaning: item.text.meaning.clone().unwrap_or_default(),
            context: item.text.context.clone().unwrap_or_default(),
            notes: item.text.notes.clone().unwrap_or_default(),
            examples: item.text.examples.clone().unwrap_or_default(),
            source: None,
            attachments: Vec::new(),
        },
    };
    ExchangeRecord {
        origin: item.origin.clone(),
        format,
        material_id: item.material_id.clone().map(mlearn_core::MaterialId),
        content,
        text: item.text.clone(),
        media_imports: item
            .media
            .iter()
            .map(|media| MaterialMediaImport {
                path: media.path.to_string_lossy().into_owned(),
                kind: media.kind,
                name: media.name.clone(),
                segment: None,
                audio_binding: None,
            })
            .collect(),
        payload: item.payload.clone(),
        peer_modified: item.peer_modified,
        linked: item.linked.clone(),
        membership: linked_peer.then(|| {
            let remote = item
                .origin
                .strip_prefix("anki:note:")
                .unwrap_or(&item.origin)
                .to_owned();
            (
                ExternalStorageRef {
                    provider_id: ANKI_PROVIDER.into(),
                    label: ANKI_LABEL.into(),
                },
                remote,
            )
        }),
        now_ms: now_ms(),
    }
}

impl Runtime {
    /// Commits one record; media is copied only when the record will actually be written. Returns
    /// the names of files too large for the item beside what happened to it.
    fn import_exchange_item(
        &mut self,
        mut record: ExchangeRecord,
    ) -> Result<(ExchangeOutcome, MaterialId, Vec<String>), Failure> {
        let link = self
            .store
            .exchange_link(&record.origin)
            .map_err(|e| Failure::Operation(e.to_string()))?;
        let writes_content = link.as_ref().is_none_or(|link| {
            link.current
                && record
                    .peer_modified
                    .zip(link.peer_modified)
                    .is_some_and(|(incoming, known)| incoming > known)
        });
        if !writes_content {
            record.media_imports.clear();
        }
        let (media_imports, too_large) = fitting(record.media_imports)?;
        record.media_imports = media_imports;
        let prepared = self.prepare_media_files(&record.media_imports)?;
        let result = self
            .store
            .import_exchange_record(&record, &prepared.media)
            .map(|(outcome, id)| (outcome, id, too_large))
            .map_err(|e| Failure::Operation(e.to_string()));
        self.finish_media_write(prepared, result)
    }

    pub(crate) fn installed_package(&self, package_id: &str) -> Result<(), Failure> {
        if self.installed.contains_key(package_id) {
            Ok(())
        } else {
            Err(Failure::Protocol(
                "exchange_package",
                "Install this language before importing".into(),
            ))
        }
    }
}

/// (origin, name of the review, review)
pub(crate) type Reviews = Vec<(String, String, ImportedReview)>;

/// Puts the past reviews of an item into the history. Says how many were new, and how many could
/// not be kept because the card leaves nothing to ask. A removed item has none.
fn copy_reviews(
    runtime: &std::sync::Mutex<Runtime>,
    id: &MaterialId,
    reviews: &Reviews,
) -> Result<(u32, usize), Failure> {
    let lock = || {
        runtime
            .lock()
            .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
    };
    let stored = |error: mlearn_storage::StorageError| Failure::Operation(error.to_string());
    if reviews.is_empty() {
        return Ok((0, 0));
    }
    let (material, package) = {
        let runtime = lock()?;
        let Ok(material) = runtime.store.material(id) else {
            return Ok((0, 0));
        };
        let package = runtime.installed.get(&material.content.package_id).cloned();
        (material, package)
    };
    let package =
        package.ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
    let work = LanguageWork {
        package,
        cancellation: Cancellation::durable(),
        action: LanguageAction::Describe,
    };
    let (answers, meant) = work.copied_answers(&material, reviews)?;
    let left = reviews.len() - answers.len();
    Ok((lock()?.store.import_answers(answers, &meant).map_err(stored)?, left))
}

/// Imports `items` one by one; a failed item is reported and does not stop the rest.
pub(crate) fn import_items(
    runtime: &std::sync::Mutex<Runtime>,
    items: impl Iterator<Item = (ExchangeRecord, Reviews)>,
    issues: &mut Issues,
) -> Result<ExchangeTally, Failure> {
    let mut tally = ExchangeTally::default();
    for (record, reviews) in items {
        let subject: String = record.content.phrase.chars().take(60).collect();
        let result = runtime
            .lock()
            .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?
            .import_exchange_item(record);
        match result {
            Ok((outcome, id, too_large)) => {
                match copy_reviews(runtime, &id, &reviews) {
                    Ok((added, left)) => {
                        tally.reviews += added;
                        for _ in 0..left {
                            issues.add(
                                ExchangeIssueReason::Invalid,
                                "past reviews of a card without two sides",
                            );
                        }
                    }
                    Err(_) => issues.add(ExchangeIssueReason::Invalid, "past reviews"),
                }
                let missing = match outcome {
                    ExchangeOutcome::Created => {
                        tally.created += 1;
                        too_large
                    }
                    ExchangeOutcome::Updated { left_out } => {
                        tally.updated += 1;
                        [too_large, left_out].concat()
                    }
                    ExchangeOutcome::Reused => {
                        tally.reused += 1;
                        Vec::new()
                    }
                    ExchangeOutcome::Conflict => {
                        issues.add(ExchangeIssueReason::Conflict, &subject);
                        Vec::new()
                    }
                };
                for name in missing {
                    issues.add(ExchangeIssueReason::MissingMedia, &name);
                }
            }
            Err(_) => issues.add(ExchangeIssueReason::Invalid, &subject),
        }
    }
    Ok(tally)
}
