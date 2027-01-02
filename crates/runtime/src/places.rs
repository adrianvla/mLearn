//! The places for calls that work. Whoever finds none free waits for one, because nothing has begun
//! yet and a screen that was refused stays empty. After a while it is told that the core is busy.
use crate::execution::Failure;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

const AT_ONCE: usize = 3;
/// Longer than an ordinary call takes, and short enough to say something before the learner leaves.
pub(super) const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Places {
    taken: Mutex<usize>,
    freed: Condvar,
}

pub(super) struct Place<'a>(&'a Places);

impl Places {
    pub fn take(
        &self,
        patience: Duration,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<Place<'_>, Failure> {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        let is_waiting = |taken: &mut usize| *taken >= AT_ONCE && !is_cancelled();
        let waited = self.freed.wait_timeout_while(taken, patience, is_waiting);
        let (mut taken, _) = waited.unwrap_or_else(PoisonError::into_inner);
        if is_cancelled() {
            return Err(Failure::Cancelled);
        }
        if *taken >= AT_ONCE {
            return Err(Failure::Busy);
        }
        *taken += 1;
        Ok(Place(self))
    }

    /// Something was cancelled. Whoever waits looks whether it was meant.
    pub fn look_again(&self) {
        drop(self.taken.lock().unwrap_or_else(PoisonError::into_inner));
        self.freed.notify_all();
    }

    #[cfg(test)]
    pub fn taken(&self) -> usize {
        *self.taken.lock().unwrap()
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    #[test]
    fn whoever_waits_for_a_place_stops_at_once_when_it_is_cancelled() {
        let places = Places::default();
        let _all = [(); AT_ONCE].map(|()| places.take(Duration::ZERO, &|| false).ok().unwrap());
        let is_cancelled = AtomicBool::new(false);
        let (looked, looks) = mpsc::channel();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                let look = || {
                    looked.send(()).unwrap();
                    is_cancelled.load(Ordering::SeqCst)
                };
                // Longer than the test may take, so only the cancellation can end the wait.
                places.take(Duration::from_secs(86_400), &look).err()
            });
            // It looked, and it holds the lock until it waits.
            looks.recv_timeout(Duration::from_secs(30)).unwrap();
            is_cancelled.store(true, Ordering::SeqCst);
            places.look_again();
            assert!(matches!(waiting.join().unwrap(), Some(Failure::Cancelled)));
        });
        assert_eq!(places.taken(), AT_ONCE);
    }
}
