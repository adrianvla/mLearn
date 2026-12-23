use crate::{
    Runtime,
    exchange_source::{Issues, StagedItem},
    execution::Failure,
};
use mlearn_core::{
    ExchangeFormat, ExchangeIssueReason, ExchangeTally, ExternalStorageRef, MaterialContent, MaterialMediaImport,
};
use mlearn_storage::{ExchangeOutcome, ExchangeRecord};

pub(crate) const ANKI_PROVIDER: &str = "anki";
pub(crate) const ANKI_LABEL: &str = "Anki";

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

pub(crate) fn record(item: &StagedItem, format: ExchangeFormat, package_id: &str, linked_peer: bool) -> ExchangeRecord {
    let content = match &item.full {
        Some(full) => full.clone(),
        None => MaterialContent {
            package_id: package_id.to_owned(),
            target_id: None,
            package_revision: None,
            sense: None,
            phrase: item.text.phrase.clone(),
            reading: item.text.reading.clone().unwrap_or_default(),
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
        reviews: item.reviews.clone(),
        membership: linked_peer.then(|| {
            let remote = item.origin.strip_prefix("anki:note:").unwrap_or(&item.origin).to_owned();
            (ExternalStorageRef { provider_id: ANKI_PROVIDER.into(), label: ANKI_LABEL.into() }, remote)
        }),
        now_ms: now_ms(),
    }
}

impl Runtime {
    /// Commits one record; media is copied only when the record will actually be written.
    pub(crate) fn import_exchange_item(&mut self, mut record: ExchangeRecord) -> Result<(ExchangeOutcome, u32), Failure> {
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
        let prepared = self.prepare_media_files(&record.media_imports)?;
        let result = self
            .store
            .import_exchange_record(&record, &prepared.media)
            .map(|(outcome, _, reviews)| (outcome, reviews))
            .map_err(|e| Failure::Operation(e.to_string()));
        self.finish_media_write(prepared, result)
    }

    pub(crate) fn installed_package(&self, package_id: &str) -> Result<(), Failure> {
        if self.installed.contains_key(package_id) {
            Ok(())
        } else {
            Err(Failure::Protocol("exchange_package", "Install this language before importing".into()))
        }
    }
}

/// Imports `items` one by one; a failed item is reported and does not stop the rest.
pub(crate) fn import_items(
    runtime: &std::sync::Mutex<Runtime>,
    items: impl Iterator<Item = ExchangeRecord>,
    issues: &mut Issues,
) -> Result<ExchangeTally, Failure> {
    let mut tally = ExchangeTally::default();
    for record in items {
        let subject: String = record.content.phrase.chars().take(60).collect();
        let result = runtime
            .lock()
            .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?
            .import_exchange_item(record);
        match result {
            Ok((outcome, reviews)) => {
                tally.reviews += reviews;
                match outcome {
                    ExchangeOutcome::Created => tally.created += 1,
                    ExchangeOutcome::Reused => tally.reused += 1,
                    ExchangeOutcome::Updated { left_out } => {
                        tally.updated += 1;
                        for name in left_out {
                            issues.add(ExchangeIssueReason::MissingMedia, &name);
                        }
                    }
                    ExchangeOutcome::Conflict => issues.add(ExchangeIssueReason::Conflict, &subject),
                }
            }
            Err(_) => issues.add(ExchangeIssueReason::Invalid, &subject),
        }
    }
    Ok(tally)
}
