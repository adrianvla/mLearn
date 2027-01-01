use crate::{execution::Failure, log::because};
use mlearn_core::{Failure as Told, SourcePart};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// Original bytes identify every local source, independently of its presentation.
pub(super) fn revision(
    path: &Path,
    cancellation: &AtomicU64,
    epoch: u64,
) -> Result<String, Failure> {
    let mut file = File::open(path).map_err(|error| {
        because(
            Told::SourceMissing {
                part: SourcePart::Original,
            },
            &format!("A source could not be opened: {error}"),
        )
    })?;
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
