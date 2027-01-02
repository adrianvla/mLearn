//! What the learner probably manages, and what is worth asking next. The only user of the brain.
//!
//! The brain lives in memory and follows the history, which stays the only authority. It has its
//! own lock and its own worker, so neither opening the app nor any other request waits for it.
mod history;
mod questions;
mod reading;
mod shortlist;
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    exchange_write::now_ms,
    execution::{Failure, declined},
    guest_gate::GuestGate,
};
use mlearn_brain::{Brain, Choice, Learning, Map, Moment, Probe, RULE, Trait, order, Unasked};
use mlearn_core::{
    ChanceBasis, Environment, LearningLine, LearningPause, LearningPoint, LearningReport,
    LearningTrait, LearningValue, LinkChance, LinkChanceQuery, MixUpGuess,
    history::{Answer, Change, Event, LinkEnd, Origin, Record, Share},
};
use mlearn_storage::{
    BrainCache, Chosen, HistoryMark, Left, OwnHistory, ProfileStore, SOLUTION_HELPS, SyncWord};
use questions::{Askable, JustShown, Packages};
use reading::{Reading, Source};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// How long what was shown still gives an answer away.
const SOLUTION_HELPS_MS: i64 = SOLUTION_HELPS * 1_000;
/// A shortlist older than this is made again, because everything fades meanwhile.
const STALE_MS: i64 = 600_000;
/// How long a request waits for the brain before it says that it is getting ready.
const PATIENCE: Duration = Duration::from_secs(10);
/// How many things the packages are asked about in one step of the worker.
const STEP: usize = 64;
/// The brain is built again when so many times more is known, so a long list costs few builds.
const GROWTH: usize = 4;
const GUESSES: usize = 4;
/// How many events a new brain takes at once.
const HANDFUL: usize = 8_192;
/// A brain with no more answers than this is worked out again in a moment, wherever something
/// belongs. In a longer one only what the learner did here counts at once: it comes last.
const AT_ONCE: usize = 512;
/// What was copied is worked in once nothing more has come for so long, or once it is half as much
/// as is known. Then a long import costs few new brains.
const QUIET: Duration = Duration::from_secs(1);

/// How long one part of an answer usually takes this learner. Counted, so the order in which
/// answers arrive changes nothing.
struct Pace {
    seconds: [u32; 121],
}

impl Pace {
    /// Before the first answer that was timed.
    const START: f64 = 10.0;

    fn take(&mut self, answer: &Answer) {
        let Some(ms) = answer.ms.as_ref() else { return };
        let ms = ms.submitted.unwrap_or(ms.answered);
        let parts = answer.parts.len().max(1);
        let seconds = usize::try_from(ms).unwrap_or(usize::MAX) / 1000 / parts;
        self.seconds[seconds.clamp(1, 120)] += 1;
    }

    fn minutes(&self) -> f64 {
        let all: u32 = self.seconds.iter().sum();
        let mut passed = 0;
        let middle = self.seconds.iter().position(|count| {
            passed += count;
            passed * 2 > all
        });
        let seconds = middle.map_or(Self::START, |at| at as f64);
        seconds / 60.0
    }
}

/// What a brain in use has not taken yet. The worker makes another one that has it.
#[derive(Clone, Copy)]
struct Behind {
    definitions: usize,
    others: usize,
    since: Instant,
}

impl Behind {
    fn nothing() -> Self {
        Self {
            definitions: 0,
            others: 0,
            since: Instant::now(),
        }
    }
}

/// What a choice may cost.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effort {
    /// What is known already. Home asks like this.
    Glance,
    /// Everything is looked at before nothing helps, and what was just saved is waited for.
    Look,
    /// The same once the time for waiting is over.
    Settle,
}

impl Effort {
    const fn looks(self) -> bool {
        match self {
            Self::Look | Self::Settle => true,
            Self::Glance => false,
        }
    }
}

/// What the worker does after a step.
enum Rest {
    Done,
    More,
    /// More is probably on its way, and is worked in together.
    Later,
}

/// The brain with the place in the history it has reached.
struct Mind {
    brain: Brain,
    /// The numbers before the first answer, to tell what was learned from what was assumed.
    start: Learning,
    map: u64,
    /// The links it was told of, and the first name of each that has several.
    links: HashSet<LinkEnd>,
    first: HashMap<LinkEnd, LinkEnd>,
    mark: HistoryMark,
    /// Up to where everything the learner did here counts, and up to where everything else does.
    position: i64,
    whole: i64,
    /// The last event that changed what it says.
    seen: i64,
    /// What lies between the two.
    behind: Behind,
    /// How many answers and statements it knows.
    size: usize,
    pace: Pace,
    /// What texts, the Inspector and the solutions of answers showed, with the moment and the
    /// event that is erased with it.
    shown: Vec<(i64, LinkEnd, String)>,
    /// The answers among those events. A solution is named after its answer, which may never come.
    answers: HashSet<String>,
    /// Something was answered that is no candidate yet.
    has_new: bool,
}

#[derive(Default)]
struct Work {
    packages: Packages,
    /// Counts what happened, and up to where the worker has seen it.
    asked: u64,
    done: u64,
    /// Counts the steps of the worker.
    turn: u64,
    /// Up to where everything counts, except for a long list that is still read.
    started: u64,
    /// Candidates whose package makes other questions than it told.
    changed: Vec<String>,
    problem: Option<String>,
}

struct Shared {
    profile: PathBuf,
    cache: PathBuf,
    guest: Arc<GuestGate>,
    mind: RwLock<Option<Mind>>,
    askable: RwLock<Arc<Askable>>,
    /// When the shortlist was made, and where the history was.
    swept: Mutex<(i64, i64)>,
    /// What a package refused to ask although it had said it could.
    refused: Mutex<HashMap<String, Refused>>,
    work: Mutex<Work>,
    changed: Condvar,
    is_closed: AtomicBool,
}

/// A candidate that was refused, and what it was read as afterwards if that is refused too.
struct Refused {
    before: Arc<questions::Subject>,
    after: Option<Arc<questions::Subject>>,
}

/// Asks the brain. Cheap to clone, and never needs the runtime.
#[derive(Clone)]
pub(super) struct Learner(Arc<Shared>);

/// The worker that keeps the brain up to date. It ends with the runtime.
pub(super) struct LearnerWorker {
    pub learner: Learner,
    thread: Option<JoinHandle<()>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn getting_ready() -> Failure {
    Failure::Told(mlearn_core::Failure::NotReady)
}

fn fingerprint(map: &Map) -> u64 {
    let mut hash = DefaultHasher::new();
    for (link, ability) in &map.links {
        (link, &ability.kind, &ability.about).hash(&mut hash);
        ability.frequency.map(f64::to_bits).hash(&mut hash);
    }
    for inference in &map.inferences {
        (&inference.to, &inference.from, &inference.kind).hash(&mut hash);
        inference.helps.map(f64::to_bits).hash(&mut hash);
    }
    for confusion in &map.confusions {
        confusion.confuses.map(f64::to_bits).hash(&mut hash);
    }
    map.renamed.hash(&mut hash);
    hash.finish()
}

/// Every link the learner answered or said something about, with its kind as its package
/// explained it at the time.
fn answered(records: &[Record]) -> BTreeMap<LinkEnd, String> {
    let mut links = BTreeSet::new();
    for record in records {
        match &record.event {
            Event::Answer(answer) => {
                let uses = answer.parts.iter().flat_map(|part| part.need.uses());
                links.extend(uses.map(|link| link.of.clone()));
            }
            Event::Say(say) => links.extend(say.said.on().iter().cloned()),
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    for record in records {
        let Event::Def(def) = &record.event else {
            continue;
        };
        for end in def.ends.keys() {
            let link = LinkEnd {
                link: def.link.clone(),
                end: end.clone(),
            };
            if links.contains(&link) {
                let kind = questions::kind(&def.pkg, &def.kind, end.as_str());
                // Two releases can differ. The order of arrival must not decide.
                let known = found.entry(link).or_insert_with(|| kind.clone());
                if kind < *known {
                    *known = kind;
                }
            }
        }
    }
    found
}

/// On either side, because the clock of another device can be a little ahead.
fn is_fresh(at: i64, now: i64) -> bool {
    (now - at).abs() < SOLUTION_HELPS_MS
}

impl Mind {
    fn new(
        map: Map,
        print: u64,
        mark: HistoryMark,
        position: i64,
    ) -> Self {
        let brain = Brain::new(&map);
        Self {
            start: brain.learning(),
            brain,
            map: print,
            links: map.links.keys().cloned().collect(),
            first: map.renamed.iter().cloned().collect(),
            mark,
            position,
            whole: position,
            seen: position,
            behind: Behind::nothing(),
            size: 0,
            pace: Pace { seconds: [0; 121] },
            shown: Vec::new(),
            answers: HashSet::new(),
            has_new: false,
        }
    }

    /// Takes the whole history in.
    fn fill(&mut self, mut records: Vec<Record>, go_on: history::GoOn<'_>) -> Result<(), Failure> {
        // While it is built there can be two brains, so the history is given back as it is taken:
        // changes first and then in order, so that nothing has to be worked out twice.
        records.sort_by_cached_key(|record| {
            let is_change = matches!(record.event, Event::Edit(_));
            Reverse((!is_change, order(record)))
        });
        while !records.is_empty() {
            let mut next = records.split_off(records.len().saturating_sub(HANDFUL));
            next.reverse();
            records.shrink_to_fit();
            self.take(next);
            go_on()?;
        }
        self.has_new = false;
        Ok(())
    }

    fn knows(&self, link: &LinkEnd) -> bool {
        self.links.contains(self.first.get(link).unwrap_or(link))
    }

    /// How many events it can take at once, whatever they are.
    fn room(&self) -> usize {
        if self.whole == self.position {
            AT_ONCE.saturating_sub(self.size)
        } else {
            0
        }
    }

    /// Whether it is worth waiting for more before all of it is worked in.
    fn is_waiting(&self) -> bool {
        let Behind { others, since, .. } = self.behind;
        // The learner's own answer about something new needs another brain, and never waits.
        !self.has_new && others > 0 && others * 2 < self.size && since.elapsed() < QUIET
    }

    fn follow(&mut self, next: OwnHistory) {
        self.behind.definitions += next.definitions;
        if next.others > 0 {
            self.behind.others += next.others;
            self.behind.since = Instant::now();
        }
        if !next.records.is_empty() {
            self.take(next.records);
            self.seen = next.end;
        }
        self.position = next.end;
        if self.behind.definitions + self.behind.others == 0 {
            self.whole = next.end;
        }
    }

    fn take(&mut self, mut records: Vec<Record>) {
        let is_answer = |record: &&Record| matches!(record.event, Event::Answer(_) | Event::Say(_));
        self.size += records.iter().filter(is_answer).count();
        for record in &records {
            match &record.event {
                Event::Answer(answer) => {
                    self.pace.take(answer);
                    let uses = answer.parts.iter().flat_map(|part| part.need.uses());
                    let links: Vec<_> = uses.map(|link| &link.of).collect();
                    self.has_new |= links.iter().any(|link| !self.knows(link));
                    // An answer this soon after it proves nothing, however fast it seems to fade.
                    let at = match &answer.origin {
                        Origin::Device(stamp) => stamp.t,
                        Origin::Import(import) => import.t,
                    };
                    let of = record.id.as_str();
                    self.answers.insert(of.into());
                    let shown = links.into_iter().map(|link| (at, link.clone(), of.into()));
                    self.shown.extend(shown);
                }
                Event::Say(say) => {
                    self.has_new |= say.said.on().iter().any(|link| !self.knows(link));
                }
                Event::Meeting(met) => {
                    let of = match met.solution() {
                        Some(_) => met.from.id.as_str(),
                        None => record.id.as_str(),
                    };
                    for shown in &met.scaffolds {
                        let given = shown.scaffold.gives.iter();
                        let given = given.filter(|(_, share)| **share == Share::All);
                        let at = met.stamp.t.saturating_add(shown.ms);
                        self.shown
                            .extend(given.map(|(link, _)| (at, link.clone(), of.into())));
                    }
                }
                Event::Edit(edit) if edit.change == Change::Erase => {
                    self.shown.retain(|(_, _, of)| of != edit.of.as_str());
                }
                _ => {}
            }
        }
        // A solution is no text that was met, so nothing is counted from it.
        records.retain(
            |record| !matches!(&record.event, Event::Meeting(met) if met.solution().is_some()),
        );
        self.brain.take_all(&records);
        // By the time it is here: the clock of another device can be far ahead.
        let now = now_ms();
        self.shown.retain(|(at, _, _)| is_fresh(*at, now));
        let left: HashSet<&String> = self.shown.iter().map(|(_, _, of)| of).collect();
        self.answers.retain(|of| left.contains(of));
    }

    fn just_shown(&self, now: i64) -> JustShown {
        let mut all = JustShown::default();
        for (_, link, of) in self.shown.iter().filter(|(at, _, _)| is_fresh(*at, now)) {
            let found = match self.answers.contains(of) {
                true => &mut all.answered,
                false => &mut all.beside,
            };
            found.insert(link.clone());
        }
        all
    }
}

impl LearnerWorker {
    pub fn start(root: &Path, guest: Arc<GuestGate>) -> Self {
        let shared = Arc::new(Shared {
            profile: root.join("profile.sqlite3"),
            cache: root.join("brain-cache.sqlite3"),
            guest,
            mind: RwLock::new(None),
            askable: RwLock::default(),
            swept: Mutex::new((i64::MIN, -1)),
            refused: Mutex::default(),
            work: Mutex::default(),
            changed: Condvar::new(),
            is_closed: AtomicBool::new(false),
        });
        let learner = Learner(shared);
        let worker = learner.clone();
        let thread = std::thread::Builder::new()
            .name("learner".into())
            .spawn(move || worker.follow());
        if let Err(error) = &thread {
            held(&learner.0.work).problem = Some(error.to_string());
        }
        Self {
            learner,
            thread: thread.ok(),
        }
    }
}

impl Drop for LearnerWorker {
    fn drop(&mut self) {
        self.learner.close();
        if let Some(thread) = self.thread.take() {
            // It can only have panicked, and that was already printed.
            let _ = thread.join();
        }
    }
}

impl Learner {
    /// Something was saved, or the packages are others now.
    pub fn wake(&self, packages: Option<&Packages>) {
        let mut work = held(&self.0.work);
        if let Some(packages) = packages {
            work.packages.clone_from(packages);
        }
        work.asked += 1;
        self.0.changed.notify_all();
    }

    /// Waits a moment until everything that was saved so far counts, or until Review can start
    /// while a long list is still read.
    pub fn is_ready(&self) -> bool {
        self.wake(None);
        let work = held(&self.0.work);
        let until = work.asked;
        let is_waiting =
            |work: &mut Work| work.done < until && work.started < until && !self.is_closed();
        let waited = self
            .0
            .changed
            .wait_timeout_while(work, PATIENCE, is_waiting);
        let (mut work, _) = waited.unwrap_or_else(PoisonError::into_inner);
        let is_done = !is_waiting(&mut work);
        drop(work);
        is_done && self.mind().is_some()
    }

    /// How many cards have copied answers that do not count yet.
    pub fn uncounted(&self) -> Result<u32, Failure> {
        if held(&self.0.work).problem.is_some() {
            return Ok(0);
        }
        let whole = self.mind().as_ref().map_or(0, |mind| mind.whole);
        let cards = self.store()?.copied_after(whole).map_err(declined)?;
        if cards > 0 {
            self.wake(None);
        }
        Ok(cards)
    }

    /// Lets the worker go one step further. Nothing: the time is up.
    fn wait_a_step(&self, until: Instant) -> Option<()> {
        self.wake(None);
        let work = held(&self.0.work);
        let turn = work.turn;
        let left = until.saturating_duration_since(Instant::now());
        let waited = self
            .0
            .changed
            .wait_timeout_while(work, left, |work| work.turn == turn && !self.is_closed());
        let (work, _) = waited.unwrap_or_else(PoisonError::into_inner);
        (work.turn != turn).then_some(())
    }

    /// The app is closing. Whoever waits for the brain hears of it at once, and the worker stops
    /// before its next piece.
    pub fn close(&self) {
        self.0.is_closed.store(true, Ordering::Release);
        drop(held(&self.0.work));
        self.0.changed.notify_all();
    }

    fn is_closed(&self) -> bool {
        self.0.is_closed.load(Ordering::Acquire)
    }

    /// Asked between the pieces of everything that can take long.
    fn go_on(&self) -> Result<(), Failure> {
        if self.is_closed() {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }

    fn mind(&self) -> RwLockReadGuard<'_, Option<Mind>> {
        self.0.mind.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn askable(&self) -> Arc<Askable> {
        let askable = self.0.askable.read();
        askable.unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn store(&self) -> Result<ProfileStore, Failure> {
        ProfileStore::open_to_read(&self.0.profile).map_err(declined)
    }

    fn follow(&self) {
        let (mut reading, mut rest, mut seen) = (None, Rest::Done, 0);
        loop {
            let (until, packages, changed) = {
                let mut work = held(&self.0.work);
                let changed = &self.0.changed;
                match rest {
                    Rest::More => {}
                    Rest::Later => {
                        let is_quiet = |work: &mut Work| work.asked == seen && !self.is_closed();
                        let waited = changed.wait_timeout_while(work, QUIET, is_quiet);
                        work = waited.unwrap_or_else(PoisonError::into_inner).0;
                    }
                    Rest::Done => {
                        let is_idle =
                            |work: &mut Work| work.asked == work.done && !self.is_closed();
                        let waited = changed.wait_while(work, is_idle);
                        work = waited.unwrap_or_else(PoisonError::into_inner);
                    }
                }
                seen = work.asked;
                if self.is_closed() {
                    return;
                }
                let changed = std::mem::take(&mut work.changed);
                (work.asked, work.packages.clone(), changed)
            };
            let result = self.step(&packages, &changed, &mut reading);
            let has_question = !self.askable().short.first.is_empty();
            let mut work = held(&self.0.work);
            if has_question {
                work.started = until;
            }
            (rest, work.problem) = match result {
                Ok(rest) => (rest, None),
                Err(error) => (Rest::Done, Some(error.to_string())),
            };
            if matches!(rest, Rest::Done) {
                work.done = until;
            }
            work.turn += 1;
            self.0.changed.notify_all();
        }
    }

    /// Does a small part of what there is to do, and says what comes after it.
    fn step(
        &self,
        packages: &Packages,
        changed: &[String],
        reading: &mut Option<Reading>,
    ) -> Result<Rest, Failure> {
        let store = self.store()?;
        self.catch_up(&store)?;
        self.define(&store)?;
        let cache = BrainCache::open(&self.0.cache, &questions::made_by()).map_err(declined)?;
        let source = Source {
            store: &store,
            cache: &cache,
            packages,
            gate: &self.0.guest,
            go_on: &|| self.go_on(),
        };
        let history = store.history_mark().map_err(declined)?;
        let (is_thought, is_waiting) = self.mind().as_ref().map_or((false, false), |mind| {
            let is_whole = mind.mark == history && !mind.has_new && mind.behind.others == 0;
            (is_whole, mind.is_waiting())
        });
        let mark = store.candidate_mark().map_err(declined)?;
        let mut now = match reading.take() {
            Some(now)
                if (is_thought || is_waiting)
                    && now.mark == mark
                    && now.until().is_none_or(|until| until > now_ms())
                    && now.is_about(packages)? =>
            {
                now
            }
            before => Reading::new(&source, before)?,
        };
        if !changed.is_empty() {
            now.forget(&source, changed)?;
        }
        let was_near = now.is_near();
        if !now.is_told() {
            now.tell(&source, STEP)?;
        } else if !was_near {
            now.look_around(&source, STEP)?;
        }
        let before = self.askable();
        let known = before.subjects.len();
        let is_other = !changed.is_empty()
            || (before.mark, before.until) != (now.mark, now.until())
            || !before.is_about(packages)?;
        let is_more = now.is_told() || now.told() >= known.max(1) * GROWTH;
        let is_whole = now.is_told() && now.is_near();
        let is_due = !is_waiting
            && (!is_thought
                || is_whole && !was_near
                || (is_other || known != now.told()) && is_more);
        if is_due {
            let askable = now.askable(&before);
            self.think(&store, &askable)?;
            let askable = Arc::new(askable);
            let shared = self.0.askable.write();
            *shared.unwrap_or_else(PoisonError::into_inner) = askable.clone();
            self.sweep(&store, &askable, true)?;
        } else {
            self.sweep(&store, &before, false)?;
        }
        *reading = Some(now);
        Ok(match (is_whole, is_waiting) {
            (false, _) => Rest::More,
            (true, true) => Rest::Later,
            (true, false) => Rest::Done,
        })
    }

    /// What links mean changes no number, so it needs no new brain.
    fn define(&self, store: &ProfileStore) -> Result<(), Failure> {
        let known = self.mind().as_ref().map(|mind| {
            let is_only_that = mind.behind.definitions > 0 && mind.behind.others == 0;
            (mind.whole, mind.position, is_only_that)
        });
        let Some((whole, position, true)) = known else {
            return Ok(());
        };
        let records = history::definitions(store, whole, position, &|| self.go_on())?;
        let mut lock = self.0.mind.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(mind) = lock.as_mut().filter(|mind| mind.position == position) {
            mind.take(records);
            mind.whole = position;
            mind.behind = Behind::nothing();
        }
        Ok(())
    }

    /// Builds the brain again where the one in use was told another map or another history. The
    /// old one goes on answering until the new one is there.
    fn think(&self, store: &ProfileStore, askable: &Askable) -> Result<(), Failure> {
        let mark = store.history_mark().map_err(declined)?;
        let renamed = store.renamed_links();
        let print = fingerprint(&askable.map(BTreeMap::new(), renamed.clone()));
        let is_right = self.mind().as_ref().is_some_and(|mind| {
            let is_whole = !mind.has_new && mind.behind.others == 0;
            mind.map == print && mind.mark == mark && is_whole
        });
        if is_right {
            return Ok(());
        }
        let (position, records) = history::read(store, 0, &|| self.go_on())?;
        let map = askable.map(answered(&records), renamed);
        let mut mind = Mind::new(map, print, mark, position);
        mind.fill(records, &|| self.go_on())?;
        loop {
            let mut lock = self.0.mind.write().unwrap_or_else(PoisonError::into_inner);
            // Building took a while. Whoever asks next must not find an answer missing.
            let is_behind = lock.as_ref().is_some_and(|old| {
                old.mark.is_same_history(&mind.mark) && old.position > mind.position
            });
            if !is_behind {
                let old = lock.replace(mind);
                // Giving a long history back takes a while too, and nobody has to wait for that.
                drop(lock);
                drop(old);
                return Ok(());
            }
            drop(lock);
            let next = history::next(store, mind.position, mind.room())?;
            mind.follow(next);
        }
    }

    /// Everything the learner did here counts. What was copied or arrived from another device can be
    /// very much and belong before everything else, so in a long history the worker takes it.
    fn catch_up(&self, store: &ProfileStore) -> Result<(), Failure> {
        let mark = store.history_mark().map_err(declined)?;
        loop {
            let known = self.mind().as_ref().map(|mind| {
                let is_same = mind.mark.is_same_history(&mark);
                is_same.then(|| (mind.position, mind.room()))
            });
            let Some(known) = known else { return Ok(()) };
            let Some((position, room)) = known else {
                // A backup was restored: nothing it knows is true any more.
                let mut lock = self.0.mind.write().unwrap_or_else(PoisonError::into_inner);
                let old = lock.take();
                drop(lock);
                drop(old);
                return Ok(());
            };
            let next = history::next(store, position, room)?;
            if next.end == position {
                return Ok(());
            }
            let mut lock = self.0.mind.write().unwrap_or_else(PoisonError::into_inner);
            // Somebody else may have gone on meanwhile, so what was read may not follow any more.
            if let Some(mind) = lock.as_mut().filter(|mind| mind.position == position) {
                mind.follow(next);
                return Ok(());
            }
        }
    }

    fn next(
        &self,
        askable: &Askable,
        probes: &[Probe],
        moment: &Moment,
        now: i64,
        seed: u64,
    ) -> Option<Choice> {
        let mind = self.mind();
        let goals = askable.goals_of(probes, now);
        let brain = &mind.as_ref()?.brain;
        Some(brain.next(probes, &goals, moment, now, seed))
    }

    /// Goes through everything that may be asked and keeps what can win.
    fn sweep(
        &self,
        store: &ProfileStore,
        askable: &Arc<Askable>,
        is_new: bool,
    ) -> Result<(), Failure> {
        let now = now_ms();
        let Some(seen) = self.mind().as_ref().map(|mind| mind.seen) else {
            return Ok(());
        };
        if !is_new && self.is_swept(seen, now) {
            return Ok(());
        }
        let (shown, minutes) = self.around(store, now)?;
        let everything = (0..askable.all.len()).collect();
        if self
            .shorten(askable, everything, &shown, minutes, now)
            .is_some()
        {
            *held(&self.0.swept) = (now, seen);
        }
        Ok(())
    }

    /// Whether everything was looked at since the last event, and not too long ago.
    fn is_swept(&self, seen: i64, now: i64) -> bool {
        let (at, reached) = *held(&self.0.swept);
        reached == seen && now - at < STALE_MS
    }

    /// Looks at some questions and keeps those that can win after what was shown, also for whoever
    /// asks next. Nothing: the brain is not there.
    fn shorten(
        &self,
        askable: &Arc<Askable>,
        questions: Vec<usize>,
        shown: &JustShown,
        minutes: f64,
        now: i64,
    ) -> Option<Arc<Askable>> {
        let moment = review();
        let seed = u64::try_from(now).unwrap_or(0);
        let spare = (questions.len() < askable.all.len()).then(|| questions.clone());
        // Review can be about one language, so the best of each are kept.
        let mut short = shortlist::Short::default();
        for questions in askable.by_language(questions) {
            let best = shortlist::shortlist(questions, seed, &mut |block| {
                if self.is_closed() {
                    return None;
                }
                let (probes, places) = askable.probes(block.iter().copied(), shown, minutes);
                let choice = self.next(askable, &probes, &moment, now, 0)?;
                Some(shortlist::named(&choice, &probes, &places))
            })?;
            short.first.extend(best.first);
            short.spare.extend(best.spare);
        }
        short.first.sort_unstable();
        short.spare.sort_unstable();
        // The spare ones go on being spare until everything is looked at again.
        short.spare = spare.unwrap_or(short.spare);
        let shorter = Arc::new(askable.with_short(short));
        let lock = self.0.askable.write();
        let mut lock = lock.unwrap_or_else(PoisonError::into_inner);
        if Arc::ptr_eq(&lock.all, &askable.all) {
            *lock = shorter.clone();
        }
        Some(shorter)
    }

    /// Nothing helps now. What was missed and is left.
    fn left(&self, askable: &Askable, language: Option<&str>, now: i64) -> Option<Vec<Left>> {
        let mind = self.mind();
        let brain = &mind.as_ref()?.brain;
        let asked = (0..askable.all.len()).filter(|at| askable.is_of(*at, language));
        let parts = asked.flat_map(|at| &askable.question(at).parts);
        let left = parts.filter_map(|part| {
            let has_tries = brain.has_tries(&part.link, now)?;
            let link = part.link.clone();
            Some(Left { link, has_tries })
        });
        Some(left.collect())
    }

    /// What was shown a moment ago, and how long one part of a question takes.
    fn around(&self, store: &ProfileStore, now: i64) -> Result<(JustShown, f64), Failure> {
        let cues = store.review_open_cues(now / 1000).map_err(declined)?;
        let mind = self.mind();
        let Some(mind) = mind.as_ref() else {
            let beside = cues.into_iter().collect();
            let shown = JustShown {
                beside,
                ..JustShown::default()
            };
            return Ok((shown, Pace::START / 60.0));
        };
        let mut shown = mind.just_shown(now);
        shown.beside.extend(cues);
        Ok((shown, mind.pace.minutes()))
    }

    fn problem(&self) -> Result<(), Failure> {
        match &held(&self.0.work).problem {
            Some(problem) => Err(Failure::Operation(problem.clone())),
            None => Ok(()),
        }
    }

    /// What Review asks next, if anything helps, about one language if it names one. The same
    /// command gets the same choice.
    pub fn choose(
        &self,
        packages: &Packages,
        language: Option<&str>,
        command_id: &str,
        now: i64,
    ) -> Result<Chosen, Failure> {
        let store = self.store()?;
        let mut hash = DefaultHasher::new();
        command_id.hash(&mut hash);
        let seed = hash.finish();
        let until = Instant::now() + PATIENCE;
        loop {
            self.catch_up(&store)?;
            let chosen = self.take(&store, packages, language, now, seed, Effort::Look)?;
            if let Some(chosen) = chosen {
                return Ok(chosen);
            }
            self.problem()?;
            if self.wait_a_step(until).is_none() {
                let chosen = self.take(&store, packages, language, now, seed, Effort::Settle)?;
                return chosen.ok_or_else(getting_ready);
            }
        }
    }

    /// Nothing: the worker knows more in a moment.
    fn take(
        &self,
        store: &ProfileStore,
        packages: &Packages,
        language: Option<&str>,
        now: i64,
        seed: u64,
        effort: Effort,
    ) -> Result<Option<Chosen>, Failure> {
        let mut askable = self.askable();
        let mark = store.candidate_mark().map_err(declined)?;
        let mut is_behind = askable.is_partial
            || askable.mark != mark
            || !askable.is_open(now)
            || !askable.is_about(packages)?;
        let (shown, minutes) = self.around(store, now)?;
        let (mut is_spare, mut is_whole) = (false, false);
        loop {
            let first = askable.short.first.iter().copied();
            let first = first.filter(|at| askable.is_of(*at, language));
            let (probes, places) = askable.probes(first, &shown, minutes);
            let Some(choice) = self.next(&askable, &probes, &review(), now, seed) else {
                return Ok(None);
            };
            let Some(&first) = choice.ask.first() else {
                if is_behind {
                    return Ok(None);
                }
                // Nothing on the shortlist helps. Everything is looked at only before Review ends.
                let (first, spare) = (&askable.short.first, &askable.short.spare);
                let mut wider = None;
                if !is_spare && first.len() < spare.len() {
                    is_spare = true;
                    wider = Some(spare.clone());
                } else if !is_whole && first.len() < askable.all.len() {
                    is_whole = true;
                    if effort.looks() {
                        wider = Some((0..askable.all.len()).collect());
                    } else if !self.has_looked(now) {
                        return Ok(None);
                    }
                }
                if let Some(wider) = wider {
                    let Some(shorter) = self.shorten(&askable, wider, &shown, minutes, now) else {
                        return Ok(None);
                    };
                    askable = shorter;
                    continue;
                }
                if !askable.has_any(language)
                    && let Some(package) = &askable.missing
                    && language.is_none_or(|language| language == package)
                {
                    return Err(Failure::Operation(format!(
                        "Review language package {package} is unavailable; install it and retry"
                    )));
                }
                let releases = packages.values().map(|package| &package.manifest);
                let releases = releases.map(|one| (one.id.clone(), one.version.clone()));
                // Only Review says why it ends.
                let left = if effort.looks() {
                    self.left(&askable, language, now)
                } else {
                    Some(Vec::new())
                };
                let Some(left) = left else {
                    return Ok(None);
                };
                let releases = releases.collect();
                return Ok(Some(chosen(choice, None, left, Vec::new(), releases)));
            };
            // A word that was saved a moment ago is still being read, and comes before a second try.
            let is_shown = !given_away(&probes, &choice).is_empty();
            if effort == Effort::Look && is_behind && is_shown {
                return Ok(None);
            }
            let question = askable.question(places[first].0);
            let subject = askable.all[places[first].0].0.clone();
            let links: Vec<_> = choice
                .ask
                .iter()
                .map(|&at| question.parts[places[at].1].link.clone())
                .collect();
            let made = {
                let _slot = self.0.guest.lock()?;
                questions::admission(store, packages, &subject, question, &links)
            };
            // One word that cannot be asked does not hold up the others.
            if let Ok(Some(admission)) = made {
                let releases = [(
                    admission.package_id.clone(),
                    admission.package_version.clone(),
                )];
                let given_away = given_away(&probes, &choice);
                return Ok(Some(chosen(
                    choice,
                    Some(admission),
                    Vec::new(),
                    given_away,
                    releases.into(),
                )));
            }
            is_behind |= self.is_read_again(&subject);
            askable = Arc::new(askable.without(&subject));
        }
    }

    /// Has a refused candidate read again, once. Whether that is still to come.
    fn is_read_again(&self, subject: &Arc<questions::Subject>) -> bool {
        let key = questions::key(&subject.candidate);
        let mut refused = held(&self.0.refused);
        if let Some(known) = refused.get_mut(&key) {
            if Arc::ptr_eq(&known.before, subject) {
                return true;
            }
            if Arc::ptr_eq(known.after.get_or_insert_with(|| subject.clone()), subject) {
                return false;
            }
        }
        let before = subject.clone();
        let after = None;
        refused.insert(key.clone(), Refused { before, after });
        held(&self.0.work).changed.push(key);
        true
    }

    fn has_looked(&self, now: i64) -> bool {
        let seen = self.mind().as_ref().map(|mind| mind.seen);
        seen.is_some_and(|seen| self.is_swept(seen, now))
    }

    /// Whether Review of a language would ask something if it was opened now. Nothing is interrupted by it, so
    /// anything that helps is enough. The worker looks at everything, so nobody waits for that.
    pub fn has_question(&self, language: &str, now: i64) -> Result<bool, Failure> {
        let store = self.store()?;
        self.catch_up(&store)?;
        let askable = self.askable();
        let language = Some(language);
        if !askable.has_any(language) && askable.missing.as_deref() == language {
            return Ok(false);
        }
        let packages = held(&self.0.work).packages.clone();
        let Some(chosen) = self.take(&store, &packages, language, now, 0, Effort::Glance)? else {
            self.problem()?;
            return Err(getting_ready());
        };
        Ok(chosen.admission.is_some())
    }

    /// What the learner may have taken a link for, the likeliest first.
    pub fn guesses(&self, link: &LinkEnd) -> Vec<MixUpGuess> {
        let askable = self.askable();
        let written = askable.written();
        let mind = self.mind();
        let own = written.get(link);
        let mix_ups = mind.as_ref().map(|mind| mind.brain.mix_ups());
        let seen = mix_ups.iter().flatten().filter_map(|mix_up| {
            let other = if mix_up.one == *link {
                &mix_up.other
            } else if mix_up.other == *link {
                &mix_up.one
            } else {
                return None;
            };
            let (shown, kind) = written.get(other)?;
            let is_alike = own.is_some_and(|(_, own)| own == kind);
            is_alike.then(|| (other.clone(), (*shown).to_owned()))
        });
        let mut titles: BTreeSet<String> =
            own.map(|(cue, _)| (*cue).to_owned()).into_iter().collect();
        let mut guesses: Vec<_> = seen.chain(askable.easily_mixed_up(link)).collect();
        guesses.retain(|(other, shown)| other != link && titles.insert(shown.clone()));
        guesses.truncate(GUESSES);
        let guesses = guesses.into_iter();
        guesses
            .map(|(link, shown)| MixUpGuess {
                link,
                shown,
                sound: None,
                meaning: None,
            })
            .collect()
    }

    /// Takes in what was answered since the last look.
    pub fn refresh(&self) -> Result<(), Failure> {
        let store = self.store()?;
        self.catch_up(&store)?;
        Ok(())
    }

    /// What an answer about each of these words is worth. No worth: it was asked in this sitting or
    /// shown a moment ago. Nothing at all: the brain is not there yet.
    pub fn worth_asking(&self, words: &[SyncWord], now: i64) -> Option<Vec<Option<f64>>> {
        let mind = self.mind();
        let mind = mind.as_ref()?;
        let shown = mind.just_shown(now);
        let unasked = words.iter().map(|word| Unasked {
            link: word.link.clone(),
            about: word.about.clone(),
            frequency: word.per_million.map(|times| times / 1_000_000.0),
        });
        let worth = mind.brain.worth_asking(&unasked.collect::<Vec<_>>(), now);
        let is_over = |link: &LinkEnd| {
            mind.brain.is_tried(link, now)
                || shown.answered.contains(link)
                || shown.beside.contains(link)
        };
        let each = words.iter().zip(worth);
        Some(each.map(|(word, worth)| (!is_over(&word.link)).then_some(worth)).collect())
    }

    /// Nothing while the brain is getting ready, also about a link that it only hears of with what
    /// was just said: until the next one is there, it would give the reason from before.
    pub fn chances(
        &self,
        query: &LinkChanceQuery,
        now: i64,
    ) -> Result<Option<Vec<LinkChance>>, Failure> {
        let store = self.store()?;
        self.catch_up(&store)?;
        let grounds = query.links.iter();
        let grounds = grounds.map(|asked| store.grounds(&asked.link).map_err(declined));
        let grounds = grounds.collect::<Result<Vec<_>, _>>()?;
        let is_near = self.askable().is_near;
        let mind = self.mind();
        let is_new = |mind: &Mind| {
            let mut said = query.links.iter().zip(&grounds);
            mind.has_new && said.any(|(asked, (_, last))| last.is_some() && !mind.knows(&asked.link))
        };
        Ok(mind.as_ref().filter(|mind| !is_new(mind)).map(|mind| {
            let each = query
                .links
                .iter()
                .zip(grounds)
                .map(|(asked, (basis, last))| {
                    let link = &asked.link;
                    let is_known = mind.knows(link);
                    // Nobody answered it and nothing asks it, so it is as likely as any of its kind.
                    let kind = questions::kind(&query.package_id, &asked.kind, link.end.as_str());
                    let usual = questions::usual(&kind).filter(|_| !is_known);
                    let chance = mind.brain.chance(usual.as_ref().unwrap_or(link), now);
                    LinkChance {
                        link: link.clone(),
                        manages: chance.manages,
                        between: chance.between,
                        basis: if chance.why.answers > 0.0 {
                            ChanceBasis::Answers
                        } else {
                            basis
                        },
                        answers: chance.why.answers,
                        misses: chance.why.misses,
                        last,
                        works_out: (is_known && is_near).then_some(chance.works_out),
                        through: chance.why.through,
                    }
                });
            each.collect()
        }))
    }

    pub fn learning(&self) -> Result<Option<LearningReport>, Failure> {
        self.catch_up(&self.store()?)?;
        let askable = self.askable();
        let labels = askable.labels();
        let mind = self.mind();
        Ok(mind.as_ref().map(|mind| {
            let learning = mind.brain.learning();
            let each = learning.now.iter().zip(&mind.start.now).enumerate();
            let lines = each.filter_map(|(at, (now, start))| {
                let named = labels.get(now.kind.as_str());
                if named.is_none() && !now.kind.is_empty() {
                    // Its package is gone, so nobody can say what it is called.
                    return None;
                }
                let before = learning.before.iter().filter_map(|(when, habits)| {
                    let habit = habits.get(at)?;
                    Some(LearningPoint {
                        at: *when,
                        value: habit.value,
                        error: habit.error,
                    })
                });
                Some(LearningLine {
                    about: about(now.about),
                    package_id: named.map(|(package, _)| (*package).to_owned()),
                    label: named.map(|(_, label)| (*label).to_owned()),
                    now: LearningValue {
                        value: now.value,
                        error: now.error,
                    },
                    before: before.collect(),
                    // As long as more than half of the doubt is left, it is mostly an assumption.
                    too_little: now.error * 2.0 > start.error,
                })
            });
            LearningReport {
                lines: lines.collect(),
                pause: learning
                    .pause
                    .map(|(began, days, forgotten)| LearningPause {
                        began,
                        days,
                        forgotten_days: forgotten,
                    }),
            }
        }))
    }
}

/// The learner opened Review, so the time is given.
fn review() -> Moment {
    Moment {
        environment: Environment::Review,
        interruption: 0.0,
    }
}

/// What is asked although it was shown a moment ago, in the words the brain was told it.
fn given_away(probes: &[Probe], choice: &Choice) -> Vec<LinkEnd> {
    let asked = choice.ask.iter().map(|&at| &probes[at].ask);
    let links = asked.flat_map(|ask| {
        let given = mlearn_core::history::given_away(&ask.scaffolds);
        let uses = ask.need.uses().into_iter().map(|link| &link.of);
        uses.filter(move |link| given.get(link) == Some(&Share::All))
    });
    links.cloned().collect()
}

fn chosen(
    choice: Choice,
    admission: Option<mlearn_core::ReviewAdmission>,
    left: Vec<Left>,
    given_away: Vec<LinkEnd>,
    releases: BTreeMap<String, String>,
) -> Chosen {
    Chosen {
        admission,
        left,
        given_away,
        releases,
        options: choice.options,
        took: choice.took,
        draw: choice.draw,
        rule: RULE.into(),
        goals: choice.goals,
        guess: choice.guess,
    }
}

fn about(what: Trait) -> LearningTrait {
    match what {
        Trait::KnownBefore => LearningTrait::KnownBefore,
        Trait::OrderMatters => LearningTrait::OrderMatters,
        Trait::Holds => LearningTrait::Holds,
        Trait::OwnRatingWeaker => LearningTrait::OwnRatingWeaker,
        Trait::HasteWeaker => LearningTrait::HasteWeaker,
        Trait::RatesHigh => LearningTrait::RatesHigh,
        Trait::PartHelpEnough => LearningTrait::PartHelpEnough,
        Trait::WorksOut => LearningTrait::WorksOut,
    }
}
