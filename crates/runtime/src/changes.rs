//! Lets a screen wait for something that goes on by itself. Whoever changes it holds it as
//! `Watched`, or writes it to the store, and both tell by themselves.
use mlearn_core::Topic;
use std::{
    collections::BTreeMap,
    ops::{Deref, DerefMut},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

/// How long a request waits when nothing changes. It then answers with the same number.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
pub struct Changes(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    counts: BTreeMap<Topic, u32>,
    /// How often everybody who waited was sent home.
    released: u32,
}

impl Changes {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn tell(&self, topic: Topic) {
        let mut state = self.state();
        let count = state.counts.entry(topic).or_default();
        *count = count.wrapping_add(1);
        drop(state);
        self.0.changed.notify_all();
    }

    /// How often the topic changed so far. With the number of before it waits for the next change.
    pub(crate) fn next(&self, topic: Topic, after: Option<u32>) -> u32 {
        let count = |state: &State| state.counts.get(&topic).copied().unwrap_or_default();
        let state = self.state();
        let released = state.released;
        let is_waiting =
            |state: &mut State| after == Some(count(state)) && state.released == released;
        let waited = self
            .0
            .changed
            .wait_timeout_while(state, PATIENCE, is_waiting);
        let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        count(&state)
    }

    /// The host goes away, so nobody waits any longer.
    pub(crate) fn release(&self) {
        self.state().released += 1;
        self.0.changed.notify_all();
    }
}

/// Something in memory that a screen may wait for. Changing it tells, so nobody can forget to.
pub(crate) struct Watched<T> {
    value: Mutex<T>,
    topic: Topic,
    changes: Changes,
}

pub(crate) struct Held<'a, T> {
    value: MutexGuard<'a, T>,
    told: Option<(&'a Changes, Topic)>,
    of: &'a Watched<T>,
}

impl<T> Watched<T> {
    pub(crate) fn new(changes: &Changes, topic: Topic, value: T) -> Self {
        Self {
            value: Mutex::new(value),
            topic,
            changes: changes.clone(),
        }
    }

    pub(crate) fn lock(&self) -> Held<'_, T> {
        Held {
            value: self.value.lock().unwrap_or_else(PoisonError::into_inner),
            told: None,
            of: self,
        }
    }
}

impl<T> Held<'_, T> {
    /// For a change too small to be shown.
    pub(crate) fn quietly(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<T> Deref for Held<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Held<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.told = Some((&self.of.changes, self.of.topic));
        &mut self.value
    }
}

impl<T> Drop for Held<'_, T> {
    fn drop(&mut self) {
        // It is still held here: whoever reads it because of this waits until the change is done.
        if let Some((changes, topic)) = self.told {
            changes.tell(topic);
        }
    }
}

/// Whether progress went on by a hundredth of the whole. Nobody sees less, and telling it makes every
/// screen that waits read again.
pub(crate) fn is_step(before: u32, now: u32, total: u32) -> bool {
    let percent = |done: u32| u64::from(done) * 100 / u64::from(total.max(1));
    percent(before) != percent(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread};

    #[test]
    fn a_long_list_is_told_a_hundred_times_and_its_end_always() {
        let total = 231_775;
        let pages: Vec<u32> = (0..total).step_by(64).chain([total]).collect();
        let told = pages.windows(2).filter(|pair| is_step(pair[0], pair[1], total));
        assert_eq!(told.count(), 100);
        assert!(is_step(total - 1, total, total));
    }

    #[test]
    fn whoever_waits_hears_of_its_own_topic_only_and_of_every_change_before_it_asked() {
        let changes = Changes::default();
        let files = Watched::new(&changes, Topic::Files, 0);
        let begun = changes.next(Topic::Files, None);
        assert_eq!(*files.lock(), 0);
        assert_eq!(changes.next(Topic::Files, None), begun, "reading changes nothing");

        // A change between the question before and this one is told at once.
        *files.lock() = 1;
        let seen = changes.next(Topic::Files, Some(begun));
        assert_ne!(seen, begun);

        let (heard, hears) = mpsc::channel();
        let waiting = changes.clone();
        let waits = thread::spawn(move || {
            heard.send(waiting.next(Topic::Files, Some(seen))).unwrap();
        });
        changes.tell(Topic::Devices);
        *files.lock().quietly() = 2;
        assert!(hears.try_recv().is_err());
        *files.lock() = 3;
        let next = hears.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(next, seen);
        waits.join().unwrap();
    }
}
