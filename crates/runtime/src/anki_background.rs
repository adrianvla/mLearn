//! Whatever a new setup or a new package changes is worked out again from the notes that were kept, a few
//! at a time, while the learner goes on.
use crate::{
    Runtime,
    anki_rows::{self, NoteRows},
    changes::Changes,
    exchange_source::Issues,
    execution::Failure,
    imported::{
        layouts::{self, Layout, Layouts, lock},
        recognize::Readers,
        work::{Worked, Worker},
    },
};
use mlearn_core::Topic;
use mlearn_storage::{LayoutKey, anki_source::AnkiKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak},
    thread::JoinHandle,
};

/// How many notes the background takes at once.
const STEP: u32 = 32;
/// So often the background tries a deck that it cannot work out, before it leaves it until something
/// about the deck changes.
const TRIES: u32 = 3;

impl Runtime {
    pub(crate) fn anki_layouts(&self) -> Result<Layouts, Failure> {
        let layouts = self.store.anki_layouts().map_err(Failure::from)?;
        let layouts = layouts.into_iter();
        Ok(layouts.map(|(key, layout)| (key, Layout(layout))).collect())
    }

    /// `decided`: what the learner said about these just now holds on every device.
    pub(crate) fn save_anki_layouts(
        &mut self,
        layouts: &Layouts,
        decided: &BTreeSet<LayoutKey>,
    ) -> Result<(), Failure> {
        let kept = layouts.iter().map(|(key, layout)| (*key, layout.0.clone()));
        let saved = self.store.save_anki_layouts(&kept.collect(), decided);
        saved.map_err(Failure::from)
    }
}

#[derive(Default)]
struct Signal {
    asked: bool,
    is_closed: bool,
}

/// A deck with the way it is to be worked out.
type Task = (LayoutKey, String);

struct Shared {
    changes: Changes,
    signal: Mutex<Signal>,
    /// How often each of these could not be worked out.
    failed: Mutex<BTreeMap<Task, u32>>,
    changed: Condvar,
    /// Only one import or one step of the background works at a time.
    working: Mutex<()>,
}

/// Works out in the background what a setup or a package changed. It ends with its owner.
pub(crate) struct Background {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Background {
    pub fn new(changes: &Changes) -> Self {
        Self {
            shared: Arc::new(Shared {
                changes: changes.clone(),
                signal: Mutex::default(),
                failed: Mutex::default(),
                changed: Condvar::new(),
                working: Mutex::default(),
            }),
            thread: Mutex::default(),
        }
    }
}

/// Asks the learner about the notes of a deck again.
pub(crate) fn doubt(
    runtime: &Mutex<Runtime>,
    key: LayoutKey,
    layout: &Layout,
) -> Result<Layout, Failure> {
    let doubted = layout.doubted();
    let layouts = Layouts::from([(key, doubted.clone())]);
    lock(runtime)?.save_anki_layouts(&layouts, &BTreeSet::new())?;
    Ok(doubted)
}

/// The setups as they are with the packages of now.
pub(crate) fn current(runtime: &Mutex<Runtime>, readers: &Readers) -> Result<Layouts, Failure> {
    let layouts = lock(runtime)?.anki_layouts()?;
    if layouts.is_empty() || layouts::is_current(readers, &layouts)? {
        return Ok(layouts);
    }
    let source = lock(runtime)?.store.anki_names().map_err(Failure::from)?;
    let (kinds, samples) = (
        anki_rows::kinds(&source),
        anki_rows::kept(runtime, &source, true)?,
    );
    let mut renewed = layouts::renew(readers, &kinds, &samples, &layouts)?;
    layouts::doubt_markup(&kinds, &samples, &mut renewed);
    lock(runtime)?.save_anki_layouts(&renewed, &BTreeSet::new())?;
    Ok(renewed)
}

impl Background {
    /// Looks again whether something is to be done, and starts the work the first time.
    pub fn wake(&self, runtime: &Arc<Mutex<Runtime>>) {
        held(&self.shared.signal).asked = true;
        self.shared.changed.notify_all();
        let mut thread = held(&self.thread);
        if thread.is_none() {
            let (shared, runtime) = (Arc::clone(&self.shared), Arc::downgrade(runtime));
            let started = std::thread::Builder::new()
                .name("anki".into())
                .spawn(move || follow(&shared, &runtime));
            match started {
                Ok(started) => *thread = Some(started),
                Err(error) => eprintln!("Notes are not worked out in the background: {error}"),
            }
        }
    }

    /// How many notes are still to be worked out.
    pub fn left(
        &self,
        worker: &Worker<'_>,
        layouts: &Layouts,
        kinds: &AnkiKinds,
    ) -> Result<u32, Failure> {
        let mut all = 0;
        for (key, mark) in self.shared.tasks(worker, layouts, kinds)? {
            all += lock(worker.runtime)?
                .store
                .anki_left(key, &mark)
                .map_err(Failure::from)?;
        }
        Ok(all)
    }

    /// Nothing else changes cards from Anki meanwhile.
    pub fn alone(&self) -> MutexGuard<'_, ()> {
        held(&self.shared.working)
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        held(&self.shared.signal).is_closed = true;
        self.shared.changed.notify_all();
        if let Some(thread) = held(&self.thread).take() {
            // It can only have panicked, and that was already printed.
            let _ = thread.join();
        }
    }
}

fn follow(shared: &Shared, runtime: &Weak<Mutex<Runtime>>) {
    loop {
        {
            let mut signal = held(&shared.signal);
            while !signal.asked && !signal.is_closed {
                let waited = shared.changed.wait(signal);
                signal = waited.unwrap_or_else(PoisonError::into_inner);
            }
            if signal.is_closed {
                return;
            }
            signal.asked = false;
        }
        loop {
            let Some(runtime) = runtime.upgrade() else {
                return;
            };
            let _alone = held(&shared.working);
            match shared.step(&runtime) {
                Ok(true) => shared.changes.tell(Topic::AnkiNotes),
                Ok(false) => break,
                Err(error) => {
                    // What was not worked out is tried again the next time something changes.
                    eprintln!("Notes from Anki wait: {error}");
                    break;
                }
            }
            if held(&shared.signal).is_closed {
                return;
            }
        }
    }
}

impl Shared {
    /// Works out the next few notes and says whether there may be more. A deck that fails is tried a few
    /// times, and then the next one has its turn.
    fn step(&self, runtime: &Arc<Mutex<Runtime>>) -> Result<bool, Failure> {
        let (installed, gate) = {
            let runtime = lock(runtime)?;
            if runtime.anki_layouts()?.is_empty() {
                return Ok(false);
            }
            (runtime.installed.clone(), Arc::clone(&runtime.guest))
        };
        let readers = Readers::new(&installed, &gate)?;
        let layouts = current(runtime, &readers)?;
        let source = lock(runtime)?.store.anki_names().map_err(Failure::from)?;
        let worker = Worker::new(runtime, &readers);
        for task in self.tasks(&worker, &layouts, &source.kinds)? {
            let (key, mark) = &task;
            let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
            match work_some(&worker, *key, mark, &layouts[key], &kind) {
                Ok(false) => {}
                Ok(true) => {
                    lock(runtime)?.learner.learner.wake(None);
                    return Ok(true);
                }
                Err(error) => {
                    eprintln!("Notes of a deck from Anki wait: {error}");
                    *held(&self.failed).entry(task).or_default() += 1;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The layouts whose notes can be worked out, without those that failed too often.
    fn tasks(
        &self,
        worker: &Worker<'_>,
        layouts: &Layouts,
        kinds: &AnkiKinds,
    ) -> Result<Vec<Task>, Failure> {
        let mut tasks = marks(worker, layouts, kinds)?;
        let failed = held(&self.failed);
        tasks.retain(|task| failed.get(task).is_none_or(|times| *times < TRIES));
        Ok(tasks)
    }
}

/// Works out the next few notes of one layout and says whether there were any.
fn work_some(
    worker: &Worker<'_>,
    key: LayoutKey,
    mark: &str,
    layout: &Layout,
    kind: &AnkiKind,
) -> Result<bool, Failure> {
    let notes = {
        let runtime = lock(worker.runtime)?;
        let ids = runtime.store.anki_pending(key, mark, STEP);
        let notes = runtime.store.anki_notes(&ids.map_err(Failure::from)?);
        notes.map_err(Failure::from)?
    };
    if notes.is_empty() {
        return Ok(false);
    }
    let mut issues = Issues::default();
    let rows = NoteRows::new(worker.runtime);
    if let Worked::Unread = rows.work_out(worker, layout, kind, &notes, None, &mut issues)? {
        doubt(worker.runtime, key, layout)?;
    }
    Ok(true)
}

type AnkiKinds = BTreeMap<i64, AnkiKind>;

/// The marks of the layouts whose notes can be worked out.
fn marks(worker: &Worker<'_>, layouts: &Layouts, kinds: &AnkiKinds) -> Result<Vec<Task>, Failure> {
    let is_settled =
        |layout: &Layout| layout.setup.left_out || layout.is_importable(worker.readers);
    let settled = layouts.iter().filter(|(_, layout)| is_settled(layout));
    let marks = settled.map(|(key, layout)| {
        let kind = kinds.get(&key.kind).cloned().unwrap_or_default();
        Ok((*key, layout.mark(&anki_rows::kind(&kind), worker.readers)?))
    });
    marks.collect()
}
