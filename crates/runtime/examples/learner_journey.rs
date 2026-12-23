//! A made-up learner with 20,000 answers, media, imports and two devices goes through Review,
//! import, sync, backup and restore. Every row and file is counted and compared.
//! Usage: learner_journey [--sessions N]   (25 answers each; needs `npm run build:plugin`)
#[path = "../../storage/tests/support/review.rs"]
pub mod review;
use mlearn_core::*;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, RuntimeExecutor, catalog::Manifest};
use mlearn_storage::ProfileStore;
use review::{admission_for, mutation, practice, response};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const START: i64 = 1_735_689_600;
const ENGLISH: &str = "org.mlearn.english";
/// What a learner made, by content. Device pairings and installed languages belong to one device.
const LEARNER: [(&str, &str); 9] = [
    (
        "answers",
        "SELECT id,session_id,encounter_id,active,response,conditions,created_at FROM review_attempts",
    ),
    ("observations", "SELECT * FROM review_observations"),
    ("checked answers", "SELECT * FROM review_captures"),
    ("sessions", "SELECT id,projection FROM review_sessions"),
    (
        "schedules",
        "SELECT material_id,probe_id,document FROM review_schedules",
    ),
    ("items", "SELECT id,content,excluded FROM materials"),
    (
        "marked words",
        "SELECT package_id,target_id,capability,claim FROM claims",
    ),
    (
        "imported words",
        "SELECT origin,format,language,package_id,word,kind,status,at_ms,seen,capability,payload,imported_at FROM knowledge_imports",
    ),
    ("media", "SELECT id,document FROM authored_media"),
];

fn english() -> BundledPlugin {
    let cdn = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&fs::read(cdn.join("bundle.json")).unwrap()).unwrap();
    let manifest = manifests.into_iter().find(|m| m.id == ENGLISH).unwrap();
    BundledPlugin {
        code: fs::read(cdn.join(&manifest.code.path)).unwrap(),
        assets: manifest
            .assets
            .iter()
            .map(|(key, asset)| (key.clone(), fs::read(cdn.join(&asset.path)).unwrap().into()))
            .collect(),
        manifest,
    }
}

fn open(root: &Path) -> RuntimeExecutor {
    RuntimeExecutor::new(
        Runtime::open(root, CodePolicy::MobileBundled, None, vec![english()]).unwrap(),
    )
}

fn send(app: &RuntimeExecutor, request: Value) -> Value {
    let reply: Value = serde_json::from_str(&app.execute(&request.to_string())).unwrap();
    assert_ne!(reply["type"], "error", "{request} -> {reply}");
    reply
}

fn rows(db: &Connection, query: &str) -> Vec<String> {
    let mut statement = db.prepare(query).unwrap();
    let width = statement.column_count();
    let mut rows: Vec<String> = statement
        .query_map([], |r| {
            (0..width)
                .map(|i| Ok(format!("{:?}", r.get_ref(i)?)))
                .collect()
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    rows.sort();
    rows
}

fn summary(rows: &[String]) -> (usize, String) {
    (rows.len(), format!("{:x}", Sha256::digest(rows.join("\n"))))
}

fn learner(root: &Path) -> BTreeMap<String, (usize, String)> {
    let db = Connection::open(root.join("profile.sqlite3")).unwrap();
    let mut all: BTreeMap<_, _> = LEARNER
        .iter()
        .map(|(name, query)| ((*name).to_owned(), summary(&rows(&db, query))))
        .collect();
    let files: Vec<String> = fs::read_dir(root.join("authored"))
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            format!(
                "{:?} {:x}",
                path.file_name().unwrap(),
                Sha256::digest(fs::read(&path).unwrap())
            )
        })
        .collect();
    all.insert("media files".into(), summary(&files));
    all
}

fn everything(root: &Path) -> BTreeMap<String, (usize, String)> {
    let db = Connection::open(root.join("profile.sqlite3")).unwrap();
    let tables: Vec<String> = db
        .prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT IN ('device_peers','device_current','device_withheld','device_pieces','device_imports','profile_restores','plugins')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut all: BTreeMap<_, _> = tables
        .into_iter()
        .map(|table| {
            (
                table.clone(),
                summary(&rows(&db, &format!("SELECT * FROM \"{table}\""))),
            )
        })
        .collect();
    all.extend(learner(root));
    all
}

/// Due cards, scheduled by their answers.
fn study(store: &mut ProfileStore, device: &str, items: &[ReviewAdmission], at: i64) {
    let limit = items.len() as u32;
    answer(store, device, items, ReviewMode::Finite { limit }, at);
}

fn answer(
    store: &mut ProfileStore,
    device: &str,
    items: &[ReviewAdmission],
    mode: ReviewMode,
    at: i64,
) {
    let start = ReviewStart {
        command_id: format!("{device}-start-{at}"),
        session_id: ReviewSessionId(format!("{device}-session-{at}")),
        mode,
    };
    let mut current = store.review_start(&start, items, at).unwrap().session;
    for index in 0..items.len() as i64 {
        let t = at + index * 30;
        if index > 0 {
            current = store
                .review_next(&mutation(&current, &format!("{device}-next-{t}")), None, t)
                .unwrap()
                .session;
        }
        let reveal = ReviewCommand::Reveal {
            mutation: mutation(&current, &format!("{device}-show-{t}")),
            encounter_id: current.encounter.as_ref().unwrap().id.clone(),
        };
        current = store.review_apply(&reveal, t + 10).unwrap().session;
        // Struggling with each card now and then keeps it due every ten days.
        let quality = if ((at - START) / 864_000 + index) % 4 == 0 {
            AttemptQuality::Struggled
        } else {
            AttemptQuality::Fluent
        };
        let submit = ReviewCommand::Submit {
            mutation: mutation(&current, &format!("{device}-rate-{t}")),
            response: response(&current, Some(quality)),
        };
        current = store.review_apply(&submit, t + 20).unwrap().session;
    }
    assert_eq!(current.state, ReviewSessionState::Complete);
}

/// 128 words in one press: an entry above the size of one message.
fn large_practice(store: &mut ProfileStore, device: &str, deck: &[ReviewAdmission], at: i64) {
    let items: Vec<_> = deck[..128]
        .iter()
        .cloned()
        .map(|mut item| {
            item.source.as_mut().unwrap().text = "A long passage. ".repeat(150);
            item
        })
        .collect();
    answer(store, device, &items, practice(&items), at);
}

/// A typed answer that the language package checked.
fn checked(store: &mut ProfileStore, device: &str, card: &ReviewAdmission, at: i64) {
    let mut item = card.clone();
    item.task = Some(TaskContract {
        revision: 1,
        response_spec: ResponseSpec::TypedText { max_bytes: 2048 },
        validator_id: Some("package:finite".into()),
        answer_supplied: vec![],
        attribution: "Invented".into(),
        limitations: "Invented".into(),
    });
    let one = std::slice::from_ref(&item);
    let start = ReviewStart {
        command_id: format!("{device}-checked-{at}"),
        session_id: ReviewSessionId(format!("{device}-checked-{at}")),
        mode: practice(one),
    };
    let session = store.review_start(&start, one, at).unwrap().session;
    let output = ValidationOutput {
        contract_version: 1,
        task_id: item.probe.id.clone(),
        task_revision: 1,
        validator_id: "package:finite".into(),
        outcomes: item
            .probe
            .targets
            .iter()
            .map(|target| ValidationOutcome {
                target_id: target.id.clone(),
                result: ValidationResult::Accepted,
                reason: "finite_match".into(),
            })
            .collect(),
    };
    let capture = ReviewCommand::CaptureResponse {
        mutation: mutation(&session, &format!("{device}-capture-{at}")),
        encounter_id: session.encounter.as_ref().unwrap().id.clone(),
        response: TaskResponse::TypedText {
            text: format!("typed on {device}"),
        },
    };
    let session = store.review_capture(&capture, &output).unwrap().session;
    let reveal = ReviewCommand::Reveal {
        mutation: mutation(&session, &format!("{device}-reveal-{at}")),
        encounter_id: session.encounter.as_ref().unwrap().id.clone(),
    };
    let session = store.review_apply(&reveal, at + 10).unwrap().session;
    let mut graded = response(&session, Some(AttemptQuality::Fluent));
    let capture = session.encounter.as_ref().unwrap().capture.as_ref();
    graded.capture_id = capture.map(|capture| capture.id.clone());
    let submit = ReviewCommand::Submit {
        mutation: mutation(&session, &format!("{device}-submit-{at}")),
        response: graded,
    };
    store.review_apply(&submit, at + 20).unwrap();
}

/// Items with a picture and notes, and twice as many known words, imported from a file.
fn import(app: &RuntimeExecutor, directory: &Path, name: &str, count: usize) {
    let file = directory.join(format!("{name}.zip"));
    let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let mut items = Vec::new();
    for index in 0..count {
        let picture = png(index as u32, name);
        zip.start_file(format!("media/{name}-{index}.png"), options)
            .unwrap();
        std::io::Write::write_all(&mut zip, &picture).unwrap();
        items.push(json!({
            "id": format!("{name}-{index}"),
            "content": {"packageId": ENGLISH, "targetId": null, "packageRevision": null, "sense": null,
                "phrase": format!("{name} phrase {index}"), "reading": "", "meaning": format!("meaning {index}"),
                "context": "A sentence around it.", "notes": "My note", "examples": ["One example"],
                "source": null, "attachments": []},
            "media": [{"file": format!("{name}-{index}.png"), "kind": "image", "name": format!("{name}-{index}.png")}],
            "origins": [], "reviews": [],
        }));
    }
    let words: Vec<Value> = (0..count * 2)
        .map(|index| {
            json!({"origin": format!("mlearn-v2:word:en:{name}-{index}"), "format": "mlearn_v2", "language": "en",
                "packageId": ENGLISH, "word": format!("{name}{index}"), "kind": "assertion",
                "status": if index % 3 == 0 { "unknown" } else { "known" }, "atMs": 1000 + index, "seen": 4,
                "capability": "meaning", "targets": [format!("{name}-target-{index}")], "payload": {"index": index}})
        })
        .collect();
    zip.start_file("mlearn-exchange.json", options).unwrap();
    serde_json::to_writer(
        &mut zip,
        &json!({"format": "mlearn-exchange", "version": 1, "items": items, "knowledge": words}),
    )
    .unwrap();
    zip.finish().unwrap();
    let exchange = |command: Value| {
        send(app, json!({"type": "exchange", "command": command}))["result"].clone()
    };
    let source = exchange(json!({"action": "inspect", "path": file}))["preview"]["source"].clone();
    let mut offset = json!(0);
    while !offset.is_null() {
        let progress = exchange(
            json!({"action": "import", "source": source, "language": null,
            "packageId": ENGLISH, "offset": offset}),
        )["progress"]
            .clone();
        assert_eq!(progress["tally"]["issues"], json!([]), "{progress}");
        offset = progress["next"].clone();
    }
    exchange(json!({"action": "release", "source": source}));
}

/// The smallest valid PNG, with a text chunk that makes each picture different.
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

/// Marks real English words Known or Unknown through the package that knows them.
fn mark(app: &RuntimeExecutor, directory: &Path, device: &str, claim: bool, text: &str) {
    let book = directory.join(format!("{device}.txt"));
    fs::write(&book, text).unwrap();
    let source = send(
        app,
        json!({"type": "open_document", "path": book, "packageId": ENGLISH}),
    );
    let id = &source["window"]["source"]["id"];
    let analysis = send(
        app,
        json!({"type": "analyze_document", "sourceId": id, "position": null}),
    );
    let mut count = 0;
    for known in analysis["batch"]["knowledge"].as_array().unwrap() {
        let change = json!({"key": known["key"], "claim": claim, "commandId": format!("{device}-mark-{count}")});
        send(app, json!({"type": "change_claim", "change": change}));
        count += 1;
    }
    assert!(count > 0);
}

fn devices(app: &RuntimeExecutor, command: Value) -> Value {
    send(app, json!({"type": "devices", "command": command}))["status"].clone()
}

fn sync(host: &RuntimeExecutor, guest: &RuntimeExecutor, peer: &Value) -> Value {
    let invite = devices(host, json!({"kind": "receive", "peer": peer}));
    let status = devices(
        guest,
        json!({"kind": "connect", "peer": peer, "pin": invite["pin"],
        "address": format!("127.0.0.1:{}", invite["port"])}),
    );
    while !devices(host, json!({"kind": "status"}))["port"].is_null() {
        std::thread::yield_now();
    }
    status["peers"][0]["id"].clone()
}

fn report(step: &str, since: Instant, state: &BTreeMap<String, (usize, String)>) {
    let counts: Vec<_> = state
        .iter()
        .map(|(name, (count, _))| format!("{name} {count}"))
        .collect();
    println!(
        "{step} ({:.1}s): {}",
        since.elapsed().as_secs_f32(),
        counts.join(", ")
    );
}

fn main() {
    let sessions: i64 = std::env::args()
        .skip_while(|a| a != "--sessions")
        .nth(1)
        .map_or(800, |n| n.parse().unwrap());
    let directory = tempfile::tempdir().unwrap();
    let (first, second) = (directory.path().join("a"), directory.path().join("b"));
    drop(open(&first));
    drop(open(&second));

    let since = Instant::now();
    let deck: Vec<ReviewAdmission> = {
        let mut store = ProfileStore::open(&first.join("profile.sqlite3")).unwrap();
        let deck: Vec<_> = (0..500)
            .map(|i| admission_for(&mut store, &format!("word {i}"), &format!("word-{i}")))
            .collect();
        for n in 0..sessions {
            let from = (n as usize * 25) % 500;
            // Twice a day, so each card comes back after ten days.
            study(&mut store, "a", &deck[from..from + 25], START + n * 43_200);
        }
        for n in 0..20 {
            checked(
                &mut store,
                "a",
                &deck[n],
                START + 39_000_000 + n as i64 * 60,
            );
        }
        deck
    };
    let (a, b) = (open(&first), open(&second));
    import(&a, directory.path(), "holiday", 130);
    mark(&a, directory.path(), "a", true, "The children walked home.");
    report(
        "first device after Review and import",
        since,
        &learner(&first),
    );

    let since = Instant::now();
    let peer = sync(&a, &b, &Value::Null);
    report(
        "second device after the first sync",
        since,
        &learner(&second),
    );

    // Apart: both devices review the same cards, import and mark words.
    for (app, root, device) in [(&a, &first, "a"), (&b, &second, "b")] {
        import(app, directory.path(), &format!("later-{device}"), 5);
        let mut store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
        for n in 0..4 {
            study(
                &mut store,
                device,
                &deck[n * 25..(n + 1) * 25],
                START + 40_000_000 + n as i64 * 3600,
            );
        }
        large_practice(&mut store, device, &deck, START + 41_000_000);
        checked(&mut store, device, &deck[30], START + 42_000_000);
    }
    mark(&b, directory.path(), "b", false, "A river runs quietly.");
    let since = Instant::now();
    sync(&a, &b, &peer);
    sync(&b, &a, &peer);
    let (on_a, on_b) = (learner(&first), learner(&second));
    report("first device after both were used apart", since, &on_a);
    report("second device after both were used apart", since, &on_b);
    for (name, state) in &on_a {
        if ["schedules", "media", "media files", "items"].contains(&name.as_str()) {
            println!(
                "compare {name}: first {} second {} same {}",
                state.0,
                on_b[name].0,
                *state == on_b[name]
            );
        } else {
            assert_eq!(state, &on_b[name], "{name} differ between the devices");
        }
    }
    println!(
        "waiting on the first: {}",
        devices(&a, json!({"kind": "status"}))["conflicts"]
    );
    println!(
        "waiting on the second: {}",
        devices(&b, json!({"kind": "status"}))["conflicts"]
    );

    let since = Instant::now();
    let before = everything(&first);
    let file = directory.path().join("backup.zip");
    let created = send(
        &a,
        json!({"type": "backup", "command": {"kind": "create", "path": file}}),
    );
    assert_eq!(everything(&first), before, "a backup only reads");
    let third = directory.path().join("c");
    let c = open(&third);
    send(
        &c,
        json!({"type": "backup", "command": {"kind": "restore", "path": file}}),
    );
    drop(c);
    drop(open(&third));
    let differing: Vec<_> = everything(&third)
        .into_iter()
        .filter(|(name, state)| before.get(name) != Some(state))
        .map(|(name, (count, _))| (count, before.get(&name).map(|state| state.0), name))
        .collect();
    assert!(
        differing.is_empty(),
        "restored, before, table: {differing:?}"
    );
    assert_eq!(everything(&third).len(), before.len());
    report("restored on a new device", since, &learner(&third));
    println!(
        "backup {} bytes: {}",
        fs::metadata(&file).unwrap().len(),
        created["result"]
    );
    planted_losses(&third, &before);

    // Life after the restore: a card answered and taken back, the same import, a new pairing.
    let since = Instant::now();
    let restored = learner(&third);
    let known = |root: &Path| {
        let store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
        let key = deck[0].probe.targets[0].key.clone().unwrap();
        let state = store.knowledge(&[key]).unwrap().remove(0);
        (state.claim, state.assessed, state.status)
    };
    let state = known(&third);
    {
        let mut store = ProfileStore::open(&third.join("profile.sqlite3")).unwrap();
        study(&mut store, "c", &deck[..1], START + 50_000_000);
        let id = ReviewSessionId(format!("c-session-{}", START + 50_000_000));
        let session = store.review_session(&id).unwrap();
        let undo = ReviewCommand::Undo {
            mutation: mutation(&session, "c-undo"),
        };
        store.review_apply(&undo, START + 50_000_100).unwrap();
    }
    assert_eq!(
        known(&third),
        state,
        "Undo gives back the state from before"
    );
    let c = open(&third);
    import(&c, directory.path(), "holiday", 130);
    let again = learner(&third);
    for name in [
        "items",
        "media",
        "media files",
        "marked words",
        "imported words",
    ] {
        assert_eq!(again[name], restored[name], "{name} after importing again");
    }
    sync(&c, &b, &Value::Null);
    let (on_c, on_b) = (learner(&third), learner(&second));
    for name in [
        "answers",
        "observations",
        "checked answers",
        "sessions",
        "marked words",
        "imported words",
    ] {
        assert_eq!(on_c[name], on_b[name], "{name} after pairing again");
    }
    assert_eq!(on_c["answers"].0, restored["answers"].0 + 1);
    report("restored device after pairing again", since, &on_c);

    // The pictures reach each device in the file the learner imports there too.
    for (name, count) in [("holiday", 130), ("later-a", 5)] {
        import(&b, directory.path(), name, count);
    }
    import(&c, directory.path(), "later-b", 5);
    let peer = devices(&c, json!({"kind": "status"}))["peers"][0]["id"].clone();
    sync(&c, &b, &peer);
    sync(&b, &c, &peer);
    let (on_c, on_b) = (learner(&third), learner(&second));
    for (name, state) in on_c.iter().filter(|(name, _)| *name != "schedules") {
        assert_eq!(
            state, &on_b[name],
            "{name} once both devices have every file"
        );
    }
    for app in [&b, &c] {
        let waiting = &devices(app, json!({"kind": "status"}))["conflicts"];
        assert_eq!(waiting, &json!([]), "nothing waits any more");
    }
    report("both devices at the end", since, &on_c);
    println!("PASS");
}

/// The comparison is only worth something if it notices every kind of loss.
fn planted_losses(root: &Path, before: &BTreeMap<String, (usize, String)>) {
    let database = root.join("profile.sqlite3");
    let whole = fs::read(&database).unwrap();
    let first = "(SELECT package_id,target_id,capability FROM claims LIMIT 1)";
    for (loss, change) in [
        (
            "one answer",
            "DELETE FROM review_attempts WHERE sequence=1".to_owned(),
        ),
        (
            "one marked word",
            format!("DELETE FROM claims WHERE (package_id,target_id,capability)={first}"),
        ),
        (
            "one item",
            "DELETE FROM materials WHERE id=(SELECT min(id) FROM materials)".to_owned(),
        ),
    ] {
        let db = Connection::open(&database).unwrap();
        db.pragma_update(None, "foreign_keys", false).unwrap();
        assert_eq!(db.execute(&change, []).unwrap(), 1);
        drop(db);
        assert_ne!(&everything(root), before, "{loss} was not noticed");
        for side in ["-wal", "-shm"] {
            let _ = fs::remove_file(root.join(format!("profile.sqlite3{side}")));
        }
        fs::write(&database, &whole).unwrap();
    }
    let picture = fs::read_dir(root.join("authored"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = fs::read(&picture).unwrap();
    let mut changed = bytes.clone();
    *changed.last_mut().unwrap() ^= 1;
    fs::write(&picture, changed).unwrap();
    assert_ne!(&everything(root), before, "one media byte was not noticed");
    fs::write(&picture, bytes).unwrap();
    assert_eq!(&everything(root), before);
    println!(
        "planted losses: one answer, one marked word, one item and one media byte were all noticed"
    );
}
