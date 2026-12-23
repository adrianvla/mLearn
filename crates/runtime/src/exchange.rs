//! The exchange owner: stages a source for preview, imports it in bounded chunks, exports, and
//! links Material with a live Anki peer. A missing peer never removes local Material or links.
use crate::{
    Runtime,
    anki_connect::{Peer, PeerError},
    exchange_anki::{self, FieldMapping},
    exchange_archive, exchange_knowledge,
    exchange_source::{Issues, Source, Staged, StagedMedia, io, media_kind, rejected, source_id},
    exchange_write::{ANKI_LABEL, ANKI_PROVIDER, import_items, now_ms, record},
    execution::Failure,
    guest_gate::GuestGate,
};
use mlearn_core::{
    AnkiPeer, AnkiSent, AnkiStatus, EXCHANGE_CHUNK, ExchangeCommand, ExchangeFormat, ExchangeGroup,
    ExchangeIssueReason, ExchangePreview, ExchangeProgress, ExchangeResult, ExternalStorageRef,
    MaterialId, MaterialOrigin, Response,
};
use mlearn_language_host::CodePolicy;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

/// The learner's own names for the kept source fields, each once.
fn kept(unmapped: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for field in unmapped {
        if !names.contains(field) {
            names.push(field.clone());
        }
    }
    names
}

#[derive(Default)]
pub(crate) struct ExchangeOwner {
    staged: Mutex<Option<Staged>>,
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, Failure> {
    mutex
        .lock()
        .map_err(|_| Failure::Operation("Exchange lock poisoned".into()))
}

fn storage(error: mlearn_storage::StorageError) -> Failure {
    match error {
        mlearn_storage::StorageError::Conflict => Failure::Protocol("conflict", error.to_string()),
        error => Failure::Protocol("invalid_exchange", error.to_string()),
    }
}

fn peer_failure(error: PeerError) -> Failure {
    Failure::Protocol("anki_unavailable", error.reason().into())
}

fn peer(runtime: &Arc<Mutex<Runtime>>) -> Result<(Peer, mlearn_core::AnkiSettings), PeerError> {
    let (settings, mobile) = {
        let guard = runtime.lock().map_err(|_| PeerError::NotRunning)?;
        let settings = guard
            .store
            .anki_settings()
            .map_err(|_| PeerError::NotConfigured)?;
        (settings, guard.policy == CodePolicy::MobileBundled)
    };
    Ok((Peer::new(&settings, mobile)?, settings))
}

impl ExchangeOwner {
    pub(crate) fn execute(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        guest: &GuestGate,
        command: ExchangeCommand,
    ) -> Result<Response, Failure> {
        let result = match command {
            ExchangeCommand::Inspect { path } => ExchangeResult::Preview {
                preview: self.inspect(runtime, &path)?,
            },
            ExchangeCommand::Import {
                source,
                language,
                package_id,
                offset,
            } => ExchangeResult::Progress {
                progress: self.import(
                    runtime,
                    guest,
                    &source,
                    language.as_deref(),
                    &package_id,
                    offset,
                )?,
            },
            ExchangeCommand::Release { source } => {
                let mut staged = lock(&self.staged)?;
                if staged.as_ref().is_some_and(|staged| staged.id == source) {
                    *staged = None;
                }
                ExchangeResult::Released
            }
            ExchangeCommand::Export { path, format } => ExchangeResult::Exported {
                exported: crate::exchange_export::export(runtime, &path, format, now_ms())?,
            },
            ExchangeCommand::Origins { material_id } => ExchangeResult::Origins {
                origins: lock(runtime)?
                    .store
                    .material_origins(&material_id)
                    .map_err(storage)?
                    .into_iter()
                    .map(|origin| MaterialOrigin {
                        kept: kept(&origin.unmapped),
                        ..origin
                    })
                    .collect(),
            },
            ExchangeCommand::ReadAnki => ExchangeResult::AnkiSettings {
                settings: lock(runtime)?.store.anki_settings().map_err(storage)?,
            },
            command @ ExchangeCommand::SaveAnki { .. } => ExchangeResult::AnkiSettings {
                settings: lock(runtime)?
                    .store
                    .save_anki_settings(&command)
                    .map_err(storage)?,
            },
            ExchangeCommand::CheckAnki => ExchangeResult::AnkiStatus {
                status: check(runtime)?,
            },
            ExchangeCommand::PullAnki { package_id, offset } => ExchangeResult::Progress {
                progress: pull(runtime, &package_id, offset)?,
            },
            ExchangeCommand::SendToAnki { after } => {
                let (sent, next) = send(runtime, after)?;
                ExchangeResult::AnkiSent { sent, next }
            }
        };
        Ok(Response::Exchange { result })
    }

    fn inspect(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        path: &str,
    ) -> Result<ExchangePreview, Failure> {
        if path.is_empty() || path.len() > 4096 {
            return Err(rejected("Choose a file to import"));
        }
        let path = Path::new(path);
        let root = lock(runtime)?.root.join("exchange-staging");
        *lock(&self.staged)? = None;
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(io)?;
        }
        std::fs::create_dir_all(&root).map_err(io)?;
        let id = source_id(path)?;
        let directory = tempfile::tempdir_in(&root).map_err(io)?;
        let mut source = Source::open(path)?;
        let mut issues = Issues::default();
        let (format, (items, knowledge)) = if exchange_archive::is_archive(&mut source) {
            (
                ExchangeFormat::MlearnArchive,
                exchange_archive::read(&mut source, directory.path(), &mut issues)?,
            )
        } else if exchange_anki::is_anki(&mut source) {
            (
                ExchangeFormat::Anki,
                (
                    exchange_anki::read(&mut source, directory.path(), &mut issues)?,
                    Vec::new(),
                ),
            )
        } else {
            return Err(rejected("This file is not a supported export"));
        };
        let mut groups: BTreeMap<(Option<String>, Option<String>), (Vec<String>, u32)> =
            BTreeMap::new();
        for item in &items {
            groups
                .entry((item.language.clone(), item.package_id.clone()))
                .or_default()
                .0
                .push(item.origin.clone());
        }
        for entry in &knowledge {
            groups
                .entry((entry.language.clone(), entry.package_id.clone()))
                .or_default()
                .1 += 1;
        }
        let groups = {
            let guard = lock(runtime)?;
            groups
                .into_iter()
                .map(|((language, package_id), (origins, knowledge))| {
                    Ok(ExchangeGroup {
                        language,
                        package_id,
                        items: origins.len() as u32,
                        imported: guard.store.exchange_imported(&origins).map_err(storage)?,
                        knowledge,
                    })
                })
                .collect::<Result<Vec<_>, Failure>>()?
        };
        let preview = ExchangePreview {
            source: id.clone(),
            format,
            title: path
                .file_stem()
                .map(|name| name.to_string_lossy().chars().take(128).collect())
                .unwrap_or_default(),
            groups,
            media: items.iter().map(|item| item.media.len() as u32).sum(),
            reviews: items.iter().map(|item| item.reviews.len() as u32).sum(),
            issues: issues.into_list(),
        };
        *lock(&self.staged)? = Some(Staged {
            id,
            format,
            _directory: directory,
            items,
            knowledge,
        });
        Ok(preview)
    }

    fn import(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        guest: &GuestGate,
        source: &str,
        language: Option<&str>,
        package_id: &str,
        offset: u32,
    ) -> Result<ExchangeProgress, Failure> {
        lock(runtime)?.installed_package(package_id)?;
        let staged = lock(&self.staged)?;
        let staged = staged
            .as_ref()
            .filter(|staged| staged.id == source)
            .ok_or_else(|| Failure::Protocol("exchange_stale", "Choose the file again".into()))?;
        let group: Vec<_> = staged
            .items
            .iter()
            .filter(|item| item.language.as_deref() == language)
            .filter(|item| {
                item.package_id
                    .as_deref()
                    .is_none_or(|named| named == package_id)
            })
            .collect();
        let knowledge: Vec<_> = staged
            .knowledge
            .iter()
            .filter(|entry| entry.language.as_deref() == language)
            .filter(|entry| {
                entry
                    .package_id
                    .as_deref()
                    .is_none_or(|named| named == package_id)
            })
            .collect();
        // Items first, then the group's word knowledge, in one offset space.
        let items = group.len() as u32;
        let total = items + knowledge.len() as u32;
        let end = offset.saturating_add(EXCHANGE_CHUNK).min(total);
        let mut issues = Issues::default();
        let records = group
            .iter()
            .skip(offset as usize)
            .take(end.min(items).saturating_sub(offset) as usize)
            .map(|item| record(item, staged.format, package_id, false));
        let mut tally = import_items(runtime, records, &mut issues)?;
        let until = end.saturating_sub(items) as usize;
        let words = &knowledge[(offset.saturating_sub(items) as usize).min(until)..until];
        exchange_knowledge::import(runtime, guest, package_id, words, &mut tally, &mut issues)?;
        tally.issues = issues.into_list();
        Ok(ExchangeProgress {
            processed: end,
            total,
            next: (end < total).then_some(end),
            tally,
        })
    }
}

fn check(runtime: &Arc<Mutex<Runtime>>) -> Result<AnkiStatus, Failure> {
    let linked = lock(runtime)?
        .store
        .linked_count(ANKI_PROVIDER)
        .map_err(storage)?;
    let peer = match peer(runtime).and_then(|(peer, _)| peer.status()) {
        Ok(peer) => peer,
        Err(PeerError::NotConfigured) => AnkiPeer::NotConfigured,
        Err(error) => AnkiPeer::Unavailable {
            reason: error.reason().into(),
        },
    };
    Ok(AnkiStatus { peer, linked })
}

fn pull(
    runtime: &Arc<Mutex<Runtime>>,
    package_id: &str,
    offset: u32,
) -> Result<ExchangeProgress, Failure> {
    lock(runtime)?.installed_package(package_id)?;
    let (peer, settings) = peer(runtime).map_err(peer_failure)?;
    if settings.deck.is_empty() {
        return Err(Failure::Protocol(
            "anki_unconfigured",
            "Choose a deck".into(),
        ));
    }
    let ids = peer.note_ids(&settings.deck).map_err(peer_failure)?;
    let total = ids.len() as u32;
    let end = offset.saturating_add(EXCHANGE_CHUNK).min(total);
    let notes = peer
        .notes(&ids[offset.min(end) as usize..end as usize])
        .map_err(peer_failure)?;
    let optional = |name: &str| {
        if name.is_empty() {
            Vec::new()
        } else {
            vec![name.to_owned()]
        }
    };
    let mapping = FieldMapping {
        phrase: vec![settings.phrase_field.clone()],
        reading: optional(&settings.reading_field),
        meaning: optional(&settings.meaning_field),
        explicit: true,
    };
    let directory = tempfile::tempdir_in(&lock(runtime)?.root).map_err(io)?;
    let mut issues = Issues::default();
    let mut items = Vec::new();
    let mut counter = 0usize;
    for note in notes {
        let mut resolve = |name: &str| -> Result<Option<StagedMedia>, Failure> {
            let Some(kind) = media_kind(name) else {
                return Ok(None);
            };
            let Some(bytes) = peer.media(name).map_err(peer_failure)? else {
                return Ok(None);
            };
            counter += 1;
            let path: PathBuf = directory.path().join(counter.to_string());
            std::fs::write(&path, bytes).map_err(io)?;
            StagedMedia::supported(path, kind, name.to_owned())
        };
        if let Some(item) = exchange_anki::map_note(note, &mapping, &mut issues, &mut resolve)? {
            items.push(item);
        }
    }
    let records = items
        .iter()
        .map(|item| record(item, ExchangeFormat::Anki, package_id, true));
    let mut tally = import_items(runtime, records, &mut issues)?;
    tally.issues = issues.into_list();
    Ok(ExchangeProgress {
        processed: end,
        total,
        next: (end < total).then_some(end),
        tally,
    })
}

fn send(
    runtime: &Arc<Mutex<Runtime>>,
    after: Option<MaterialId>,
) -> Result<(AnkiSent, Option<MaterialId>), Failure> {
    let (peer, settings) = peer(runtime).map_err(peer_failure)?;
    if settings.deck.is_empty() || settings.note_type.is_empty() {
        return Err(Failure::Protocol(
            "anki_unconfigured",
            "Choose a deck and note type".into(),
        ));
    }
    let page = lock(runtime)?
        .store
        .unlinked_materials(
            ANKI_PROVIDER,
            after.as_ref().map(|id| id.0.as_str()),
            EXCHANGE_CHUNK,
        )
        .map_err(storage)?;
    let mut issues = Issues::default();
    let mut sent = 0;
    for material in &page {
        let content = &material.content;
        let mut fields = BTreeMap::from([(settings.phrase_field.clone(), content.phrase.clone())]);
        for (field, value) in [
            (&settings.reading_field, &content.reading),
            (&settings.meaning_field, &content.meaning),
        ] {
            if !field.is_empty() {
                fields.insert(field.clone(), value.clone());
            }
        }
        match peer.add(&settings, fields) {
            Ok(note) => {
                let provider = ExternalStorageRef {
                    provider_id: ANKI_PROVIDER.into(),
                    label: ANKI_LABEL.into(),
                };
                lock(runtime)?
                    .store
                    .record_membership(&material.id, &provider, &note.to_string())
                    .map_err(storage)?;
                sent += 1;
            }
            Err(PeerError::Rejected) => {
                issues.add(
                    ExchangeIssueReason::Rejected,
                    &content.phrase.chars().take(60).collect::<String>(),
                );
            }
            Err(error) => return Err(peer_failure(error)),
        }
    }
    let next = (page.len() as u32 == EXCHANGE_CHUNK)
        .then(|| page.last().map(|m| m.id.clone()))
        .flatten();
    Ok((
        AnkiSent {
            sent,
            issues: issues.into_list(),
        },
        next,
    ))
}
