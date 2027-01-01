//! The exchange owner: stages a source for preview, imports it in bounded chunks, exports, and
//! links Material with a running Anki. A missing peer never removes local Material or links.
use crate::{
    Runtime,
    anki_background::{Background, current, doubt},
    anki_connect::{Peer, PeerError, Pulling},
    anki_rows::{self, NoteRows},
    changes::Changes,
    exchange_anki::{self, StagedAnki},
    exchange_archive,
    exchange_export::Written,
    exchange_source::{Issues, Source, StagedItem, io, rejected, source_id},
    exchange_write::{import_items, now_ms, record},
    execution::Failure,
    guest_gate::GuestGate,
    imported::layouts::{self, Kinds, Layout, Layouts, Samples, lock, stored},
    imported::questions,
    imported::recognize::{Readers, Refused},
    imported::work::{Worked, Worker},
};
use mlearn_core::{
    AnkiPeer, AnkiSent, AnkiStatus, ColumnPart, EXCHANGE_CHUNK, ExchangeCommand, ExchangeFormat,
    ExchangeGroup, ExchangeIssueReason, ExchangePreview, ExchangeProgress, ExchangeResult,
    ExchangeTally, ImportColumns, ImportSetup, ImportedSets, MaterialId, MaterialOrigin, Response,
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::{
    ANKI_NOTE, LayoutKey, anki_collection::own_kind, anki_source::SourceNote, anki_storage,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// So long somebody waits before hearing how many note types are read.
const SHOWN: Duration = Duration::from_secs(1);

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
    preview: ExchangePreview,
    contents: Contents,
}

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

/// What is said about a source before anything in it was counted.
fn empty_preview(source: &str, format: ExchangeFormat, title: String) -> ExchangePreview {
    ExchangePreview {
        source: source.to_owned(),
        format,
        title,
        groups: Vec::new(),
        media: 0,
        reviews: 0,
        issues: Vec::new(),
    }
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

fn unknown() -> Failure {
    Failure::Protocol("invalid_exchange", "There is no such set of rows".into())
}

fn keys(kind: &str, groups: &[String]) -> Result<Vec<LayoutKey>, Failure> {
    let number = |text: &str| text.parse::<i64>().map_err(|_| unknown());
    let kind = number(kind)?;
    let keys = groups.iter().map(|deck| {
        let deck = number(deck)?;
        Ok(LayoutKey { kind, deck })
    });
    let keys = keys.collect::<Result<Vec<_>, Failure>>()?;
    if keys.is_empty() {
        return Err(unknown());
    }
    Ok(keys)
}

/// What the learner says about how the notes of some decks are read.
enum Decision {
    Setup(ImportSetup),
    Answer {
        part: ColumnPart,
        is_right: bool,
    },
    /// Each deck is shown by itself.
    Split,
}

impl Decision {
    fn take(
        self,
        readers: &Readers,
        source: &Kinds,
        samples: &Samples,
        layouts: &mut Layouts,
        keys: &[LayoutKey],
        refused: &BTreeMap<LayoutKey, Refused>,
    ) -> Result<(), Failure> {
        let mut before: Vec<(Layout, Vec<LayoutKey>)> = Vec::new();
        for key in keys {
            let layout = layouts.get(key).ok_or_else(unknown)?;
            match before.iter_mut().find(|(known, _)| known == layout) {
                Some((_, alike)) => alike.push(*key),
                None => before.push((layout.clone(), vec![*key])),
            }
        }
        for (layout, keys) in before {
            let layout = match &self {
                Self::Setup(wanted) => {
                    let kind = source.get(keys[0].kind);
                    let group = layouts::group(&kind, &samples.of(&keys).1);
                    layouts::choose(readers, &group, &layout, wanted.clone())?
                }
                Self::Answer { part, is_right } => {
                    let kind = source.get(keys[0].kind);
                    let mut group = layouts::group(&kind, &samples.of(&keys).1);
                    let all = keys.iter().filter_map(|key| refused.get(key));
                    group.refused = all.flatten().cloned().collect();
                    questions::answer(readers, &group, &layout, *part, *is_right)?
                }
                Self::Split => layout.split(),
            };
            layouts.extend(keys.into_iter().map(|key| (key, layout.clone())));
        }
        Ok(())
    }
}

impl StagedAnki {
    /// Finds how the notes are read, the first time it is asked for. After `until` it stops and goes
    /// on the next time.
    fn find(
        &mut self,
        runtime: &Mutex<Runtime>,
        readers: &Readers,
        until: Option<Instant>,
    ) -> Result<Arc<Samples>, Failure> {
        let (samples, kinds) = (Arc::clone(&self.samples), anki_rows::kinds(&self.source));
        let mut layouts = match self.layouts.take() {
            Some(layouts) => layouts,
            None => {
                let known = match self.begun.take() {
                    Some(begun) => begun,
                    None => self.known(runtime)?,
                };
                let found = layouts::find(readers, &kinds, &samples, known, until)?;
                let (read, total) = samples.read(&found);
                if read < total {
                    self.begun = Some(found);
                    return Ok(samples);
                }
                self.with_own(runtime, readers, found)?
            }
        };
        // Another device may have decided meanwhile.
        for (key, known) in lock(runtime)?.anki_layouts()? {
            if !self.decided.contains(&key)
                && !known.is_own()
                && let Some(layout) = layouts.get_mut(&key)
            {
                *layout = known;
            }
        }
        let mut layouts = layouts::renew(readers, &kinds, &samples, &layouts)?;
        layouts::doubt_markup(&kinds, &samples, &mut layouts);
        self.layouts = Some(layouts);
        Ok(samples)
    }

    /// The setups that are here. One that only stood because every note of the deck was an item of ours
    /// goes once there is another note.
    fn known(&self, runtime: &Mutex<Runtime>) -> Result<Layouts, Failure> {
        let mut layouts = lock(runtime)?.anki_layouts()?;
        let own = layouts.iter().filter(|(_, layout)| layout.is_own());
        let own: Vec<_> = own.map(|(key, _)| *key).collect();
        if !own.is_empty() {
            let written = Written::read(runtime)?;
            for key in own {
                if self.package_of(runtime, &written, key)?.is_none() {
                    layouts.remove(&key);
                }
            }
        }
        Ok(layouts)
    }

    /// The package of the items that the notes of a deck are, if every one of them is here.
    fn package_of(
        &self,
        runtime: &Mutex<Runtime>,
        written: &Written,
        key: LayoutKey,
    ) -> Result<Option<String>, Failure> {
        let mine = self.source.notes.iter();
        let mine = mine.filter(|note| (note.kind, note.deck()) == (key.kind, key.deck));
        let package = lock(runtime)?
            .store
            .anki_package(mine.map(|note| (note.id, written.item(note))));
        package.map_err(stored)
    }

    /// Nothing has to be asked about notes that mLearn wrote or sent and that are all here.
    fn with_own(
        &self,
        runtime: &Mutex<Runtime>,
        readers: &Readers,
        mut layouts: Layouts,
    ) -> Result<Layouts, Failure> {
        let written = Written::read(runtime)?;
        let is_open = |layout: &Layout| !layout.setup.left_out && !layout.is_importable(readers);
        let open = layouts.iter().filter(|(_, layout)| is_open(layout));
        let open: Vec<_> = open.map(|(key, _)| *key).collect();
        for key in open {
            let Some(package) = self.package_of(runtime, &written, key)? else {
                continue;
            };
            let own = if key.kind == own_kind() {
                layouts::own(readers, &package, anki_rows::own_columns())?
            } else {
                layouts::known(readers, &layouts, key.kind, &package)?
            };
            if let Some(own) = own {
                layouts.insert(key, own);
            }
        }
        Ok(layouts)
    }
}

impl ExchangeOwner {
    pub(crate) fn new(changes: &Changes) -> Self {
        Self {
            staged: Mutex::default(),
            pulling: Mutex::default(),
            background: Background::new(changes),
        }
    }

    /// A package came or went, or notes were taken in: something may have to be read again.
    pub(crate) fn wake(&self, runtime: &Arc<Mutex<Runtime>>) {
        self.background.wake(runtime);
    }

    /// No import goes on while the profile is replaced. A file that was opened for the old one is
    /// closed then, and notes that wait in the new one are worked out.
    pub(crate) fn around_restore(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        restore: impl FnOnce() -> Result<Response, Failure>,
    ) -> Result<Response, Failure> {
        let (mut pulling, mut staged) = (held(&self.pulling)?, held(&self.staged)?);
        let restored = restore()?;
        (*pulling, *staged) = (None, None);
        self.wake(runtime);
        Ok(restored)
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
            ExchangeCommand::Staged { source } => {
                let staged = held(&self.staged)?;
                let staged = staged.as_ref().filter(|staged| staged.id == source);
                ExchangeResult::Preview {
                    preview: staged.ok_or_else(stale)?.preview.clone(),
                }
            }
            ExchangeCommand::Import {
                source,
                package_id,
                offset,
            } => ExchangeResult::Progress {
                progress: self.import(runtime, &source, &package_id, offset)?,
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
            ExchangeCommand::ImportedSets { source } => ExchangeResult::ImportedSets {
                sets: self.layouts(runtime, gate, source)?,
            },
            ExchangeCommand::SetUpImported {
                source,
                kind,
                groups,
                setup,
            } => {
                let (keys, said) = (keys(&kind, &groups)?, Decision::Setup(setup));
                self.decide(runtime, gate, source.as_deref(), &keys, said)?;
                ExchangeResult::ImportedSets {
                    sets: self.layouts(runtime, gate, source)?,
                }
            }
            ExchangeCommand::AnswerImported {
                source,
                kind,
                groups,
                part,
                right,
            } => {
                let said = Decision::Answer {
                    part,
                    is_right: right,
                };
                self.decide(runtime, gate, Some(&source), &keys(&kind, &groups)?, said)?;
                ExchangeResult::ImportedSets {
                    sets: self.layouts(runtime, gate, Some(source))?,
                }
            }
            ExchangeCommand::SplitImported {
                source,
                kind,
                groups,
            } => {
                let keys = keys(&kind, &groups)?;
                self.decide(runtime, gate, source.as_deref(), &keys, Decision::Split)?;
                ExchangeResult::ImportedSets {
                    sets: self.layouts(runtime, gate, source)?,
                }
            }
            ExchangeCommand::ImportRows { source, offset } => ExchangeResult::Progress {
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
        let title = path.file_stem().map(|name| name.to_string_lossy());
        let title = title.map(|name| name.chars().take(128).collect());
        let mut preview = empty_preview(&id, ExchangeFormat::Anki, title.unwrap_or_default());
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
        *held(&self.staged)? = Some(Staged {
            id,
            preview: preview.clone(),
            contents,
        });
        Ok(preview)
    }

    fn import(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        source: &str,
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
                preview: empty_preview(&id, ExchangeFormat::Anki, String::new()),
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
    ) -> Result<ImportedSets, Failure> {
        let readers = readers(runtime, gate)?;
        if let Some(id) = &source {
            let mut staged = held(&self.staged)?;
            let anki = anki_of(&mut staged, id)?;
            let samples = anki.find(runtime, &readers, Some(Instant::now() + SHOWN))?;
            let found = anki.layouts.as_ref();
            let (read, total) = samples.read(found.or(anki.begun.as_ref()).ok_or_else(stale)?);
            let kinds = anki_rows::kinds(&anki.source);
            let sets = found.map(|found| layouts::view(&readers, &kinds, &samples, found));
            let asked = found.map(|found| questions::next(&readers, &kinds, &samples, found));
            let (question, questions) = asked.unwrap_or_default();
            return Ok(ImportedSets {
                question,
                questions,
                sets: sets.transpose()?.unwrap_or_default(),
                read: read as u32,
                total: total as u32,
                source,
                left: 0,
            });
        }
        let names = lock(runtime)?.store.anki_names().map_err(stored)?;
        let layouts = current(runtime, &readers)?;
        let samples = anki_rows::kept(runtime, &names, false)?;
        let (_, total) = samples.read(&layouts);
        let worker = Worker::new(runtime, &readers);
        let left = self.background.left(&worker, &layouts, &names.kinds)?;
        let learner = lock(runtime)?.learner.learner.clone();
        Ok(ImportedSets {
            question: None,
            questions: 0,
            source,
            read: total as u32,
            total: total as u32,
            left: left.max(learner.uncounted()?),
            sets: layouts::view(&readers, &anki_rows::kinds(&names), &samples, &layouts)?,
        })
    }

    fn decide(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        gate: &Arc<GuestGate>,
        source: Option<&str>,
        keys: &[LayoutKey],
        said: Decision,
    ) -> Result<(), Failure> {
        let readers = readers(runtime, gate)?;
        if let Some(id) = source {
            let mut staged = held(&self.staged)?;
            let anki = anki_of(&mut staged, id)?;
            let samples = anki.find(runtime, &readers, None)?;
            let layouts = anki.layouts.as_mut().ok_or_else(stale)?;
            if let Decision::Answer {
                part,
                is_right: false,
            } = &said
            {
                for key in keys {
                    let setup = &layouts.get(key).ok_or_else(unknown)?.setup;
                    if let Some(Some(column)) = layouts::field(setup, *part) {
                        let refused = anki.refused.entry(*key).or_default();
                        refused.insert((*part, column.clone()));
                    }
                }
            }
            said.take(
                &readers,
                &anki_rows::kinds(&anki.source),
                &samples,
                layouts,
                keys,
                &anki.refused,
            )?;
            anki.decided.extend(keys);
            return Ok(());
        }
        let _alone = self.background.alone();
        let names = lock(runtime)?.store.anki_names().map_err(stored)?;
        let mut layouts = current(runtime, &readers)?;
        let (kinds, samples) = (
            anki_rows::kinds(&names),
            anki_rows::kept(runtime, &names, true)?,
        );
        said.take(
            &readers,
            &kinds,
            &samples,
            &mut layouts,
            keys,
            &BTreeMap::new(),
        )?;
        layouts::doubt_markup(&kinds, &samples, &mut layouts);
        let decided = keys.iter().copied().collect();
        lock(runtime)?.save_anki_layouts(&layouts, &decided)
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
        anki.find(runtime, &readers, None)?;
        let layouts = anki.layouts.clone().ok_or_else(stale)?;
        let _alone = self.background.alone();
        if offset == 0 {
            lock(runtime)?.save_anki_layouts(&layouts, &anki.decided)?;
            anki.decided.clear();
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
            let key = LayoutKey {
                kind: note.kind,
                deck: note.deck(),
            };
            if layouts.contains_key(&key) {
                parts.entry(key).or_default().push(note);
            }
        }
        let (worker, rows) = (Worker::new(runtime, &readers), NoteRows::new(runtime));
        let kinds = lock(runtime)?.store.anki_names().map_err(stored)?.kinds;
        for (key, notes) in parts {
            let layout: &Layout = &layouts[&key];
            let kind = kinds.get(&key.kind).cloned().unwrap_or_default();
            let mark = layout.mark(&anki_rows::kind(&kind), &readers)?;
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
            let worked =
                rows.work_out(&worker, layout, &kind, &new, Some(&mut files), &mut issues)?;
            let part = match worked {
                Worked::Done(part) => part,
                Worked::Open => continue,
                Worked::Unread => {
                    issues.add(ExchangeIssueReason::Invalid, &kind.name);
                    let doubted = doubt(runtime, key, layout)?;
                    anki.layouts.get_or_insert_default().insert(key, doubted);
                    continue;
                }
            };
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
    let mut groups: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for item in items {
        groups
            .entry(item.package_id.clone())
            .or_default()
            .push(item.origin.clone());
    }
    let guard = lock(runtime)?;
    let groups = groups.into_iter().map(|(package_id, origins)| {
        Ok(ExchangeGroup {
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
) -> Result<(ImportColumns, Option<String>), Failure> {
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
    let kinds: BTreeSet<_> = kind.collect();
    let mine = layouts
        .iter()
        .filter(|(key, layout)| kinds.contains(&key.kind) && layout.setup.columns.word.is_some());
    // A deck that is new there gets what the type has elsewhere.
    let known = mine.max_by_key(|(key, _)| key.deck == deck);
    if let Some((_, layout)) = known {
        let language = layout.setup.language.clone();
        let package = language.and_then(|language| language.package_id);
        return Ok((layout.setup.columns.clone(), package));
    }
    let names = peer
        .field_names(&settings.note_type)
        .map_err(peer_failure)?;
    match <[String; 2]>::try_from(names) {
        Ok([word, meaning]) => {
            let fields = ImportColumns {
                word: Some(word),
                meaning: Some(meaning),
                ..ImportColumns::default()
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
