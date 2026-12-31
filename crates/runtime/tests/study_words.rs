//! What a package calls no word to study is in no list and no count, and is still there in a text,
//! in the Inspector and in the history. With the real packages, compiled.
use mlearn_core::history::Dot;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, RuntimeExecutor, catalog::Manifest};
use mlearn_storage::ProfileStore;
use serde_json::{Value, json};
use sha2::Digest;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[path = "support/words.rs"]
mod words;

const JAPANESE: &str = "org.mlearn.japanese";
const TIDE: &str = "example.tide";

fn target() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")
}

fn japanese() -> BundledPlugin {
    let artifacts = target().join("plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|item| item.id == JAPANESE).unwrap();
    let assets = manifest.assets.iter().map(|(key, artifact)| {
        let bytes = std::fs::read(artifacts.join(&artifact.path)).unwrap();
        (key.clone(), bytes.into())
    });
    BundledPlugin {
        code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
        assets: assets.collect(),
        manifest,
    }
}

fn tide() -> BundledPlugin {
    let path = target().join("wasm32-unknown-unknown/release/mlearn_example_tide.wasm");
    let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
    let manifest = json!({
        "id": TIDE, "version": "1", "abiVersion": 2, "assets": {},
        "capabilities": ["describe", "links", "read", "ask", "check"],
        "code": {"path": "tide.wasm", "byteLength": code.len(),
            "sha256": format!("{:x}", sha2::Sha256::digest(&code))},
    });
    BundledPlugin {
        manifest: serde_json::from_value(manifest).unwrap(),
        code,
        assets: BTreeMap::new(),
    }
}

struct App {
    package: &'static str,
    runtime: RuntimeExecutor,
    folder: tempfile::TempDir,
}

impl App {
    fn new(package: &'static str, plugin: BundledPlugin) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let profile = folder.path().join("profile");
        let runtime = Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![plugin]);
        Self {
            package,
            runtime: RuntimeExecutor::new(runtime.unwrap()),
            folder,
        }
    }

    fn ask(&self, request: &Value) -> Value {
        serde_json::from_str(&self.runtime.execute(&request.to_string())).unwrap()
    }

    fn call(&self, request: &Value) -> Value {
        let reply = self.ask(request);
        assert_ne!(reply["type"], "error", "{request}: {reply}");
        reply
    }

    fn item(&self, word: &Value) -> Value {
        self.call(&words::look_up(self.package, word))["item"]["item"].clone()
    }

    fn everything(&self) -> Value {
        json!({"packageId": self.package, "surface": "knowledge",
            "filter": {"kind": "all", "filters": []}, "sort": "default", "after": null})
    }

    fn select(&self, command: &str, source: &Value) -> Value {
        self.ask(&json!({"type": "create_collection_selection",
            "command": {"commandId": command, "source": source}}))
    }

    /// How often it was met and opened, from the closed profile.
    fn meetings(self, item: &str) -> (usize, usize) {
        drop(self.runtime);
        let profile = self.folder.path().join("profile/profile.sqlite3");
        let store = ProfileStore::open(&profile).unwrap();
        let met = store.dot_meetings(&Dot::parse(item).unwrap()).unwrap();
        (met.met, met.opened)
    }
}

fn meeting(package: &str, place: &Value, found: &Value) -> Value {
    json!({"type": "meet", "meeting": {"commandId": "met", "packageId": package, "environment": "watch",
        "source": {"id": "film", "revision": "1"}, "began": 1_700_000_000_000_i64,
        "minutesEast": 60, "shownMs": 4_000, "played": [61_000, 64_000],
        "things": [{"place": place, "candidates": [found], "soundShown": false, "meaningShown": false}],
        "acts": [{"open": {"ms": 900, "entry": 0}}]}})
}

#[test]
fn a_sign_that_is_no_word_to_study_is_in_no_list_and_no_count() {
    let app = App::new(TIDE, tide());
    let prepare = json!({"type": "prepare_collection",
        "command": {"commandId": "list", "packageId": TIDE}});
    let status = app.call(&prepare)["status"].clone();
    assert_eq!(
        (&status["phase"], &status["processed"]),
        (&json!("succeeded"), &json!(3))
    );

    let page = app.call(&json!({"type": "collection", "query": app.everything()}));
    let page = &page["result"]["page"];
    let listed: Vec<_> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["target"]["summary"]["targetId"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["tide:sign/boat", "tide:sign/wave"]);
    assert_eq!(page["count"], 2);

    let all = app.select(
        "all",
        &json!({"kind": "matching", "query": app.everything()}),
    );
    assert_eq!(all["selection"]["targetCount"], 2, "{all}");
    let one = json!({"kind": "items", "query": app.everything(),
        "items": [{"kind": "target", "targetId": "tide:sign/still"}]});
    assert_eq!(app.select("one", &one)["type"], "error");
    let sync = json!({"type": "prepare_calibration", "query": {"packageId": TIDE,
        "capability": "example.tide:understand", "limit": 8,
        "filter": {"kind": "all", "filters": []}}});
    let drawn = app.call(&sync)["items"].as_array().unwrap().len();
    assert_eq!(drawn, 2);

    let sign = |name: &str| json!({"item": format!("tide:sign/{name}"), "seen": [], "link": null});
    let still = app.item(&sign("still"));
    assert_eq!(
        (&still["notStudied"], &still["perMillion"]),
        (&json!(true), &Value::Null)
    );
    let boat = app.item(&sign("boat"));
    assert_eq!(
        (&boat["notStudied"], &boat["perMillion"]),
        (&Value::Null, &json!(120.0))
    );
    app.call(&meeting(TIDE, &json!([0, 1]), &sign("still")));
    assert_eq!(app.meetings("tide:sign/still"), (1, 1));
}

#[test]
fn particles_and_endings_stay_in_the_text_and_are_no_words_to_study() {
    let app = App::new(JAPANESE, japanese());
    let film = app.folder.path().join("film.mp4");
    let subtitle = app.folder.path().join("film.srt");
    let text = "友達は駅で本を読んで、パンを食べて寝ました。母も寝たよ。";
    std::fs::write(&film, b"only its name counts here").unwrap();
    std::fs::write(
        &subtitle,
        format!("1\n00:00:00,000 --> 00:00:04,000\n{text}\n"),
    )
    .unwrap();
    let open = json!({"type": "open_source", "path": film, "packageId": JAPANESE});
    let source = app.call(&open)["window"]["source"]["id"].clone();
    app.call(&json!({"type": "attach_subtitles", "sourceId": source, "path": subtitle}));
    let batch = app.call(&json!({"type": "analyze_source", "sourceId": source, "positionMs": 0}));
    let tokens = batch["batch"]["cues"][0]["tokens"].as_array().unwrap();
    let whole: String = tokens
        .iter()
        .map(|token| token["text"].as_str().unwrap())
        .collect();
    assert_eq!(whole, text);

    let of = |studied: bool| -> BTreeSet<_> {
        let found = tokens
            .iter()
            .filter(|token| token["candidates"][0].is_object());
        let found = found.filter(|token| token["notStudied"].is_null() == studied);
        found.map(|token| token["text"].as_str().unwrap()).collect()
    };
    assert_eq!(
        of(true),
        ["友達", "駅", "本", "読ん", "パン", "食べ", "寝", "母"].into()
    );
    assert_eq!(
        of(false),
        ["は", "で", "を", "て", "まし", "た", "も", "よ"].into()
    );

    let meanings: Vec<_> = tokens
        .iter()
        .filter(|token| ["は", "で", "て"].iter().any(|text| token["text"] == *text))
        .map(|token| {
            let item = app.item(&words::first(token));
            assert_eq!(item["notStudied"], true, "{item}");
            item["senses"][0]["definitions"][0]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    // で stands after a place, and then after a verb, where it is another particle.
    assert_eq!(meanings, ["indicates sentence topic", "at", "and", "and"]);

    let per_million = |text: &str| {
        let token = tokens.iter().find(|token| token["text"] == text);
        app.item(&words::first(token.unwrap()))["perMillion"].as_f64()
    };
    assert!(
        per_million("食べ") > Some(50.0),
        "every form of 食べる counts"
    );
    assert_eq!(per_million("は"), None);

    let topic = tokens.iter().find(|token| token["text"] == "は").unwrap();
    let found = words::first(topic);
    app.call(&meeting(
        JAPANESE,
        &json!([topic["start"], topic["end"]]),
        &found,
    ));
    assert_eq!(app.meetings("jmdict:2028920"), (1, 1));
}

/// A card for a particle can be there from before, or because somebody wanted it.
#[test]
fn review_passes_over_a_card_for_a_particle_and_practice_by_hand_does_not() {
    let app = App::new(JAPANESE, japanese());
    let particle = json!({"item": "jmdict:2028920", "seen": [], "link": null});
    let found = app.call(&words::look_up(JAPANESE, &particle))["item"].clone();
    assert_eq!(found["item"]["notStudied"], true);
    let save = |command: &str, target: &Value, phrase: &str, meaning: &str| {
        let revision = target.is_string().then(|| found["packageRevision"].clone());
        let content = json!({"packageId": JAPANESE, "targetId": target, "packageRevision": revision,
            "sense": null, "phrase": phrase, "sound": "", "meaning": meaning, "context": "", "notes": "",
            "examples": [], "source": null, "attachments": []});
        let command = json!({"commandId": command, "distinct": true, "content": content});
        let saved = app.call(&json!({"type": "create_material", "command": command}));
        saved["outcome"]["material"]["id"].clone()
    };
    let topic = save("topic", &particle["item"], "は", "indicates sentence topic");
    let review = |command: Value| {
        let reply = app.call(&json!({"type": "review", "command": command}));
        reply["commit"]["session"].clone()
    };
    let start = |id: &str, mode: Value| {
        review(json!({"kind": "start", "start": {"commandId": id, "sessionId": id, "mode": mode}}))
    };
    assert_eq!(
        start("only", json!({"kind": "continuous"}))["state"],
        "complete"
    );
    let station = save("station", &Value::Null, "駅", "station");
    let asked = start("both", json!({"kind": "continuous"}));
    assert_eq!(asked["encounter"]["materialId"], station);
    let items = json!([{"materialId": topic, "source": null}]);
    let practised = start("by hand", json!({"kind": "practice", "items": items}));
    assert_eq!(practised["encounter"]["materialId"], topic);
}
