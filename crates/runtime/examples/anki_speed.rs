//! How long 20,000 invented notes with 140,000 reviews take, or as many as are named, and how long
//! the app waits meanwhile.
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
        atomic::{AtomicBool, Ordering},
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

    let is_done = Arc::new(AtomicBool::new(false));
    let other = {
        let (runtime, is_done) = (Arc::clone(&runtime), Arc::clone(&is_done));
        std::thread::spawn(move || {
            let mut waits = Vec::new();
            while !is_done.load(Ordering::Relaxed) {
                let began = Instant::now();
                ask(&runtime, &json!({"type": "snapshot"}));
                waits.push(began.elapsed());
                // A learner does not ask without a pause.
                std::thread::sleep(Duration::from_millis(100));
            }
            waits.sort();
            waits
        })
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
            "deck": layout["deck"], "setup": setup});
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
        steps.push(step.elapsed());
    }
    steps.sort();
    println!(
        "imported after {:.1} s, {} steps, longest {:?}",
        began.elapsed().as_secs_f64(),
        steps.len(),
        steps.last()
    );
    loop {
        let found = exchange(&runtime, json!({"action": "anki_layouts", "source": null}));
        if found["layouts"]["left"] == 0 {
            break;
        }
        assert!(began.elapsed() < LIMIT, "the background did not finish");
        std::thread::sleep(Duration::from_millis(200));
    }
    println!(
        "background done after {:.1} s",
        began.elapsed().as_secs_f64()
    );
    while ask(&runtime, &json!({"type": "learner_ready"}))["ready"] != true {
        assert!(began.elapsed() < LIMIT, "the brain did not get ready");
    }
    println!("brain ready after {:.1} s", began.elapsed().as_secs_f64());
    is_done.store(true, Ordering::Relaxed);
    let waits = other.join().unwrap();
    println!(
        "another request meanwhile ({}): median {:?}, 95 in 100 under {:?}, longest {:?}",
        waits.len(),
        waits[waits.len() / 2],
        waits[waits.len() * 95 / 100],
        waits.last(),
    );
}
