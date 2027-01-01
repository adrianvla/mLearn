//! Fixture lifetime admission for the language host's one process-wide guest.
use std::ops::Deref;
use std::sync::{Mutex, MutexGuard};

static GUEST_FIXTURE: Mutex<()> = Mutex::new(());

pub(crate) struct NativeTestProfile {
    directory: tempfile::TempDir,
    _guest: Option<MutexGuard<'static, ()>>,
}

impl NativeTestProfile {
    pub fn new() -> Self {
        // Scoped guest calls deliberately return Busy across independent owners.
        // Serialize fixtures, not their worker threads or production execution.
        // The mutex protects admission only; a failed test cannot poison data.
        let guest = GUEST_FIXTURE
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        Self {
            directory: tempfile::tempdir().unwrap(),
            _guest: Some(guest),
        }
    }

    /// A second profile for a test that holds the first one.
    pub fn beside(_first: &Self) -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
            _guest: None,
        }
    }
}

/// What a failed test left is often the only way to see why it failed.
impl Drop for NativeTestProfile {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.directory.disable_cleanup(true);
            eprintln!("The profile is kept in {}", self.directory.path().display());
        }
    }
}

impl Deref for NativeTestProfile {
    type Target = tempfile::TempDir;

    fn deref(&self) -> &Self::Target {
        &self.directory
    }
}
