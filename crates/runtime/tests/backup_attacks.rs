//! Attacks on backup, restore and import by reviewers who wrote none of it.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{catalog::Manifest, BundledPackage, Runtime, RuntimeExecutor};
use mlearn_storage::anki_collection::{write_anki_collection, AnkiDeckExport, AnkiNote};
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Cursor, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use zip::{write::SimpleFileOptions, CompressionMethod};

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
        Self {
            _dir: dir,
            root,
            app,
        }
    }
    fn file(&self, name: &str) -> PathBuf {
        self._dir.path().join(name)
    }
    fn send(&self, request: Value) -> Value {
        serde_json::from_str(&self.app.execute(&request.to_string())).unwrap()
    }
    fn save(&self, phrase: &str) -> Value {
        self.send(json!({"type": "create_material", "command": {"commandId": phrase, "distinct": true, "content": {
            "packageId": "package", "itemId": null, "packageRevision": null, "sense": null, "phrase": phrase,
            "sound": "", "meaning": "meaning", "context": "", "notes": "", "examples": [], "source": null, "attachments": []}}}))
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
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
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
    for (name, bytes) in [
        ("profile.sqlite3", bytes),
        ("mlearn-backup.json", header.to_string().into_bytes()),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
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
    assert_eq!(
        app.items(),
        2,
        "the profile from before the restore is gone"
    );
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
    assert_eq!(
        app.items(),
        2,
        "a restore that changed nothing removed the way back"
    );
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
        |db| {
            Connection::open(db)
                .unwrap()
                .execute_batch("DROP TABLE device_peers")
                .unwrap()
        },
        |_| {},
    );
    let answer = app.restore(Some(&bad));
    let items = app.items();
    let undo = app.restore(None);
    let after = app.create(&app.file("after.zip"));
    println!("restore {answer}\nundo {undo}\nnew backup {after}");
    assert_eq!(
        answer["type"], "error",
        "accepted; then undo said {undo} and a new backup said {after}"
    );
    assert_eq!(items, 2);
}

#[test]
fn r04_a_length_no_file_can_have_is_refused_and_later_backups_still_run() {
    let app = App::new();
    let (file, bad) = (app.file("good.zip"), app.file("bad.zip"));
    app.save("one");
    app.create(&file);
    rewrite(
        &file,
        &bad,
        |_| {},
        |m| m["files"][0]["bytes"] = json!(u64::MAX),
    );
    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.restore(Some(&bad))));
    let after = app.create(&app.file("after.zip"));
    println!("restore {answer:?}\nnew backup {after}");
    assert_eq!(
        after["type"], "backup",
        "no backup or restore works until the app restarts"
    );
    assert_eq!(answer.expect("panicked")["failure"]["why"], "damaged");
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
        let writer = scope.spawn(|| {
            (0..300)
                .filter(|i| app.save(&format!("item {i}"))["type"] != "material_written")
                .count()
        });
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
    let mut notes: Vec<_> = media
        .iter()
        .enumerate()
        .map(|(i, (name, ..))| note(i as i64 + 1, format!("word {i} [sound:{name}]")))
        .collect();
    notes.push(note(1000, "a word without media".into()));
    write_anki_collection(
        &collection,
        &AnkiDeckExport {
            deck: "Deck".into(),
            note_type: "Basic".into(),
            field_names: vec!["Front".into(), "Back".into()],
            notes,
        },
        1_733_000_000_000,
    )
    .unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let names: serde_json::Map<String, Value> = media
        .iter()
        .enumerate()
        .map(|(i, (name, ..))| (i.to_string(), json!(name)))
        .collect();
    for (name, bytes) in [
        ("collection.anki2", fs::read(&collection).unwrap()),
        ("media", Value::Object(names).to_string().into_bytes()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    for (i, (_, bytes, method)) in media.iter().enumerate() {
        zip.start_file(
            i.to_string(),
            SimpleFileOptions::default().compression_method(*method),
        )
        .unwrap();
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
    let answer =
        app.send(json!({"type": "exchange", "command": {"action": "inspect", "path": path}}));
    assert_eq!(
        answer["type"], "exchange",
        "the whole deck is refused: {answer}"
    );
    let source = &answer["result"]["preview"]["source"];
    app.send(json!({"type": "exchange", "command": {"action": "imported_sets", "source": source}}))
}

/// Thirty seconds of silence compress far better than the archive limit allows.
#[test]
fn r07_a_silent_recording_does_not_cost_the_deck() {
    let answer = inspected(
        "silent.apkg",
        &[("silence.wav", wav(3_000_000), CompressionMethod::Deflated)],
    );
    assert_eq!(
        answer["result"]["sets"]["sets"][0]["rows"], 2,
        "{answer}"
    );
}

#[test]
fn r08_one_recording_over_the_size_limit_does_not_cost_the_deck() {
    let answer = inspected(
        "large.apkg",
        &[(
            "lecture.wav",
            wav(130 * 1024 * 1024),
            CompressionMethod::Stored,
        )],
    );
    assert_eq!(
        answer["result"]["sets"]["sets"][0]["rows"], 2,
        "{answer}"
    );
}

const ENGLISH: &str = "org.mlearn.english";
fn english() -> BundledPackage {
    let cdn = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&fs::read(cdn.join("bundle.json")).unwrap()).unwrap();
    let manifest = manifests.into_iter().find(|m| m.id == ENGLISH).unwrap();
    BundledPackage {
        code: fs::read(cdn.join(&manifest.code.path)).unwrap(),
        assets: manifest
            .assets
            .iter()
            .map(|(key, asset)| (key.clone(), fs::read(cdn.join(&asset.path)).unwrap().into()))
            .collect(),
        manifest,
    }
}

fn png(index: u32, name: &str) -> Vec<u8> {
    fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
        let mut crc = u32::MAX;
        for byte in kind.iter().chain(data) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        [
            &(data.len() as u32).to_be_bytes(),
            kind,
            data,
            &(!crc).to_be_bytes(),
        ]
        .concat()
    }
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]),
        chunk(b"tEXt", format!("Comment\0{name} {index}").as_bytes()),
        chunk(
            b"IDAT",
            &[0x78, 0x9c, 0x63, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01],
        ),
        chunk(b"IEND", &[]),
    ]
    .concat()
}

fn with_language() -> App {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("profile");
    let app = speaking(&root);
    App {
        _dir: dir,
        root,
        app,
    }
}
fn speaking(root: &Path) -> RuntimeExecutor {
    RuntimeExecutor::new(
        Runtime::open(root, CodePolicy::MobileBundled, None, vec![english()]).unwrap(),
    )
}
fn archive(path: &Path, name: &str, count: usize) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let mut items = Vec::new();
    for i in 0..count {
        zip.start_file(
            format!("media/{name}-{i}.png"),
            SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&png(i as u32, name)).unwrap();
        items.push(json!({"id": format!("{name}-{i}"), "content": {"packageId": ENGLISH, "itemId": null, "packageRevision": null, "sense": null,
            "phrase": format!("{name} {i}"), "sound": "", "meaning": "m", "context": "", "notes": "", "examples": [], "source": null, "attachments": []},
            "media": [{"file": format!("{name}-{i}.png"), "kind": "image", "name": format!("{name}-{i}.png")}], "origins": [], "reviews": []}));
    }
    zip.start_file("mlearn-exchange.json", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(
        json!({"format": "mlearn-exchange", "version": 1, "items": items})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    zip.finish().unwrap();
}
impl App {
    fn exchange(&self, command: Value) -> Value {
        self.send(json!({"type": "exchange", "command": command}))
    }
    /// Until the end, or until the runtime says that the file has to be chosen again.
    fn import(&self, file: &Path, each: impl Fn(u64)) {
        let preview = self.exchange(json!({"action": "inspect", "path": file}));
        let source = preview["result"]["preview"]["source"].clone();
        let mut offset = json!(0);
        while !offset.is_null() {
            let reply = self.exchange(json!({"action": "import", "source": source, "language": null, "packageId": ENGLISH, "offset": offset}));
            if reply["failure"]["what"] == "file" {
                return;
            }
            assert_eq!(reply["type"], "exchange", "{preview} {reply}");
            offset = reply["result"]["progress"]["next"].clone();
            each(offset.as_u64().unwrap_or(u64::MAX));
        }
    }
    /// Pictures the database names whose file is not there.
    fn lost_media(&self) -> usize {
        let db = Connection::open(self.root.join("profile.sqlite3")).unwrap();
        let mut statement = db.prepare("SELECT id FROM authored_media").unwrap();
        let ids: Vec<String> = statement
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        ids.iter()
            .filter(|id| {
                !self
                    .root
                    .join("authored")
                    .join(format!("{id}.png"))
                    .is_file()
            })
            .count()
    }
    fn sound(&self) -> String {
        Connection::open(self.root.join("profile.sqlite3"))
            .unwrap()
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap()
    }
    fn devices(&self, command: Value) -> Value {
        self.send(json!({"type": "devices", "command": command}))
    }
    fn restart(self) -> App {
        let App { _dir, root, app } = self;
        drop(app);
        let app = speaking(&root);
        App { _dir, root, app }
    }
}

#[test]
fn b01_a_restore_in_the_middle_of_an_import_loses_nothing_of_either_profile() {
    let app = with_language();
    let (file, deck) = (app.file("old.zip"), app.file("deck.zip"));
    app.save("one");
    assert_eq!(app.create(&file)["type"], "backup");
    archive(&deck, "deck", 400);
    let (started, wait) = std::sync::mpsc::channel();
    let restored = std::thread::scope(|scope| {
        let (app, deck) = (&app, &deck);
        // The sender goes with the import: one that ends before its first step fails here, and nobody waits.
        let importing = scope.spawn(move || {
            app.import(deck, |_| {
                started.send(()).ok();
            })
        });
        wait.recv().expect("the import ended before its first step");
        let before = app.items();
        let reply = app.restore(Some(&file));
        let at_once = app.items();
        importing.join().unwrap();
        println!(
            "items before {before}, right after the restore {at_once}, after the import ended {}",
            app.items()
        );
        reply
    });
    assert_eq!(restored["type"], "backup", "{restored}");
    assert_eq!((app.lost_media(), app.sound()), (0, "ok".into()));
    let now = app.items();
    assert_eq!(now, 1, "nothing of the import reaches the restored profile");
    assert_eq!(app.restore(None)["type"], "backup");
    println!("after undo {}", app.items());
    assert_eq!(app.lost_media(), 0);
    assert_eq!(app.restore(None)["type"], "backup");
    assert_eq!((app.items(), app.lost_media()), (now, 0));
}
#[test]
fn b02_a_backup_with_a_trigger_is_refused() {
    let app = App::new();
    let (file, bad) = (app.file("good.zip"), app.file("bad.zip"));
    app.save("one");
    app.create(&file);
    rewrite(
        &file,
        &bad,
        |db| {
            Connection::open(db)
                .unwrap()
                .execute_batch(
                    "CREATE TRIGGER t AFTER INSERT ON materials BEGIN DELETE FROM materials; END;",
                )
                .unwrap()
        },
        |_| {},
    );
    let answer = app.restore(Some(&bad));
    let saved = app.save("two");
    println!("restore {answer}\nnext save {saved}\nitems {}", app.items());
    let undo = app.restore(None);
    println!("undo {undo} items {}", app.items());
    assert_eq!(answer["type"], "error");
}
#[test]
fn b03_a_view_in_the_place_of_a_table_is_refused() {
    let app = App::new();
    let (file, bad) = (app.file("good.zip"), app.file("bad.zip"));
    app.save("one");
    app.create(&file);
    rewrite(
        &file,
        &bad,
        |db| {
            Connection::open(db).unwrap().execute_batch(
        "ALTER TABLE device_journal RENAME TO hidden; CREATE VIEW device_journal AS SELECT * FROM hidden;").unwrap()
        },
        |_| {},
    );
    let answer = app.restore(Some(&bad));
    assert_eq!(
        (answer["type"].as_str(), app.items()),
        (Some("error"), 1),
        "{answer}"
    );
}
/// Runs in a process of its own, which the parent kills.
#[test]
fn child() {
    let Ok(root) = std::env::var("R2_ROOT") else {
        return;
    };
    let (root, file) = (
        PathBuf::from(root),
        PathBuf::from(std::env::var("R2_FILE").unwrap()),
    );
    if std::env::var("R2_WORK").unwrap() == "replace" {
        println!("GO");
        Runtime::replace_unreadable(&root, &file).unwrap();
    } else {
        let app = open(&root).unwrap();
        println!("GO");
        let path = if std::env::var("R2_WORK").unwrap() == "undo" {
            Value::Null
        } else {
            json!(file)
        };
        app.execute(
            &json!({"type": "backup", "command": {"kind": "restore", "path": path}}).to_string(),
        );
    }
    println!("DONE");
}
/// Kills the child some time after it began; true when it had finished by then.
fn killed(root: &Path, file: &Path, work: &str, after: Duration) -> bool {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture"])
        .env("R2_ROOT", root)
        .env("R2_FILE", file)
        .env("R2_WORK", work)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    while !lines
        .next()
        .expect("the child ended early")
        .unwrap()
        .ends_with("GO")
    {}
    let until = Instant::now() + after;
    while Instant::now() < until {
        std::hint::spin_loop();
    }
    child.kill().unwrap();
    child.wait().unwrap();
    lines.any(|line| line.is_ok_and(|line| line.contains("DONE")))
}
#[test]
fn b05_a_kill_while_replacing_an_unreadable_profile_keeps_the_old_one() {
    let good = App::new();
    let file = good.file("good.zip");
    for i in 0..200 {
        good.save(&format!("item {i}"));
    }
    good.create(&file);
    let (mut unfinished, mut half) = (0, 0);
    for round in 0..80_u64 {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        fs::create_dir(&root).unwrap();
        let (old, wal) = (vec![7_u8; 3_000_000], vec![9_u8; 500_000]);
        fs::write(root.join("profile.sqlite3"), &old).unwrap();
        fs::write(root.join("profile.sqlite3-wal"), &wal).unwrap();
        if !killed(
            &root,
            &file,
            "replace",
            Duration::from_micros(200 + round * 900),
        ) {
            unfinished += 1;
        }
        let has = |name: &str, bytes: &[u8]| {
            let folders = fs::read_dir(&root)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("unreadable-")
                });
            folders
                .chain([root.clone()])
                .any(|p| fs::read(p.join(name)).is_ok_and(|b| b == bytes))
        };
        assert!(
            root.join("profile.sqlite3").is_file(),
            "round {round}: no profile file; the next start would make an empty one"
        );
        assert!(
            has("profile.sqlite3", &old) && has("profile.sqlite3-wal", &wal),
            "round {round}: the old profile is not whole"
        );
        if fs::read(root.join("profile.sqlite3")).unwrap() == old {
            if !root.join("profile.sqlite3-wal").exists() {
                half += 1;
            }
            Runtime::replace_unreadable(&root, &file).unwrap();
        }
        drop(open(&root).unwrap());
        let items: i64 = Connection::open(root.join("profile.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM materials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(items, 200, "round {round}");
        assert!(
            has("profile.sqlite3", &old) && has("profile.sqlite3-wal", &wal),
            "round {round}: lost by the second try"
        );
    }
    println!("killed before the end: {unfinished} of 80; between the two steps: {half}");
    assert!(unfinished > 5);
}
#[test]
fn b06_a_kill_during_restore_or_undo_leaves_one_whole_profile_and_the_way_back() {
    let app = App::new();
    let file = app.file("old.zip");
    for i in 0..100 {
        app.save(&format!("item {i}"));
    }
    app.create(&file);
    for i in 100..300 {
        app.save(&format!("item {i}"));
    }
    let App { _dir, root, app } = app;
    drop(app);
    let count = || -> i64 {
        Connection::open(root.join("profile.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM materials", [], |r| r.get(0))
            .unwrap()
    };
    let mut seen = [0; 4];
    for round in 0..80_u64 {
        let before = count();
        let work = if before == 300 { "restore" } else { "undo" };
        let done = killed(
            &root,
            &file,
            work,
            Duration::from_micros(500 + (round * 7919) % 90_000),
        );
        drop(open(&root).unwrap());
        let after = count();
        assert!(after == 300 || after == 100, "round {round}: {after} items");
        assert!(
            !done || after != before,
            "round {round}: finished but not there"
        );
        seen[usize::from(work == "undo") * 2 + usize::from(after != before)] += 1;
        if after == 100 {
            let app = open(&root).unwrap();
            let status: Value = serde_json::from_str(
                &app.execute(&json!({"type": "backup", "command": {"kind": "status"}}).to_string()),
            )
            .unwrap();
            assert!(
                !status["result"]["previousAtMs"].is_null(),
                "round {round} ({work}): 100 items and no way back: {status}"
            );
        }
    }
    println!("restore unchanged/changed, undo unchanged/changed: {seen:?}");
}
#[test]
fn b07_pictures_are_there_again_after_restore_restart_and_undo() {
    let app = with_language();
    let (file, deck) = (app.file("old.zip"), app.file("deck.zip"));
    app.save("one");
    app.create(&file);
    archive(&deck, "deck", 30);
    app.import(&deck, |_| {});
    assert_eq!((app.items(), app.lost_media()), (31, 0));
    app.restore(Some(&file));
    let app = app.restart().restart();
    assert_eq!(app.items(), 1);
    assert_eq!(app.restore(None)["type"], "backup");
    assert_eq!((app.items(), app.lost_media()), (31, 0));
}
#[test]
fn b08_a_backup_saved_over_the_profile_itself_is_refused() {
    let app = with_language();
    app.save("one");
    let app = app.restart(); // Everything saved is in the main file now, as in any profile in use.
    let answer = app.create(&app.root.join("profile.sqlite3"));
    println!("{answer}");
    let App { _dir, root, app } = app;
    drop(app);
    let opened = open(&root).err();
    assert!(
        opened.is_none(),
        "the profile cannot be opened any more: {opened:?}"
    );
}
#[test]
fn b09_a_restore_during_a_direct_sync_ends_with_both_devices_whole() {
    let (a, b) = (App::new(), App::new());
    let file = a.file("old.zip");
    a.save("first");
    a.create(&file);
    for i in 0..400 {
        a.save(&format!("a {i}"));
        b.save(&format!("b {i}"));
    }
    let connect = |during: &dyn Fn()| {
        let invite = a.devices(json!({"kind": "receive", "peer": null}))["status"].clone();
        let address = format!("127.0.0.1:{}", invite["port"]);
        let reply = std::thread::scope(|scope| {
            let guest = scope.spawn(|| b.devices(json!({"kind": "connect", "peer": null, "pin": invite["pin"], "address": address})));
            during();
            guest.join().unwrap()
        });
        let until = Instant::now() + Duration::from_secs(30);
        while !a.devices(json!({"kind": "status"}))["status"]["port"].is_null() {
            assert!(Instant::now() < until);
            std::thread::yield_now();
        }
        reply["type"].clone()
    };
    let first = connect(&|| {
        let until = Instant::now() + Duration::from_secs(20);
        while a.items() < 500 && Instant::now() < until {
            std::thread::yield_now();
        }
        println!(
            "restoring with {} items: {}",
            a.items(),
            a.restore(Some(&file))
        );
    });
    println!(
        "the interrupted sync: {first}; A {} B {}",
        a.items(),
        b.items()
    );
    assert_eq!(a.restore(None)["type"], "backup");
    assert_eq!(connect(&|| {}), "devices");
    assert_eq!(
        (a.items(), b.items(), a.sound(), b.sound()),
        (801, 801, "ok".into(), "ok".into())
    );
}
