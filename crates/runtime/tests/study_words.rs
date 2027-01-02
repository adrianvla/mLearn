//! What a package calls no word to study is in no list and no count, and is still there in a text,
//! in the Inspector and in the history. With the real packages, compiled.
use mlearn_core::history::Dot;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPackage, Runtime, RuntimeExecutor, catalog::Manifest};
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

fn japanese() -> BundledPackage {
    packaged(JAPANESE)
}

fn packaged(id: &str) -> BundledPackage {
    let artifacts = target().join("plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|item| item.id == id).unwrap();
    let assets = manifest.assets.iter().map(|(key, artifact)| {
        let bytes = std::fs::read(artifacts.join(&artifact.path)).unwrap();
        (key.clone(), bytes.into())
    });
    BundledPackage {
        code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
        assets: assets.collect(),
        manifest,
    }
}

fn tide() -> BundledPackage {
    let path = target().join("wasm32-unknown-unknown/release/mlearn_example_tide.wasm");
    let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
    let manifest = json!({
        "id": TIDE, "version": "1", "abiVersion": 6, "assets": {},
        "capabilities": ["describe", "links", "read", "ask", "check"],
        "code": {"path": "tide.wasm", "byteLength": code.len(),
            "sha256": format!("{:x}", sha2::Sha256::digest(&code))},
    });
    BundledPackage {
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
    fn new(package: &'static str, plugin: BundledPackage) -> Self {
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
        json!({"packageId": self.package, "list": "knowledge",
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
        "things": [{"place": place, "candidates": [found], "scaffolds": []}],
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
        .map(|item| item["item"]["summary"]["itemId"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["tide:sign/boat", "tide:sign/wave"]);
    assert_eq!(page["count"], 2);

    let all = app.select(
        "all",
        &json!({"kind": "matching", "query": app.everything()}),
    );
    assert_eq!(all["selection"]["itemCount"], 2, "{all}");
    let one = json!({"kind": "items", "query": app.everything(),
        "items": [{"kind": "item", "itemId": "tide:sign/still"}]});
    assert_eq!(app.select("one", &one)["type"], "error");
    let sync = json!({"type": "prepare_word_sync", "query": {"packageId": TIDE,
        "ability": "example.tide:understand", "limit": 8,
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
            .filter(|token| token["content"]["candidates"][0].is_object());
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
        let content = json!({"packageId": JAPANESE, "itemId": target, "packageRevision": revision,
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

/// Whoever chooses the sports bat must not be told that they know the animal. And all meanings that
/// the open entry shows have helped, not only the first one.
#[test]
fn a_chosen_meaning_is_the_known_one_and_every_meaning_that_was_shown_has_helped() {
    for (package, text) in [("org.mlearn.english", "bat"), (JAPANESE, "甘い")] {
        let app = App::new(package, packaged(package));
        let file = app.folder.path().join("word.txt");
        std::fs::write(&file, text).unwrap();
        let opened =
            app.call(&json!({"type": "open_document", "path": file, "packageId": package}));
        let source = &opened["window"]["source"]["id"];
        let read = json!({"type": "analyze_document", "sourceId": source, "position": null});
        let word =
            app.call(&read)["batch"]["blocks"][0]["tokens"][0]["content"]["candidates"][0].clone();
        let language = app.call(&json!({"type": "describe_language", "packageId": package}));
        let ability = language["description"]["abilities"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let known = || app.call(&words::look_up(package, &word))["item"].clone();
        let found = known();
        let first = found["item"]["main"][&ability].clone();
        let meant = found["meant"].as_array().unwrap();
        let senses = found["item"]["senses"].as_array().unwrap();
        assert_eq!(meant.len(), senses.len(), "{package}");
        let mut others = meant.iter().zip(senses).skip(1);
        let (chosen, sense) = others
            .find_map(|(links, sense)| {
                let link = links.get(&ability).filter(|link| **link != first)?;
                Some((link.as_str().unwrap().to_owned(), sense))
            })
            .unwrap_or_else(|| panic!("{package}: {text} has one meaning only"));
        let links = found["item"]["links"].as_array().unwrap();
        let link = links.iter().find(|link| {
            let name = link["link"].as_str().unwrap();
            chosen
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('>'))
        });
        let ends = link.unwrap()["ends"].as_object().unwrap();
        assert!(
            ends.values().any(|end| end["dot"] == sense["dot"]),
            "{chosen}: {sense}"
        );

        let mut met = meeting(package, &json!([0, text.len()]), &word);
        met["meeting"]["environment"] = json!("reader");
        met["meeting"]["played"] = json!(null);
        app.call(&met);
        let tap = json!({"type": "tap", "tap": {"commandId": "known", "link": chosen, "said": "known",
            "met": {"packageId": package, "expectedRevision": null, "item": word["item"], "seen": []},
            "environment": "reader", "cue": [], "minutesEast": 60,
            "thing": {"place": [0, text.len()], "candidates": [word], "scaffolds": []}}});
        app.call(&tap);
        let states = known()["states"].clone();
        let of = |link: &str| {
            let mut all = states.as_array().unwrap().iter();
            all.find(|state| state["link"] == link)
                .map(|state| state["state"].clone())
        };
        assert_eq!(of(&chosen), Some(json!("known")), "{package}");
        assert_eq!(
            of(first.as_str().unwrap()),
            None,
            "{package}: the first meaning was not meant"
        );

        let profile = app.folder.path().join("profile/profile.sqlite3");
        drop(app.runtime);
        let db = rusqlite::Connection::open(profile).unwrap();
        let body: String = db
            .query_row(
                "SELECT body FROM event WHERE body->>'$.k'='meeting/1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        let helps = body["scaffolds"].as_array().unwrap();
        let entry = helps
            .iter()
            .find(|help| help["scaffold"]["kind"] == "inspector")
            .unwrap();
        for link in [&chosen, first.as_str().unwrap()] {
            assert_eq!(entry["scaffold"]["gives"][link], "all", "{package}: {link}");
        }
    }
}

/// Nothing is known about such a word, so it has no link, no state and nothing to save.
#[test]
fn a_word_without_an_entry_is_no_text_and_has_nothing_to_save() {
    for (package, text, word) in [
        (
            "org.mlearn.english",
            "A flumperquill walked.",
            "flumperquill",
        ),
        (JAPANESE, "フランパキルが歩く。", "フランパキル"),
    ] {
        let app = App::new(package, packaged(package));
        let file = app.folder.path().join("word.txt");
        std::fs::write(&file, text).unwrap();
        let opened =
            app.call(&json!({"type": "open_document", "path": file, "packageId": package}));
        let source = &opened["window"]["source"]["id"];
        let read = json!({"type": "analyze_document", "sourceId": source, "position": null});
        let batch = app.call(&read)["batch"].clone();
        let tokens = batch["blocks"][0]["tokens"].as_array().unwrap();
        let of = |text: &str| tokens.iter().find(|token| token["text"] == text);
        let unknown = of(word).unwrap_or_else(|| panic!("{tokens:?}"));
        assert_eq!(unknown["content"], json!({"kind": "no_entry"}));
        let end = tokens.last().unwrap();
        assert_eq!(end["content"], json!({"kind": "text"}), "{end}");
        let known = tokens
            .iter()
            .filter(|token| token["content"]["kind"] == "word");
        assert!(known.count() > 0);
        let states = batch["annotations"].as_array().unwrap().iter();
        let mut states = states.filter(|state| state["tokenStart"] == unknown["start"]);
        assert!(states.all(|state| state["status"] == "unresolved"));
    }
}
