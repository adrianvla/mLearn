//! Reads an exchange source (folder or archive) within fixed bounds and stages what an import
//! needs into a private directory. The source itself is only ever opened for reading.
use crate::{execution::Failure, media_format};
use mlearn_core::{
    EXCHANGE_ARCHIVE_BYTES, EXCHANGE_ENTRIES, EXCHANGE_ENTRY_BYTES, EXCHANGE_EXPANDED_BYTES,
    EXCHANGE_RATIO, ExchangeFormat, ExchangeIssue, ExchangeIssueReason, ImportedReview,
    MaterialMediaKind,
};
use mlearn_storage::ExchangeText;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(crate) struct StagedMedia {
    pub path: PathBuf,
    pub kind: MaterialMediaKind,
    pub name: String,
}

impl StagedMedia {
    /// The file at `path` when its bytes are media a Material can hold. Anything else counts as
    /// absent, so the item it belongs to is kept and the file is reported missing.
    pub fn supported(path: PathBuf, kind: MaterialMediaKind, name: String) -> Result<Option<Self>, Failure> {
        let mut header = Vec::new();
        fs::File::open(&path).map_err(io)?.take(16).read_to_end(&mut header).map_err(io)?;
        if media_format::mime(&header, kind).is_ok() {
            return Ok(Some(Self { path, kind, name }));
        }
        fs::remove_file(&path).map_err(io)?;
        Ok(None)
    }
}

pub(crate) struct StagedItem {
    pub origin: String,
    pub language: Option<String>,
    pub package_id: Option<String>,
    pub material_id: Option<String>,
    pub text: ExchangeText,
    /// Complete v3 content when the source carried it (an mLearn archive), without attachments.
    pub full: Option<mlearn_core::MaterialContent>,
    pub media: Vec<StagedMedia>,
    pub reviews: Vec<(String, String, ImportedReview)>,
    pub payload: serde_json::Value,
    pub linked: Vec<(String, ExchangeFormat, serde_json::Value)>,
    pub peer_modified: Option<i64>,
}

/// One word's knowledge as the source recorded it. `resolved` is set only when the source already
/// carried the package's capability and targets (an mLearn archive); otherwise the package resolves
/// the word when it is imported.
pub(crate) struct StagedKnowledge {
    pub origin: String,
    /// The store that first recorded it; an archive keeps the original.
    pub format: ExchangeFormat,
    pub language: Option<String>,
    pub package_id: Option<String>,
    pub word: Option<String>,
    pub kind: mlearn_storage::KnowledgeImportKind,
    pub status: Option<mlearn_core::ImportedKnowledgeStatus>,
    pub at_ms: Option<i64>,
    pub seen: Option<u32>,
    /// Original source language, capability and targets from a versioned export.
    pub resolved: Option<(String, String, Vec<String>)>,
    pub payload: serde_json::Value,
}

pub(crate) struct Staged {
    pub id: String,
    pub format: ExchangeFormat,
    /// Owns the staged media; dropping the staged source removes them.
    pub _directory: tempfile::TempDir,
    pub items: Vec<StagedItem>,
    pub knowledge: Vec<StagedKnowledge>,
}

pub(crate) fn rejected(message: &str) -> Failure {
    Failure::Protocol("exchange_rejected", message.into())
}

/// Counts one issue per (reason, subject); the report lists each kind once with its count.
#[derive(Default)]
pub(crate) struct Issues(BTreeMap<(u8, String), u32>);

impl Issues {
    pub fn add(&mut self, reason: ExchangeIssueReason, subject: &str) {
        let subject: String = subject.chars().take(128).collect();
        *self.0.entry((reason as u8, subject)).or_default() += 1;
    }
    /// Failures first, then what was left out; each kind once with its count.
    pub fn into_list(self) -> Vec<ExchangeIssue> {
        let reasons = [
            ExchangeIssueReason::Unmapped,
            ExchangeIssueReason::MissingMedia,
            ExchangeIssueReason::Invalid,
            ExchangeIssueReason::Conflict,
            ExchangeIssueReason::Rejected,
            ExchangeIssueReason::MissingField,
        ];
        let mut list: Vec<ExchangeIssue> = self
            .0
            .into_iter()
            .map(|((reason, subject), count)| ExchangeIssue {
                reason: reasons[usize::from(reason)],
                subject,
                count,
            })
            .collect();
        list.sort_by_key(|issue| issue.reason == ExchangeIssueReason::Unmapped);
        list.truncate(200);
        list
    }
}

pub(crate) fn media_kind(name: &str) -> Option<MaterialMediaKind> {
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" => Some(MaterialMediaKind::Image),
        "mp3" | "ogg" | "oga" | "wav" | "m4a" | "opus" | "flac" | "aac" => Some(MaterialMediaKind::Audio),
        "mp4" | "webm" | "mov" | "m4v" => Some(MaterialMediaKind::Video),
        _ => None,
    }
}

pub(crate) enum Source {
    Folder(PathBuf),
    Archive {
        archive: zip::ZipArchive<fs::File>,
        expanded: u64,
    },
}

impl Source {
    pub fn open(path: &Path) -> Result<Self, Failure> {
        let metadata = fs::metadata(path).map_err(|_| rejected("The file can't be opened"))?;
        if metadata.is_dir() {
            return Ok(Self::Folder(path.into()));
        }
        if !metadata.is_file() || metadata.len() > EXCHANGE_ARCHIVE_BYTES {
            return Err(rejected("The file is too large to import"));
        }
        let file = fs::File::open(path).map_err(|_| rejected("The file can't be opened"))?;
        let archive = zip::ZipArchive::new(file).map_err(|_| rejected("This file is not a supported export"))?;
        if archive.len() > EXCHANGE_ENTRIES {
            return Err(rejected("The archive holds too many files"));
        }
        Ok(Self::Archive { archive, expanded: 0 })
    }

    pub fn contains(&mut self, name: &str) -> bool {
        match self {
            Self::Folder(root) => root.join(name).is_file(),
            Self::Archive { archive, .. } => archive.index_for_name(name).is_some(),
        }
    }

    /// Copies one named entry to `destination`, enforcing the per-entry, ratio and total bounds
    /// on the bytes actually produced rather than on what the archive header claims.
    pub fn extract(&mut self, name: &str, destination: &Path, limit: u64) -> Result<bool, Failure> {
        self.copy(name, destination, limit, true)
    }

    /// Copies a media file; one that is absent or above the limit is false, so it costs its item
    /// nothing else. Silence and plain pictures compress far beyond the ratio, and the limit
    /// already bounds what one file can take.
    pub fn media(&mut self, name: &str, destination: &Path, limit: u64) -> Result<bool, Failure> {
        let size = match self {
            Self::Folder(root) => fs::metadata(root.join(name)).map_or(0, |file| file.len()),
            Self::Archive { archive, .. } => match archive.index_for_name(name) {
                Some(index) => archive.by_index(index).map_err(|_| rejected("The archive is damaged"))?.size(),
                None => 0,
            },
        };
        if size > limit {
            return Ok(false);
        }
        self.copy(name, destination, limit, false)
    }

    fn copy(&mut self, name: &str, destination: &Path, limit: u64, bounded_ratio: bool) -> Result<bool, Failure> {
        let limit = limit.min(EXCHANGE_ENTRY_BYTES);
        let output = |reader: &mut dyn Read, compressed: Option<u64>| -> Result<u64, Failure> {
            let mut file = fs::File::create(destination).map_err(io)?;
            let mut buffer = [0u8; 65536];
            let mut written = 0u64;
            loop {
                let count = reader.read(&mut buffer).map_err(|_| rejected("The archive is damaged"))?;
                if count == 0 {
                    break;
                }
                written += count as u64;
                if written > limit {
                    return Err(rejected("A file in the archive exceeds the size limit"));
                }
                if let Some(compressed) = compressed
                    && written > 1024 * 1024
                    && written > compressed.max(1) * EXCHANGE_RATIO
                {
                    return Err(rejected("The archive expands beyond a safe ratio"));
                }
                file.write_all(&buffer[..count]).map_err(io)?;
            }
            Ok(written)
        };
        match self {
            Self::Folder(root) => {
                let path = root.join(name);
                if !path.is_file() || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                    return Ok(false);
                }
                let mut file = fs::File::open(path).map_err(io)?;
                output(&mut file, None)?;
                Ok(true)
            }
            Self::Archive { archive, expanded } => {
                let Some(index) = archive.index_for_name(name) else {
                    return Ok(false);
                };
                let mut entry = archive.by_index(index).map_err(|_| rejected("The archive is damaged"))?;
                if entry.size() > limit {
                    return Err(rejected("A file in the archive exceeds the size limit"));
                }
                let compressed = bounded_ratio.then_some(entry.compressed_size());
                let written = output(&mut entry, compressed)?;
                *expanded += written;
                if *expanded > EXCHANGE_EXPANDED_BYTES {
                    return Err(rejected("The archive expands beyond the import limit"));
                }
                Ok(true)
            }
        }
    }

    pub fn text(&mut self, name: &str, staging: &Path, limit: u64) -> Result<Option<String>, Failure> {
        let path = staging.join(format!("text-{:x}", Sha256::digest(name.as_bytes())));
        if !self.extract(name, &path, limit)? {
            return Ok(None);
        }
        let text = fs::read_to_string(&path).map_err(|_| rejected("The archive holds unreadable text"))?;
        fs::remove_file(&path).map_err(io)?;
        Ok(Some(text))
    }
}

pub(crate) fn io(error: std::io::Error) -> Failure {
    Failure::Operation(format!("Exchange staging failed: {error}"))
}

/// Stable identity of a source by its canonical location, size and change time.
pub(crate) fn source_id(path: &Path) -> Result<String, Failure> {
    let canonical = fs::canonicalize(path).map_err(|_| rejected("The file can't be opened"))?;
    let metadata = fs::metadata(&canonical).map_err(io)?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("{}\u{0}{}\u{0}{modified}", canonical.display(), metadata.len()))
    )[..32]
        .to_owned())
}
