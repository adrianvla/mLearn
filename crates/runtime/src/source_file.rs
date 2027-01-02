use crate::{execution::Failure, log::because};
use mlearn_core::Failure as Told;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// Why a file that the learner chose cannot be opened. One that is gone is chosen again.
pub(super) fn unopened(error: std::io::Error) -> Failure {
    if error.kind() != std::io::ErrorKind::NotFound {
        return error.into();
    }
    because(Told::NO_SOURCE, &format!("A file is gone: {error}"))
}

/// Original bytes identify every local source, independently of its presentation.
pub(super) fn revision(
    path: &Path,
    cancellation: &AtomicU64,
    epoch: u64,
) -> Result<String, Failure> {
    let mut file = File::open(path).map_err(unopened)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        if cancellation.load(Ordering::Relaxed) != epoch {
            return Err(Failure::Cancelled);
        }
        let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
