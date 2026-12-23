//! Attacks on backup, restore and import by reviewers who wrote none of it.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{Runtime, RuntimeExecutor};
use mlearn_storage::anki_collection::{AnkiDeckExport, AnkiNote, write_anki_collection};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, write::SimpleFileOptions};

struct App {
    _dir: tempfile::TempDir,
    root: PathBuf,
    app: RuntimeExecutor,
}
impl App {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        let app = open(&root).unwrap();
        Self { _dir: dir, root, app }
    }
    fn file(&self, name: &str) -> PathBuf {
        self._dir.path().join(name)
    }
    fn send(&self, request: Value) -> Value {
        serde_json::from_str(&self.app.execute(&request.to_string())).unwrap()
    }
    fn save(&self, phrase: &str) -> Value {
        self.send(json!({"type": "create_material", "command": {"commandId": phrase, "distinct": true, "content": {
            "packageId": "package", "targetId": null, "packageRevision": null, "sense": null, "phrase": phrase,
            "reading": "", "meaning": "meaning", "context": "", "notes": "", "examples": [], "source": null, "attachments": []}}}))
    }
    fn create(&self, file: &Path) -> Value {
        self.send(json!({"type": "backup", "command": {"kind": "create", "path": file}}))
    }
    fn restore(&self, file: Option<&Path>) -> Value {
        self.send(json!({"type": "backup", "command": {"kind": "restore", "path": file}}))
    }
    fn items(&self) -> i64 {
        Connection::open(self.root.join("profile.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM materials", [], |r| r.get(0))
            .unwrap()
    }
    fn locked<T>(&self, work: impl FnOnce() -> T) -> T {
        let other = Connection::open(self.root.join("profile.sqlite3")).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let result = work();
        other.execute_batch("ROLLBACK").unwrap();
        result
    }
}
fn open(root: &Path) -> Result<RuntimeExecutor, String> {
    Runtime::open(root, CodePolicy::MobileBundled, None, vec![]).map(RuntimeExecutor::new)
}

fn rewrite(file: &Path, to: &Path, database: impl Fn(&Path), manifest: impl Fn(&mut Value)) {
    let mut archive = zip::ZipArchive::new(Cursor::new(fs::read(file).unwrap())).unwrap();
    let mut read = |name: &str| {
        let mut bytes = Vec::new();
        archive.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        bytes
    };
    let work = tempfile::tempdir().unwrap();
    let copy = work.path().join("copy");
    fs::write(&copy, read("profile.sqlite3")).unwrap();
    database(&copy);
    let bytes = fs::read(&copy).unwrap();
    let mut header: Value = serde_json::from_slice(&read("mlearn-backup.json")).unwrap();
    assert_eq!(header["files"].as_array().unwrap().len(), 1);
    header["files"][0]["bytes"] = json!(bytes.len());
    header["files"][0]["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
    manifest(&mut header);
    let mut writer = zip::ZipWriter::new(fs::File::create(to).unwrap());
    for (name, bytes) in [("profile.sqlite3", bytes), ("mlearn-backup.json", header.to_string().into_bytes())] {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
}

/// The learner restores an old backup, wants it back, and the first try to undo fails.
#[test]
fn r01_an_undo_that_fails_can_be_tried_again() {
    let app = App::new();
    let file = app.file("old.zip");
    app.save("one");
    app.create(&file);
    app.save("two");
    assert_eq!(app.restore(Some(&file))["type"], "backup");
    assert_eq!(app.items(), 1);
    let failed = app.locked(|| app.restore(None));
    assert_eq!(failed["type"], "error", "{failed}");
    let again = app.restore(None);
    assert_eq!(again["type"], "backup", "{again}");
    assert_eq!(app.items(), 2, "the profile from before the restore is gone");
}

/// A restore that fails must not replace what can still be undone.
#[test]
fn r02_a_failed_restore_leaves_the_earlier_undo_alone() {
    let app = App::new();
    let file = app.file("old.zip");
    app.save("one");
    app.create(&file);
    app.save("two");
    app.restore(Some(&file));
    let failed = app.locked(|| app.restore(Some(&file)));
    assert_eq!(failed["type"], "error", "{failed}");
    app.restore(None);
    assert_eq!(app.items(), 2, "a restore that changed nothing removed the way back");
}

/// A backup whose database lost one table that nothing checks.
#[test]
fn r03_a_database_that_is_not_a_whole_profile_is_refused() {
    let app = App::new();
    let (file, bad) = (app.file("good.zip"), app.file("bad.zip"));
    app.save("one");
    app.create(&file);
    app.save("two");
    rewrite(
        &file,
        &bad,
        |db| Connection::open(db).unwrap().execute_batch("DROP TABLE device_peers").unwrap(),
        |_| {},
    );
    let answer = app.restore(Some(&bad));
    let items = app.items();
    let undo = app.restore(None);
    let after = app.create(&app.file("after.zip"));
    println!("restore {answer}\nundo {undo}\nnew backup {after}");
    assert_eq!(answer["type"], "error", "accepted; then undo said {undo} and a new backup said {after}");
    assert_eq!(items, 2);
}

#[test]
fn r04_a_length_no_file_can_have_is_refused_and_later_backups_still_run() {
    let app = App::new();
    let (file, bad) = (app.file("good.zip"), app.file("bad.zip"));
    app.save("one");
    app.create(&file);
    rewrite(&file, &bad, |_| {}, |m| m["files"][0]["bytes"] = json!(u64::MAX));
    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.restore(Some(&bad))));
    let after = app.create(&app.file("after.zip"));
    println!("restore {answer:?}\nnew backup {after}");
    assert_eq!(after["type"], "backup", "no backup or restore works until the app restarts");
    assert_eq!(answer.expect("panicked")["code"], "backup_damaged");
}

/// Two hundred cut or changed copies: each is refused, or restores exactly the same.
#[test]
fn r05_no_damaged_copy_changes_the_profile() {
    let app = App::new();
    let file = app.file("good.zip");
    for i in 0..30 {
        app.save(&format!("item {i}"));
    }
    app.create(&file);
    app.save("later");
    let whole = fs::read(&file).unwrap();
    let bad = app.file("bad.zip");
    let mut accepted = Vec::new();
    for i in 0..200usize {
        let at = whole.len() * i / 200;
        let mut bytes = whole.clone();
        if i % 2 == 0 {
            bytes.truncate(at);
        } else {
            bytes[at] ^= 1 << (i % 8);
        }
        fs::write(&bad, bytes).unwrap();
        if app.restore(Some(&bad))["type"] == "backup" {
            accepted.push((i, app.items()));
            app.restore(None);
        }
        assert_eq!(app.items(), 31, "copy {i} changed the profile");
    }
    println!("copies whose damage touches no content: {accepted:?}");
    assert!(accepted.iter().all(|(_, items)| *items == 30));
}

/// Items are saved without a pause while a backup is written, restored and undone.
#[test]
fn r06_work_in_progress_survives_backup_restore_and_undo() {
    let app = App::new();
    let file = app.file("during.zip");
    app.save("first");
    let refused = std::thread::scope(|scope| {
        let writer = scope.spawn(|| (0..300).filter(|i| app.save(&format!("item {i}"))["type"] != "material_written").count());
        for _ in 0..4 {
            assert_eq!(app.create(&file)["type"], "backup");
            assert_eq!(app.restore(Some(&file))["type"], "backup");
            assert_eq!(app.restore(None)["type"], "backup");
        }
        writer.join().unwrap()
    });
    assert_eq!(refused, 0);
    let sound: String = Connection::open(app.root.join("profile.sqlite3"))
        .unwrap()
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sound, "ok");
    let App { _dir, root, app } = app;
    drop(app);
    assert!(open(&root).is_ok());
}

fn deck(path: &Path, media: &[(&str, Vec<u8>, CompressionMethod)]) {
    let work = tempfile::tempdir().unwrap();
    let collection = work.path().join("collection.anki2");
    let note = |id: i64, front: String| AnkiNote {
        id,
        guid: format!("g{id}"),
        note_type: "Basic".into(),
        fields: vec![("Front".into(), front), ("Back".into(), "meaning".into())],
        tags: vec![],
        modified: 1_733_000_000,
        reviews: vec![],
    };
    let mut notes: Vec<_> = media.iter().enumerate().map(|(i, (name, ..))| note(i as i64 + 1, format!("word {i} [sound:{name}]"))).collect();
    notes.push(note(1000, "a word without media".into()));
    write_anki_collection(
        &collection,
        &AnkiDeckExport { deck: "Deck".into(), note_type: "Basic".into(), field_names: vec!["Front".into(), "Back".into()], notes },
        1_733_000_000_000,
    )
    .unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let names: serde_json::Map<String, Value> = media.iter().enumerate().map(|(i, (name, ..))| (i.to_string(), json!(name))).collect();
    for (name, bytes) in [("collection.anki2", fs::read(&collection).unwrap()), ("media", Value::Object(names).to_string().into_bytes())] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    for (i, (_, bytes, method)) in media.iter().enumerate() {
        zip.start_file(i.to_string(), SimpleFileOptions::default().compression_method(*method)).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}
fn wav(bytes: usize) -> Vec<u8> {
    let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    wav.resize(bytes, 0);
    wav
}
fn inspected(name: &str, media: &[(&str, Vec<u8>, CompressionMethod)]) -> Value {
    let app = App::new();
    let path = app.file(name);
    deck(&path, media);
    app.send(json!({"type": "exchange", "command": {"action": "inspect", "path": path}}))
}

/// Thirty seconds of silence compress far better than the archive limit allows.
#[test]
fn r07_a_silent_recording_does_not_cost_the_deck() {
    let answer = inspected("silent.apkg", &[("silence.wav", wav(3_000_000), CompressionMethod::Deflated)]);
    assert_eq!(answer["type"], "exchange", "the whole deck is refused: {answer}");
    assert_eq!(answer["result"]["preview"]["groups"][0]["items"], 2);
}

#[test]
fn r08_one_recording_over_the_size_limit_does_not_cost_the_deck() {
    let answer = inspected("large.apkg", &[("lecture.wav", wav(130 * 1024 * 1024), CompressionMethod::Stored)]);
    assert_eq!(answer["type"], "exchange", "the whole deck is refused: {answer}");
    assert_eq!(answer["result"]["preview"]["groups"][0]["items"], 2);
}
