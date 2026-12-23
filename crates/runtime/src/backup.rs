//! The backup file: a zip with the profile database, its media and, written last, a manifest with
//! the length and digest of every file. A restore checks all of it in a staging folder first; the
//! current profile changes only in the single transaction that replaces its database.
use crate::{Runtime, exchange_write::now_ms, execution::Failure, material_media::asset_path};
use mlearn_core::{BackupCommand, BackupCounts, BackupResult, Response};
use mlearn_storage::{ProfileStore, StorageError, check_copy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const MANIFEST: &str = "mlearn-backup.json";
const FORMAT: &str = "mlearn-backup";
const VERSION: u32 = 1;
const MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const DATABASE: &str = "profile.sqlite3";
const PREVIOUS: &str = "before-restore.sqlite3";
const STAGING: &str = "backup-staging";
/// Everything of the learner's beside the database. Each file is named by its content or by the
/// revision it holds. Language packages are downloaded again and never come from a backup file.
const FOLDERS: [&str; 4] = ["authored", "documents", "document-assets", "imports"];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    path: String,
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: String,
    version: u32,
    created_at_ms: i64,
    counts: BackupCounts,
    files: Vec<Entry>,
}

fn lock(runtime: &Arc<Mutex<Runtime>>) -> Result<MutexGuard<'_, Runtime>, Failure> {
    runtime
        .lock()
        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
}
fn disk(error: io::Error) -> Failure {
    Failure::Protocol("backup_failed", error.to_string())
}
fn stored(error: StorageError) -> Failure {
    match error {
        StorageError::Newer => newer(),
        error => Failure::Protocol("backup_failed", error.to_string()),
    }
}
fn newer() -> Failure {
    Failure::Protocol(
        "backup_newer",
        "This backup was made by a newer version of mLearn".into(),
    )
}
fn damaged() -> Failure {
    Failure::Protocol(
        "backup_damaged",
        "This backup is incomplete or damaged".into(),
    )
}
fn foreign() -> Failure {
    Failure::Protocol(
        "backup_unsupported",
        "This file is not an mLearn backup".into(),
    )
}

/// Runs one backup or restore at a time: they share the staging folder.
#[derive(Default)]
pub(crate) struct BackupOwner(Mutex<()>);

impl BackupOwner {
    pub(crate) fn execute(
        &self,
        runtime: &Arc<Mutex<Runtime>>,
        command: BackupCommand,
    ) -> Result<Response, Failure> {
        let _running = self.0.try_lock().map_err(|_| Failure::Busy)?;
        execute(runtime, command)
    }
}

fn execute(runtime: &Arc<Mutex<Runtime>>, command: BackupCommand) -> Result<Response, Failure> {
    let root = lock(runtime)?.root.clone();
    let result = match command {
        BackupCommand::Status => BackupResult::Status {
            previous_at_ms: previous(&root),
        },
        BackupCommand::Create { path } => create(runtime, &root, &path)?,
        BackupCommand::Restore { path } => BackupResult::Restored {
            counts: match path {
                Some(path) => restore(runtime, &root, Path::new(&path))?,
                None => put_back(runtime, &root)?,
            },
        },
    };
    Ok(Response::Backup { result })
}

fn previous(root: &Path) -> Option<i64> {
    let modified = fs::metadata(root.join(PREVIOUS)).ok()?.modified().ok()?;
    let age = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(age.as_millis()).ok()
}

/// A folder of its own on the profile's disk, so that finished files move into place at once.
/// Only one backup or restore runs at a time; what an interrupted one left behind goes first.
fn staging(root: &Path) -> Result<tempfile::TempDir, Failure> {
    let staging = root.join(STAGING);
    match fs::remove_dir_all(&staging) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(disk(error)),
        _ => {}
    }
    fs::create_dir_all(&staging).map_err(disk)?;
    tempfile::tempdir_in(&staging).map_err(disk)
}

fn hashed(from: &mut impl Read, to: &mut impl Write) -> io::Result<(u64, String)> {
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut bytes = 0;
    loop {
        let count = from.read(&mut buffer)?;
        if count == 0 {
            return Ok((bytes, format!("{:x}", digest.finalize())));
        }
        digest.update(&buffer[..count]);
        to.write_all(&buffer[..count])?;
        bytes += count as u64;
    }
}

/// Finished files below one folder, as paths relative to the profile with `/` between parts.
fn list(root: &Path, folder: &str, files: &mut Vec<String>) -> io::Result<()> {
    let entries = match fs::read_dir(root.join(folder)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let path = format!("{folder}/{name}");
        if entry.file_type()?.is_dir() {
            list(root, &path, files)?;
        } else if !name.starts_with('.') && !name.ends_with(".part") {
            files.push(path);
        }
    }
    Ok(())
}

fn create(runtime: &Arc<Mutex<Runtime>>, root: &Path, path: &str) -> Result<BackupResult, Failure> {
    let destination = Path::new(path);
    let parent = destination
        .parent()
        .filter(|parent| !path.is_empty() && path.len() <= 4096 && parent.is_dir())
        .ok_or_else(|| {
            Failure::Protocol(
                "backup_failed",
                "Choose a folder to save the backup in".into(),
            )
        })?;
    let staging = staging(root)?;
    let database = staging.path().join(DATABASE);
    let mut paths = Vec::new();
    let (counts, media) = {
        // The database and the list of files come from the same moment.
        let runtime = lock(runtime)?;
        for folder in FOLDERS {
            list(root, folder, &mut paths).map_err(disk)?;
        }
        (
            runtime.store.copy_to(&database).map_err(stored)?,
            runtime.store.all_authored_media().map_err(stored)?,
        )
    };
    let mut missing = 0;
    for media in &media {
        let path = asset_path(Path::new(""), media)?;
        missing += u32::from(!paths.iter().any(|known| Path::new(known) == path));
    }
    let temporary = tempfile::NamedTempFile::new_in(parent).map_err(disk)?;
    let mut archive = ZipWriter::new(temporary.reopen().map_err(disk)?);
    let zipped =
        |error: zip::result::ZipError| Failure::Protocol("backup_failed", error.to_string());
    let mut files = Vec::new();
    for path in std::iter::once(DATABASE.to_owned()).chain(paths) {
        let (source, compression) = if path == DATABASE {
            (database.clone(), CompressionMethod::Deflated)
        } else {
            (root.join(&path), CompressionMethod::Stored)
        };
        let mut source = fs::File::open(source).map_err(disk)?;
        let options = SimpleFileOptions::default()
            .compression_method(compression)
            .large_file(true);
        archive.start_file(&path, options).map_err(zipped)?;
        let (bytes, sha256) = hashed(&mut source, &mut archive).map_err(disk)?;
        files.push(Entry {
            path,
            bytes,
            sha256,
        });
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        version: VERSION,
        created_at_ms: now_ms(),
        counts,
        files,
    };
    archive
        .start_file(MANIFEST, SimpleFileOptions::default())
        .map_err(zipped)?;
    serde_json::to_writer(&mut archive, &manifest)
        .map_err(|error| Failure::Operation(error.to_string()))?;
    archive.finish().map_err(zipped)?.sync_all().map_err(disk)?;
    temporary
        .persist(destination)
        .map_err(|error| disk(error.error))?;
    Ok(BackupResult::Created { counts, missing })
}

fn allowed(path: &str) -> bool {
    path == DATABASE
        || Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            && !path.contains(['\\', ':'])
            && path
                .split_once('/')
                .is_some_and(|(folder, _)| FOLDERS.contains(&folder))
}

/// Unpacks a backup and checks every byte of it. Nothing outside the staging folder is touched.
fn unpack(path: &Path, staging: &Path) -> Result<Manifest, Failure> {
    let file = fs::File::open(path).map_err(disk)?;
    // A backup that was cut short has no directory at its end.
    let mut archive = ZipArchive::new(file).map_err(|_| damaged())?;
    let mut text = Vec::new();
    archive
        .by_name(MANIFEST)
        .map_err(|_| foreign())?
        .take(MANIFEST_BYTES)
        .read_to_end(&mut text)
        .map_err(|_| damaged())?;
    let header: serde_json::Value = serde_json::from_slice(&text).map_err(|_| damaged())?;
    if header["format"] != FORMAT {
        return Err(foreign());
    }
    if header["version"]
        .as_u64()
        .is_some_and(|version| version > u64::from(VERSION))
    {
        return Err(newer());
    }
    let manifest: Manifest = serde_json::from_value(header).map_err(|_| damaged())?;
    let named: BTreeSet<&str> = manifest
        .files
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    if named.len() != manifest.files.len()
        || archive.len() != named.len() + 1
        || !named.contains(DATABASE)
        || !named.iter().all(|path| allowed(path))
    {
        return Err(damaged());
    }
    for entry in &manifest.files {
        let target = staging.join(&entry.path);
        fs::create_dir_all(target.parent().ok_or_else(damaged)?).map_err(disk)?;
        let mut output = fs::File::create(&target).map_err(disk)?;
        let mut input = archive
            .by_name(&entry.path)
            .map_err(|_| damaged())?
            .take(entry.bytes + 1);
        let (bytes, sha256) = match hashed(&mut input, &mut output) {
            // The archive reports its own damage as invalid data; anything else is this disk.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData
                        | io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::InvalidInput
                ) =>
            {
                return Err(damaged());
            }
            result => result.map_err(disk)?,
        };
        if bytes != entry.bytes || sha256 != entry.sha256 {
            return Err(damaged());
        }
        output.sync_all().map_err(disk)?;
    }
    match check_copy(&staging.join(DATABASE)) {
        Ok(counts) if counts == manifest.counts => Ok(manifest),
        Err(StorageError::Newer) => Err(newer()),
        _ => Err(damaged()),
    }
}

fn restore(
    runtime: &Arc<Mutex<Runtime>>,
    root: &Path,
    path: &Path,
) -> Result<BackupCounts, Failure> {
    let staging = staging(root)?;
    let manifest = unpack(path, staging.path())?;
    place(root, staging.path(), &manifest)?;
    replace(
        &mut *lock(runtime)?,
        &staging,
        &staging.path().join(DATABASE),
    )
}

/// Files go first. Until the database changes, they are only unused files beside the profile.
fn place(root: &Path, staging: &Path, manifest: &Manifest) -> Result<(), Failure> {
    for entry in manifest.files.iter().filter(|entry| entry.path != DATABASE) {
        let target = root.join(&entry.path);
        if fs::File::open(&target).is_ok_and(|mut file| {
            hashed(&mut file, &mut io::sink()).is_ok_and(|(_, sha256)| sha256 == entry.sha256)
        }) {
            continue;
        }
        fs::create_dir_all(target.parent().ok_or_else(damaged)?).map_err(disk)?;
        fs::rename(staging.join(&entry.path), &target).map_err(disk)?;
    }
    Ok(())
}

impl Runtime {
    /// Whether this profile cannot be opened because a newer version wrote it.
    pub fn profile_is_newer(root: &Path) -> bool {
        matches!(check_copy(&root.join(DATABASE)), Err(StorageError::Newer))
    }

    /// Puts a checked backup in the place of a profile that cannot be opened. The old database is
    /// kept in the returned folder beside it. A profile file exists at every moment in between, so
    /// an interruption never makes the next start begin with an empty one.
    pub fn replace_unreadable(root: &Path, backup: &Path) -> Result<PathBuf, String> {
        let text = |failure: Failure| failure.to_string();
        let staging = staging(root).map_err(text)?;
        let manifest = unpack(backup, staging.path()).map_err(text)?;
        place(root, staging.path(), &manifest).map_err(text)?;
        let kept = root.join(format!("unreadable-{}", now_ms()));
        fs::create_dir(&kept).map_err(|error| error.to_string())?;
        let pending = ["profile.sqlite3-wal", "profile.sqlite3-shm"];
        for name in pending.into_iter().chain([DATABASE]) {
            let old = root.join(name);
            if old.exists() {
                fs::hard_link(&old, kept.join(name))
                    .or_else(|_| fs::copy(&old, kept.join(name)).map(drop))
                    .map_err(|error| error.to_string())?;
            }
        }
        // Pending changes of the old database must never be applied to the new one.
        for name in pending.map(|name| root.join(name)) {
            if name.exists() {
                fs::remove_file(name).map_err(|error| error.to_string())?;
            }
        }
        fs::rename(staging.path().join(DATABASE), root.join(DATABASE))
            .map_err(|error| error.to_string())?;
        Ok(kept)
    }
}

fn put_back(runtime: &Arc<Mutex<Runtime>>, root: &Path) -> Result<BackupCounts, Failure> {
    let staging = staging(root)?;
    let copy = staging.path().join(DATABASE);
    fs::copy(root.join(PREVIOUS), &copy).map_err(disk)?;
    check_copy(&copy).map_err(stored)?;
    replace(&mut *lock(runtime)?, &staging, &copy)
}

/// Keeps the current profile as the one that can be put back, then replaces it.
fn replace(
    runtime: &mut Runtime,
    staging: &tempfile::TempDir,
    copy: &Path,
) -> Result<BackupCounts, Failure> {
    let current: PathBuf = staging.path().join(PREVIOUS);
    runtime.store.copy_to(&current).map_err(stored)?;
    fs::File::open(&current)
        .and_then(|file| file.sync_all())
        .map_err(disk)?;
    fs::rename(&current, runtime.root.join(PREVIOUS)).map_err(disk)?;
    let counts = runtime.store.replace_from(copy).map_err(stored)?;
    settle(&mut runtime.store).map_err(stored)?;
    runtime.analysis_cache.clear();
    runtime.review_validations.clear();
    runtime.ocr_admission = None;
    Ok(counts)
}

/// Work that was running when this database was last written cannot continue.
pub(crate) fn settle(store: &mut ProfileStore) -> Result<(), StorageError> {
    store.interrupt_conversation_generations()?;
    store.interrupt_ocr()?;
    store.interrupt_material_bulk()
}
