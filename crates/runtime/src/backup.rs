//! The backup file: a zip with the profile database, its media and, written last, a manifest with
//! the length and digest of every file. A restore checks all of it in a staging folder first; the
//! current profile changes only in the single transaction that replaces its database.
use crate::{
    Runtime, exchange::ExchangeOwner, exchange_write::now_ms, execution::Failure,
    material_media::asset_path,
};
use mlearn_core::{BackupCommand, BackupCounts, BackupResult, Response};
use mlearn_storage::{ProfileStore, StorageError, check_copy, complete_copy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, TryLockError},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(crate) const MANIFEST: &str = "mlearn-backup.json";
const FORMAT: &str = "mlearn-backup";
const VERSION: u32 = 1;
const MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const DATABASE: &str = "profile.sqlite3";
/// Copies of a replaced profile: `before-restore-<when>.sqlite3`. The profile names the one that
/// belongs to it, so an interrupted or failed restore never costs the earlier way back.
const PREVIOUS: &str = "before-restore-";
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
    match error.into() {
        Failure::Operation(found) => Failure::Protocol("backup_failed", found),
        told => told,
    }
}
fn stored(error: StorageError) -> Failure {
    match error {
        StorageError::Newer => newer(),
        StorageError::Older => older(),
        StorageError::Invalid(found) => Failure::Protocol("backup_failed", found),
        error => error.into(),
    }
}
fn newer() -> Failure {
    Failure::Protocol(
        "backup_newer",
        "This backup was made by a newer version of mLearn".into(),
    )
}
fn older() -> Failure {
    Failure::Protocol(
        "backup_older",
        "This backup was made by an earlier version of mLearn".into(),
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
        exchange: &ExchangeOwner,
        command: BackupCommand,
    ) -> Result<Response, Failure> {
        // A panic in an earlier run leaves only its staging folder behind, which the next clears.
        let _running = match self.0.try_lock() {
            Ok(running) => running,
            Err(TryLockError::Poisoned(running)) => running.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Failure::Busy),
        };
        match command {
            BackupCommand::Restore { .. } => {
                exchange.around_restore(runtime, || execute(runtime, command))
            }
            BackupCommand::Status | BackupCommand::Create { .. } | BackupCommand::Check { .. } => {
                execute(runtime, command)
            }
        }
    }
}

fn execute(runtime: &Arc<Mutex<Runtime>>, command: BackupCommand) -> Result<Response, Failure> {
    let root = lock(runtime)?.root.clone();
    let result = match command {
        BackupCommand::Status => BackupResult::Status {
            previous_at_ms: previous(&*lock(runtime)?)?.and_then(|copy| copy.at_ms),
        },
        BackupCommand::Create { path } => create(runtime, &root, &path)?,
        BackupCommand::Check { path } => {
            let staging = staging(&root)?;
            let manifest = unpack(Path::new(&path), staging.path())?;
            BackupResult::Checked {
                counts: manifest.counts,
                created_at_ms: manifest.created_at_ms,
            }
        }
        BackupCommand::Restore { path } => BackupResult::Restored {
            counts: match path {
                Some(path) => restore(runtime, &root, Path::new(&path))?,
                None => put_back(runtime, &root)?,
            },
        },
    };
    Ok(Response::Backup { result })
}

struct Previous {
    path: PathBuf,
    at_ms: Option<i64>,
}

fn previous(runtime: &Runtime) -> Result<Option<Previous>, Failure> {
    let Some(name) = runtime.store.replaced_copy().map_err(stored)? else {
        return Ok(None);
    };
    let path = runtime.root.join(format!("{PREVIOUS}{name}.sqlite3"));
    Ok(path.is_file().then(|| Previous {
        path,
        at_ms: name.parse().ok(),
    }))
}

/// Removes copies that belong to no profile, and what an interrupted backup or restore left.
pub(crate) fn tidy(runtime: &Runtime) -> io::Result<()> {
    let kept = previous(runtime)
        .map_err(|failure| io::Error::other(failure.to_string()))?
        .map(|copy| copy.path);
    for entry in fs::read_dir(&runtime.root)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(PREVIOUS) && Some(entry.path()) != kept {
            fs::remove_file(entry.path())?;
        }
    }
    match fs::remove_dir_all(runtime.root.join(STAGING)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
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
    // Inside the profile a backup could take the place of the profile itself.
    if parent
        .canonicalize()
        .map_err(disk)?
        .starts_with(root.canonicalize().map_err(disk)?)
    {
        return Err(Failure::Protocol(
            "backup_failed",
            "Choose a folder outside the profile".into(),
        ));
    }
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
    let text =
        serde_json::to_vec(&manifest).map_err(|error| Failure::Operation(error.to_string()))?;
    if text.len() as u64 >= MANIFEST_BYTES {
        return Err(Failure::Protocol(
            "backup_failed",
            "The profile has too many files for one backup".into(),
        ));
    }
    archive.write_all(&text).map_err(disk)?;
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
    let mut file = fs::File::open(path).map_err(disk)?;
    let mut start = Vec::new();
    Read::by_ref(&mut file)
        .take(4)
        .read_to_end(&mut start)
        .map_err(disk)?;
    if !b"PK\x03\x04".starts_with(&start) {
        return Err(foreign());
    }
    file.rewind().map_err(disk)?;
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
            .take(entry.bytes.saturating_add(1));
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
        Ok(counts) if counts == manifest.counts => {}
        Err(error @ (StorageError::Newer | StorageError::Older)) => return Err(stored(error)),
        _ => return Err(damaged()),
    }
    complete_copy(&staging.join(DATABASE)).map_err(|_| damaged())?;
    Ok(manifest)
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
    /// Why a profile that did not open cannot be opened.
    pub fn profile_problem(root: &Path) -> ProfileProblem {
        match check_copy(&root.join(DATABASE)) {
            Err(StorageError::Newer) => ProfileProblem::Newer,
            Err(StorageError::Older) => ProfileProblem::Older,
            _ => ProfileProblem::Unreadable,
        }
    }

    /// Makes room for a new profile. The old database is kept in the returned folder beside it.
    pub fn set_profile_aside(root: &Path) -> Result<PathBuf, String> {
        let kept = keep_database(root, "older")?;
        fs::remove_file(root.join(DATABASE)).map_err(|error| error.to_string())?;
        Ok(kept)
    }

    /// Puts a checked backup in the place of a profile that cannot be opened. The old database is
    /// kept in the returned folder beside it. A profile file exists at every moment in between, so
    /// an interruption never makes the next start begin with an empty one.
    pub fn replace_unreadable(root: &Path, backup: &Path) -> Result<PathBuf, String> {
        let text = |failure: Failure| failure.to_string();
        let staging = staging(root).map_err(text)?;
        let manifest = unpack(backup, staging.path()).map_err(text)?;
        place(root, staging.path(), &manifest).map_err(text)?;
        let kept = keep_database(root, "unreadable")?;
        fs::rename(staging.path().join(DATABASE), root.join(DATABASE))
            .map_err(|error| error.to_string())?;
        Ok(kept)
    }
}

/// Why a profile cannot be opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileProblem {
    Newer,
    Older,
    Unreadable,
}

/// Keeps the current database, with its pending changes, in a new folder beside it.
fn keep_database(root: &Path, reason: &str) -> Result<PathBuf, String> {
    let kept = root.join(format!("{reason}-{}", now_ms()));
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
    Ok(kept)
}

fn put_back(runtime: &Arc<Mutex<Runtime>>, root: &Path) -> Result<BackupCounts, Failure> {
    let staging = staging(root)?;
    let copy = staging.path().join(DATABASE);
    let previous = previous(&*lock(runtime)?)?
        .ok_or_else(|| Failure::Protocol("backup_failed", "There is no restore to undo".into()))?;
    fs::copy(previous.path, &copy).map_err(disk)?;
    check_copy(&copy).map_err(stored)?;
    replace(&mut *lock(runtime)?, &staging, &copy)
}

/// Keeps the current profile as the one that can be put back, then replaces it.
fn replace(
    runtime: &mut Runtime,
    staging: &tempfile::TempDir,
    copy: &Path,
) -> Result<BackupCounts, Failure> {
    let name = now_ms().to_string();
    let current = staging.path().join(&name);
    let kept = runtime.root.join(format!("{PREVIOUS}{name}.sqlite3"));
    runtime.store.copy_to(&current).map_err(stored)?;
    fs::File::open(&current)
        .and_then(|file| file.sync_all())
        .map_err(disk)?;
    fs::rename(&current, &kept).map_err(disk)?;
    let counts = runtime.store.replace_from(copy, &name).map_err(stored)?;
    settle(&mut runtime.store).map_err(stored)?;
    runtime.clear_analyses();
    runtime.review_validations.clear();
    runtime.ocr_admission = None;
    // The restore is done; a copy that could not be cleared now goes at the next start.
    if let Err(error) = tidy(runtime) {
        eprintln!("Old restore copies were not cleared: {error}");
    }
    Ok(counts)
}

/// Work that was running when this database was last written cannot continue.
pub(crate) fn settle(store: &mut ProfileStore) -> Result<(), StorageError> {
    store.interrupt_conversation_generations()?;
    store.interrupt_ocr()?;
    store.interrupt_material_bulk()
}
