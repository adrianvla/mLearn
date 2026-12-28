//! How long 20,000 invented notes with 140,000 reviews take, or as many as are named, and how long
//! Review, Home and the Inspector wait meanwhile.
//! Peak memory: run it under `/usr/bin/time -l`.
#[path = "../tests/support/anki_collections.rs"]
#[allow(dead_code)]
mod anki_collections;

use mlearn_language_host::CodePolicy;
use mlearn_runtime::{catalog::Manifest, BundledPlugin, Runtime, RuntimeExecutor};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(1_200);

fn ask(runtime: &RuntimeExecutor, request: &Value) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
    assert_ne!(reply["type"], "error", "{reply}");
    reply
}

fn exchange(runtime: &RuntimeExecutor, command: Value) -> Value {
    ask(runtime, &json!({"type": "exchange", "command": command}))["result"].clone()
}

/// Waits in milliseconds, each with how many notes had been taken in by then.
type Waits = Vec<(usize, f64)>;

fn report(what: &str, waits: &Waits, notes: usize) {
    let part = |from: usize, to: usize, name: &str| {
        let all = waits.iter().filter(|(at, _)| (from..to).contains(at));
        let mut all: Vec<_> = all.map(|(_, wait)| *wait).collect();
        all.sort_by(f64::total_cmp);
        let Some(longest) = all.last() else { return };
        println!(
            "{what}, {name} ({}): median {:.0} ms, 95 in 100 under {:.0}, longest {longest:.0}, over 100 ms {}",
            all.len(),
            all[all.len() / 2],
            all[all.len() * 95 / 100],
            all.iter().filter(|wait| **wait > 100.0).count(),
        );
    };
    for quarter in 0..4 {
        let (from, to) = (notes * quarter / 4, notes * (quarter + 1) / 4);
        part(from, to, &format!("notes {from} to {to}"));
    }
    part(notes, usize::MAX, "background after it");
    part(0, usize::MAX, "all");
}

/// Answers one question after the other, as a learner does, and says how long each next one took.
fn review(runtime: &RuntimeExecutor, taken: &AtomicUsize, is_done: &AtomicBool) -> Waits {
    let start = json!({"commandId": "all", "sessionId": "all", "mode": {"kind": "continuous"}});
    let start = json!({"type": "review", "command": {"kind": "start", "start": start}});
    let mut session = ask(runtime, &start)["commit"]["session"].clone();
    let mut waits = Vec::new();
    while !is_done.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(400));
        let shown = session["encounter"].clone();
        assert!(shown.is_object(), "Review ended early: {session}");
        let mut send = |kind: &str, more: Value| {
            let revision = &session["revision"];
            let mut command = json!({"kind": kind, "mutation": {"expectedRevision": revision,
                "commandId": format!("{kind}-{revision}"), "sessionId": "all"}});
            command
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let reply = ask(runtime, &json!({"type": "review", "command": command}));
            session = reply["commit"]["session"].clone();
        };
        send("reveal", json!({"encounterId": shown["id"]}));
        let quality = if waits.len() % 6 == 0 {
            "missed"
        } else {
            "fluent"
        };
        let grades = shown["targets"].as_array().unwrap().iter().map(|target| {
            json!({"targetId": target["id"], "quality": quality, "method": "remembered", "easy": false})
        });
        let response = json!({"encounterId": shown["id"], "grades": grades.collect::<Vec<_>>(),
            "ms": {"answered": 2_000, "submitted": 2_500}});
        let (at, began) = (taken.load(Ordering::Relaxed), Instant::now());
        send("submit", json!({"response": response}));
        send("next", json!({}));
        waits.push((at, began.elapsed().as_secs_f64() * 1e3));
    }
    waits
}

/// Asks one thing after the other, with a pause as somebody who looks around makes. The runtime admits
/// three calls at once: the import, Review and this.
fn look(
    runtime: &RuntimeExecutor,
    requests: &[(&'static str, Value)],
    taken: &AtomicUsize,
    is_done: &AtomicBool,
) -> Vec<(&'static str, Waits)> {
    let mut all: Vec<_> = requests
        .iter()
        .map(|(name, _)| (*name, Vec::new()))
        .collect();
    while !is_done.load(Ordering::Relaxed) {
        for ((_, request), (_, waits)) in requests.iter().zip(&mut all) {
            std::thread::sleep(Duration::from_millis(100));
            let (at, began) = (taken.load(Ordering::Relaxed), Instant::now());
            ask(runtime, request);
            waits.push((at, began.elapsed().as_secs_f64() * 1e3));
        }
    }
    all
}

/// Until the notes are worked out and the brain knows them.
fn settle(runtime: &RuntimeExecutor, began: Instant) {
    let left = json!({"action": "anki_layouts", "source": null});
    while exchange(runtime, left.clone())["layouts"]["left"] != 0 {
        assert!(began.elapsed() < LIMIT, "the background did not finish");
        std::thread::sleep(Duration::from_millis(200));
    }
    println!(
        "background done after {:.1} s",
        began.elapsed().as_secs_f64()
    );
    while ask(runtime, &json!({"type": "learner_ready"}))["ready"] != true {
        assert!(began.elapsed() < LIMIT, "the brain did not get ready");
    }
    println!("brain ready after {:.1} s", began.elapsed().as_secs_f64());
}

/// A deck that is surely read, so that there is something to review before the large one comes.
fn first_deck(runtime: &RuntimeExecutor, path: &Path) {
    anki_collections::one("numbered").write_newer(path);
    let preview = exchange(runtime, json!({"action": "inspect", "path": path}));
    let source = &preview["preview"]["source"];
    exchange(runtime, json!({"action": "anki_layouts", "source": source}));
    let mut offset = json!(0);
    while !offset.is_null() {
        let command = json!({"action": "import_anki", "source": source, "offset": offset});
        offset = exchange(runtime, command)["progress"]["next"].clone();
    }
    settle(runtime, Instant::now());
}

/// What the Inspector asks about a word: how well its links are known.
fn inspector(profile: &Path) -> Value {
    let db = rusqlite::Connection::open(profile.join("profile.sqlite3")).unwrap();
    let sql = "SELECT body FROM event WHERE body->>'$.k'='def/1' LIMIT 1";
    let def: String = db.query_row(sql, [], |row| row.get(0)).unwrap();
    let def: Value = serde_json::from_str(&def).unwrap();
    let ends = def["ends"].as_object().unwrap().keys();
    let link = def["link"].as_str().unwrap();
    let links = ends.map(|end| json!({"link": format!("{link}>{end}"), "kind": def["type"]}));
    json!({"type": "link_chances", "query": {"packageId": def["pkg"], "links": links.collect::<Vec<_>>()}})
}

fn main() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let wanted = manifests
        .into_iter()
        .filter(|one| ["org.mlearn.japanese", "org.mlearn.english"].contains(&one.id.as_str()));
    let bundled = wanted.map(|manifest| {
        let read = |path: &str| fs::read(artifacts.join(path)).unwrap();
        BundledPlugin {
            code: read(&manifest.code.path),
            assets: manifest
                .assets
                .iter()
                .map(|(key, artifact)| (key.clone(), read(&artifact.path).into()))
                .collect(),
            manifest,
        }
    });
    let profile = tempfile::tempdir().unwrap();
    let runtime = Runtime::open(
        profile.path(),
        CodePolicy::MobileBundled,
        None,
        bundled.collect(),
    );
    let runtime = Arc::new(RuntimeExecutor::new(runtime.unwrap()));
    let package = profile.path().join("large.apkg");
    let named = |at: usize| std::env::args().nth(at).map(|count| count.parse().unwrap());
    let notes = named(1).unwrap_or(20_000);
    anki_collections::large(notes, named(2).unwrap_or(notes * 7)).write_newer(&package);

    first_deck(&runtime, &profile.path().join("first.apkg"));
    let (is_done, taken) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    let looks = [
        (
            "Home",
            json!({"type": "learning_decision", "packageId": "org.mlearn.japanese", "outcomeId": null}),
        ),
        ("Inspector", inspector(profile.path())),
        ("snapshot", json!({"type": "snapshot"})),
    ];
    let reviewer = {
        let (runtime, is_done, taken) = (runtime.clone(), is_done.clone(), taken.clone());
        std::thread::spawn(move || review(&runtime, &taken, &is_done))
    };
    let looker = {
        let (runtime, is_done, taken) = (runtime.clone(), is_done.clone(), taken.clone());
        std::thread::spawn(move || look(&runtime, &looks, &taken, &is_done))
    };
    let began = Instant::now();
    let preview = exchange(&runtime, json!({"action": "inspect", "path": package}));
    println!("file read after {:.1} s", began.elapsed().as_secs_f64());
    let source = &preview["preview"]["source"];
    let found = exchange(
        &runtime,
        json!({"action": "anki_layouts", "source": source}),
    );
    println!(
        "setup shown after {:.1} s: {}",
        began.elapsed().as_secs_f64(),
        found["layouts"]["layouts"][0]["state"]
    );
    // Most of these notes are no words, so mLearn asks. The learner says what the fields are.
    let layout = &found["layouts"]["layouts"][0];
    let mut setup = json!({"leftOut": false,
        "language": {"packageId": "org.mlearn.japanese", "name": "Japanese"},
        "fields": {"word": "Expression", "reading": "Reading", "meaning": "Meaning", "sound": null, "sentence": null}});
    for _ in 0..2 {
        let command = json!({"action": "set_up_anki", "source": source, "noteType": layout["noteType"],
            "decks": [layout["decks"][0]["id"]], "setup": setup});
        let said = exchange(&runtime, command);
        setup = said["layouts"]["layouts"][0]["setup"].clone();
        if said["layouts"]["layouts"][0]["importable"] == true {
            break;
        }
    }
    let (mut offset, mut steps) = (json!(0), Vec::new());
    while !offset.is_null() {
        let step = Instant::now();
        let command = json!({"action": "import_anki", "source": source, "offset": offset});
        offset = exchange(&runtime, command)["progress"]["next"].clone();
        let end = offset.as_u64().map_or(notes, |next| next as usize);
        taken.store(end, Ordering::Relaxed);
        steps.push(step.elapsed());
    }
    steps.sort();
    println!(
        "imported after {:.1} s, {} steps, longest {:?}",
        began.elapsed().as_secs_f64(),
        steps.len(),
        steps.last()
    );
    settle(&runtime, began);
    is_done.store(true, Ordering::Relaxed);
    report("answer to next question", &reviewer.join().unwrap(), notes);
    for (what, waits) in looker.join().unwrap() {
        report(what, &waits, notes);
    }
}
