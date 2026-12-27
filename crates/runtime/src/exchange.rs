//! The exchange owner: stages a source for preview, imports it in bounded chunks, exports, and
//! links Material with a running Anki. A missing peer never removes local Material or links.
use crate::{
    Runtime,
    anki_connect::{Peer, PeerError, Pulling},
    anki_layouts::{self, Layout, Layouts, Samples, layout_of, lock, stored},
    anki_recognize::{Readers, SAMPLE},
    anki_work::{Background, Worker, current, left},
    exchange_anki::{self, StagedAnki},
    exchange_archive,
    exchange_export::Written,
    exchange_source::{Issues, Source, StagedItem, io, rejected, source_id},
    exchange_write::{import_items, now_ms, record},
    execution::Failure,
    guest_gate::GuestGate,
};
use mlearn_core::{
    AnkiFields, AnkiLayouts, AnkiPeer, AnkiSent, AnkiSetup, AnkiStatus, EXCHANGE_CHUNK,
    ExchangeCommand, ExchangeFormat, ExchangeGroup, ExchangeIssueReason, ExchangePreview,
    ExchangeProgress, ExchangeResult, ExchangeTally, MaterialId, MaterialOrigin, Response,
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::{
    ANKI_NOTE, LayoutKey, anki_collection::own_kind, anki_source::SourceNote, anki_storage,
};
use std::{
    collections::BTreeMap,
    path::Path,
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

enum Contents {
    Archive {
        items: Vec<StagedItem>,
        /// Owns the staged media; dropping the staged source removes them.
        _directory: tempfile::TempDir,
    },
    Anki(Box<StagedAnki>),
}

struct Staged {
    id: String,
    contents: Contents,
}

#[derive(Default)]
pub(crate) struct ExchangeOwner {
    staged: Mutex<Option<Staged>>,
    pulling: Mutex<Option<Pulling>>,
    background: Background,
}

fn held<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, Failure> {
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

pub(crate) fn peer_failure(error: PeerError) -> Failure {
    Failure::Protocol("anki_unavailable", error.reason().into())
}

fn stale() -> Failure {
    Failure::Protocol("exchange_stale", "Choose the file again".into())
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

fn readers(runtime: &Arc<Mutex<Runtime>>, gate: &Arc<GuestGate>) -> Result<Readers, Failure> {
    let installed = lock(runtime)?.installed.clone();
    Readers::new(&installed, gate)
}

fn key(note_type: &str, deck: Option<&str>) -> Result<LayoutKey, Failure> {
    let number = |text: &str| {
        let number = text.parse();
        number.map_err(|_| Failure::Protocol("invalid_exchange", "No such note type".into()))
    };
    Ok(LayoutKey {
        kind: number(note_type)?,
        deck: deck.map(number).transpose()?,
    })
}

impl StagedAnki {
    /// Finds how the notes are read, the first time it is asked for.
    fn find(&mut self, runtime: &Mutex<Runtime>, readers: &Readers) -> Result<Samples, Failure> {
        let samples = Samples::staged(&self.source.notes);
        let layouts = match self.layouts.take() {
            Some(layouts) => layouts,
            None => {
                let (known, here) = {
                    let runtime = lock(runtime)?;
                    let counts = runtime.store.anki_counts().map_err(stored)?;
                    (runtime.anki_layouts()?, counts.into_keys().collect())
                };
                let found = anki_layouts::find(readers, &self.source, &samples, known, &here)?;
                self.with_own(runtime, readers, found)?
            }
        };
        let layouts = anki_layouts::renew(readers, &self.source, &samples, &layouts)?;
        self.layouts = Some(layouts);
        Ok(samples)
    }

    /// Nothing has to be asked about notes that mLearn wrote and that are all here.
    fn with_own(
        &self,
        runtime: &Mutex<Runtime>,
        readers: &Readers,
        mut layouts: Layouts,
    ) -> Result<Layouts, Failure> {
        let written = Written::read(runtime)?;
        for (key, layout) in &mut layouts {
            if key.kind != own_kind() || layout.setup.left_out || layout.is_importable(readers) {
                continue;
            }
            let mine = self.source.notes.iter().filter(|note| {
                note.kind == key.kind && key.deck.is_none_or(|deck| deck == note.deck())
            });
            let package = lock(runtime)?
                .store
                .anki_package(mine.map(|note| (note.id, written.item(note))));
            if let Some(package) = package.map_err(stored)?
                && let Some(own) = anki_layouts::own(readers, &package)?
            {
                *layout = own;
            }
        }
        Ok(layouts)
    }
}

impl ExchangeOwner {
    /// A package came or went, or notes were taken in: something may have to be read again.
    pub(crate) fn wake(&self, runtime: &Arc<Mutex<Runtime>>) {
        self.background.wake(runtime);
    }

    pub(crate) fn execute(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        gate: &Arc<GuestGate>,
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
                    &source,
                    language.as_deref(),
                    &package_id,
                    offset,
                )?,
            },
            ExchangeCommand::Release { source } => {
                let mut staged = held(&self.staged)?;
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
            ExchangeCommand::PullAnki { offset } => ExchangeResult::Progress {
                progress: self.pull(runtime, offset)?,
            },
            ExchangeCommand::AnkiLayouts { source } => ExchangeResult::AnkiLayouts {
                layouts: self.layouts(runtime, gate, source)?,
            },
            ExchangeCommand::SetUpAnki {
                source,
                note_type,
                deck,
                setup,
            } => {
                let key = key(&note_type, deck.as_deref())?;
                self.set_up(runtime, gate, source.as_deref(), key, setup)?;
                ExchangeResult::AnkiLayouts {
                    layouts: self.layouts(runtime, gate, source)?,
                }
            }
            ExchangeCommand::ImportAnki { source, offset } => ExchangeResult::Progress {
                progress: self.import_anki(runtime, gate, &source, offset)?,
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
        *held(&self.staged)? = None;
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(io)?;
        }
        std::fs::create_dir_all(&root).map_err(io)?;
        let id = source_id(path)?;
        let directory = tempfile::tempdir_in(&root).map_err(io)?;
        let mut source = Source::open(path)?;
        let mut issues = Issues::default();
        let mut preview = ExchangePreview {
            source: id.clone(),
            format: ExchangeFormat::Anki,
            title: path
                .file_stem()
                .map(|name| name.to_string_lossy().chars().take(128).collect())
                .unwrap_or_default(),
            groups: Vec::new(),
            media: 0,
            reviews: 0,
            issues: Vec::new(),
        };
        let contents = if exchange_archive::is_archive(&mut source) {
            let items = exchange_archive::read(&mut source, directory.path(), &mut issues)?;
            preview.format = ExchangeFormat::MlearnArchive;
            preview.groups = groups(runtime, &items)?;
            preview.media = items.iter().map(|item| item.media.len() as u32).sum();
            preview.reviews = items.iter().map(|item| item.reviews.len() as u32).sum();
            Contents::Archive {
                items,
                _directory: directory,
            }
        } else if exchange_anki::is_anki(&mut source) {
            let anki = StagedAnki::package(source, directory)?;
            (preview.media, preview.reviews) = anki.counts(&mut issues);
            Contents::Anki(Box::new(anki))
        } else {
            return Err(rejected("This file is not a supported export"));
        };
        preview.issues = issues.into_list();
        *held(&self.staged)? = Some(Staged { id, contents });
        Ok(preview)
    }

    fn import(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        source: &str,
        language: Option<&str>,
        package_id: &str,
        offset: u32,
    ) -> Result<ExchangeProgress, Failure> {
        lock(runtime)?.installed_package(package_id)?;
        let staged = held(&self.staged)?;
        let staged = staged.as_ref().filter(|staged| staged.id == source);
        let Some(Contents::Archive { items, .. }) = staged.map(|staged| &staged.contents) else {
            return Err(stale());
        };
        let group: Vec<_> = items
            .iter()
            .filter(|item| item.language.as_deref() == language)
            .filter(|item| {
                item.package_id
                    .as_deref()
                    .is_none_or(|named| named == package_id)
            })
            .collect();
        let total = group.len() as u32;
        let end = offset.saturating_add(EXCHANGE_CHUNK).min(total);
        let mut issues = Issues::default();
        let records = group
            .iter()
            .skip(offset as usize)
            .take(end.saturating_sub(offset) as usize)
            .map(|item| (record(item), item.reviews.clone()));
        let mut tally = import_items(runtime, records, &mut issues)?;
        tally.issues = issues.into_list();
        Ok(progress(end, total, tally))
    }

    /// Reads the next notes of the running Anki. The last call stages them.
    fn pull(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        offset: u32,
    ) -> Result<ExchangeProgress, Failure> {
        let mut pulling = held(&self.pulling)?;
        if offset == 0 {
            let (peer, _) = peer(runtime).map_err(peer_failure)?;
            *pulling = Some(peer.pull().map_err(peer_failure)?);
        }
        let now = pulling.as_mut().ok_or_else(stale)?;
        let end = now.next(offset as usize).map_err(peer_failure)? as u32;
        let total = now.total() as u32;
        let mut progress = progress(end, total, ExchangeTally::default());
        if progress.next.is_none()
            && let Some(done) = pulling.take()
        {
            let root = lock(runtime)?.root.join("exchange-staging");
            std::fs::create_dir_all(&root).map_err(io)?;
            let directory = tempfile::tempdir_in(&root).map_err(io)?;
            let id = format!("anki-{}", now_ms());
            let anki = StagedAnki::peer(done.peer, done.source, directory);
            progress.source = Some(id.clone());
            *held(&self.staged)? = Some(Staged {
                id,
                contents: Contents::Anki(Box::new(anki)),
            });
        }
        Ok(progress)
    }

    fn layouts(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        gate: &Arc<GuestGate>,
        source: Option<String>,
    ) -> Result<AnkiLayouts, Failure> {
        let readers = readers(runtime, gate)?;
        if let Some(id) = &source {
            let mut staged = held(&self.staged)?;
            let anki = anki_of(&mut staged, id)?;
            let samples = anki.find(runtime, &readers)?;
            let layouts = anki.layouts.as_ref().ok_or_else(stale)?;
            return Ok(AnkiLayouts {
                layouts: anki_layouts::view(&readers, &anki.source, &samples, layouts)?,
                source,
                left: 0,
            });
        }
        let names = lock(runtime)?.store.anki_names().map_err(stored)?;
        let layouts = current(runtime, &readers)?;
        let samples = Samples::kept(runtime)?;
        let worker = Worker::new(runtime, &readers);
        Ok(AnkiLayouts {
            source,
            left: left(&worker, &layouts, &names.kinds)?,
            layouts: anki_layouts::view(&readers, &names, &samples, &layouts)?,
        })
    }

    fn set_up(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        gate: &Arc<GuestGate>,
        source: Option<&str>,
        key: LayoutKey,
        setup: AnkiSetup,
    ) -> Result<(), Failure> {
        let readers = readers(runtime, gate)?;
        let unknown = || Failure::Protocol("invalid_exchange", "No such note type".into());
        if let Some(id) = source {
            let mut staged = held(&self.staged)?;
            let anki = anki_of(&mut staged, id)?;
            let samples = anki.find(runtime, &readers)?;
            let layouts = anki.layouts.as_mut().ok_or_else(stale)?;
            let before = layouts.get(&key).ok_or_else(unknown)?;
            let kind = anki
                .source
                .kinds
                .get(&key.kind)
                .cloned()
                .unwrap_or_default();
            let group = samples.group(key, layouts, &kind);
            let layout = anki_layouts::choose(&readers, &group, before, setup)?;
            layouts.insert(key, layout);
            return Ok(());
        }
        let _alone = self.background.alone();
        let names = lock(runtime)?.store.anki_names().map_err(stored)?;
        let mut layouts = current(runtime, &readers)?;
        let samples = Samples::kept(runtime)?;
        let before = layouts.get(&key).ok_or_else(unknown)?;
        let kind = names.kinds.get(&key.kind).cloned().unwrap_or_default();
        let group = samples.group(key, &layouts, &kind);
        let layout = anki_layouts::choose(&readers, &group, before, setup)?;
        layouts.insert(key, layout);
        lock(runtime)?.save_anki_layouts(&layouts)
    }

    /// Takes in the next staged notes. All of them are kept; those that are surely read become
    /// cards with their history.
    fn import_anki(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        gate: &Arc<GuestGate>,
        source: &str,
        offset: u32,
    ) -> Result<ExchangeProgress, Failure> {
        let readers = readers(runtime, gate)?;
        let mut staged = held(&self.staged)?;
        let anki = anki_of(&mut staged, source)?;
        anki.find(runtime, &readers)?;
        let layouts = anki.layouts.clone().ok_or_else(stale)?;
        let _alone = self.background.alone();
        if offset == 0 {
            lock(runtime)?.save_anki_layouts(&layouts)?;
        }
        let total = anki.source.notes.len();
        let start = (offset as usize).min(total);
        let end = (start + EXCHANGE_CHUNK as usize).min(total);
        let notes = anki.source.notes[start..end].to_vec();
        let kept = lock(runtime)?.store.keep_anki(&anki.source, &notes);
        let kept = kept.map_err(stored)?;
        let mut tally = ExchangeTally {
            reused: (notes.len() - kept.len()) as u32,
            ..ExchangeTally::default()
        };
        let mut issues = Issues::default();
        let mut parts: BTreeMap<LayoutKey, Vec<SourceNote>> = BTreeMap::new();
        for note in notes.into_iter().filter(|note| kept.contains(&note.id)) {
            if let Some((key, _)) = layout_of(&layouts, note.kind, note.deck()) {
                parts.entry(key).or_default().push(note);
            }
        }
        let worker = Worker::new(runtime, &readers);
        for (key, notes) in parts {
            let layout: &Layout = &layouts[&key];
            let kind = anki
                .source
                .kinds
                .get(&key.kind)
                .cloned()
                .unwrap_or_default();
            let mark = layout.mark(&kind, &readers)?;
            let (done, new): (Vec<_>, Vec<_>) = {
                let runtime = lock(runtime)?;
                let is_done = |note: &SourceNote| {
                    let origin = format!("{ANKI_NOTE}{}", note.id);
                    let link = runtime.store.exchange_link(&origin);
                    let worked = runtime.store.anki_mark(note.id);
                    matches!((link, worked), (Ok(Some(link)), Ok(worked)) if link.read.1 == mark && worked == mark)
                };
                notes.into_iter().partition(is_done)
            };
            tally.reused += done.len() as u32;
            // What is here has more: a review that Anki deleted stays, and so does its history.
            let new: Vec<_> = new.iter().map(|note| note.id).collect();
            let new = lock(runtime)?.store.anki_notes(&new).map_err(stored)?;
            let mut files = |name: &str| anki.file(name);
            let part = worker.work_out(layout, &kind, &new, Some(&mut files), &mut issues)?;
            tally.created += part.created;
            tally.updated += part.updated;
            tally.reused += part.reused;
            tally.reviews += part.reviews;
        }
        anki.clear()?;
        tally.issues = issues.into_list();
        Ok(progress(end as u32, total as u32, tally))
    }
}

impl Samples {
    fn group(
        &self,
        key: LayoutKey,
        layouts: &anki_layouts::Layouts,
        kind: &mlearn_storage::anki_source::AnkiKind,
    ) -> crate::anki_recognize::Group {
        let (_, notes) = self.of_layout(key, layouts);
        anki_layouts::group(kind, &notes[..notes.len().min(SAMPLE)])
    }
}

fn anki_of<'a>(staged: &'a mut Option<Staged>, id: &str) -> Result<&'a mut StagedAnki, Failure> {
    let staged = staged.as_mut().filter(|staged| staged.id == id);
    match staged.map(|staged| &mut staged.contents) {
        Some(Contents::Anki(anki)) => Ok(anki),
        _ => Err(stale()),
    }
}

fn progress(end: u32, total: u32, tally: ExchangeTally) -> ExchangeProgress {
    ExchangeProgress {
        processed: end,
        total,
        next: (end < total).then_some(end),
        source: None,
        tally,
    }
}

fn groups(
    runtime: &Arc<Mutex<Runtime>>,
    items: &[StagedItem],
) -> Result<Vec<ExchangeGroup>, Failure> {
    let mut groups: BTreeMap<(Option<String>, Option<String>), Vec<String>> = BTreeMap::new();
    for item in items {
        groups
            .entry((item.language.clone(), item.package_id.clone()))
            .or_default()
            .push(item.origin.clone());
    }
    let guard = lock(runtime)?;
    let groups = groups.into_iter().map(|((language, package_id), origins)| {
        Ok(ExchangeGroup {
            language,
            package_id,
            items: origins.len() as u32,
            imported: guard.store.exchange_imported(&origins).map_err(storage)?,
        })
    });
    groups.collect()
}

fn check(runtime: &Arc<Mutex<Runtime>>) -> Result<AnkiStatus, Failure> {
    let linked = lock(runtime)?
        .store
        .linked_count(&anki_storage().provider_id)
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

/// How a card is written as a note of this type, and which language such notes have. A type whose
/// notes were never here takes the word first and the meaning second if it has just two fields.
fn written(
    runtime: &Arc<Mutex<Runtime>>,
    peer: &Peer,
    settings: &mlearn_core::AnkiSettings,
) -> Result<(AnkiFields, Option<String>), Failure> {
    let (names, layouts) = {
        let runtime = lock(runtime)?;
        let names = runtime.store.anki_names().map_err(stored)?;
        (names, runtime.anki_layouts()?)
    };
    let kind = names.kinds.iter();
    let kind = kind
        .filter(|(_, kind)| kind.name == settings.note_type)
        .map(|(id, _)| *id);
    let deck = names.decks.iter().find(|(_, name)| **name == settings.deck);
    let deck = deck.map_or(0, |(id, _)| *id);
    let known = kind
        .filter_map(|kind| layout_of(&layouts, kind, deck))
        .next();
    if let Some((_, layout)) = known.filter(|(_, layout)| layout.setup.fields.word.is_some()) {
        let language = layout.setup.language.clone();
        let package = language.and_then(|language| language.package_id);
        return Ok((layout.setup.fields.clone(), package));
    }
    let names = peer
        .field_names(&settings.note_type)
        .map_err(peer_failure)?;
    match <[String; 2]>::try_from(names) {
        Ok([word, meaning]) => {
            let fields = AnkiFields {
                word: Some(word),
                meaning: Some(meaning),
                ..AnkiFields::default()
            };
            Ok((fields, None))
        }
        Err(_) => Err(Failure::Protocol(
            "anki_no_setup",
            "Get notes of this type from Anki first".into(),
        )),
    }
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
    let (named, package) = written(runtime, &peer, &settings)?;
    let page = lock(runtime)?
        .store
        .unlinked_materials(
            &anki_storage().provider_id,
            after.as_ref().map(|id| id.0.as_str()),
            EXCHANGE_CHUNK,
        )
        .map_err(storage)?;
    let mut issues = Issues::default();
    let mut sent = 0;
    for material in &page {
        let content = &material.content;
        // Notes of this type are about another language.
        if package
            .as_ref()
            .is_some_and(|package| *package != content.package_id)
        {
            continue;
        }
        let sentence = content.examples.first().unwrap_or(&content.context);
        let mut fields = BTreeMap::new();
        for (field, value) in [
            (&named.word, &content.phrase),
            (&named.reading, &content.sound),
            (&named.meaning, &content.meaning),
            (&named.sentence, sentence),
        ] {
            if let Some(field) = field {
                fields.insert(field.clone(), crate::exchange_export::escape(value));
            }
        }
        match peer.add(&settings, fields) {
            Ok(note) => {
                lock(runtime)?
                    .store
                    .record_membership(&material.id, &anki_storage(), &note.to_string())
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
