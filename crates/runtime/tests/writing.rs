//! In which letter shapes a text was shown, with two stand-in packages that share a character and
//! nothing else: one language in two writings, as two packages.
use mlearn_core::history::WritingTag;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, RuntimeExecutor};
use serde_json::{Value, json};
use sha2::Digest;
use std::path::Path;

const NORTH: &str = "example.north";
const SOUTH: &str = "example.south";
/// The character both write, each in its own shape.
const WORD: &str = "直";

/// `described` is the writing its texts are in, `named` the one its manifest gives.
fn package(id: &str, described: Option<&str>, named: Option<&str>) -> BundledPlugin {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/wasm32-unknown-unknown/release/mlearn_example_standin.wasm");
    let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
    let name = id.trim_start_matches("example.");
    let language = json!({"package": id, "name": name, "label": name, "writing": described,
        "words": [[WORD, "straight"], ["骨", "bone"]]});
    let language = language.to_string().into_bytes();
    let sha256 = |bytes: &[u8]| format!("{:x}", sha2::Sha256::digest(bytes));
    let mut manifest = json!({
        "id": id, "version": "1", "abiVersion": 1,
        "capabilities": ["describe", "links", "read", "ask", "check"],
        "code": {"path": "standin.wasm", "byteLength": code.len(), "sha256": sha256(&code)},
        "assets": {"language.json": {"path": "language.json", "byteLength": language.len(),
            "sha256": sha256(&language)}},
    });
    if let Some(named) = named {
        manifest["writing"] = json!(named);
        manifest["letters"] = json!("直骨");
    }
    BundledPlugin {
        manifest: serde_json::from_value(manifest).unwrap(),
        code,
        assets: [("language.json".to_owned(), language.into())].into(),
    }
}

fn open(root: &Path) -> RuntimeExecutor {
    let both = vec![
        package(NORTH, Some("zh-Hans"), Some("zh-Hans")),
        package(SOUTH, Some("zh-Hant"), Some("zh-Hant")),
    ];
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, both);
    RuntimeExecutor::new(runtime.unwrap())
}

fn ask(app: &RuntimeExecutor, request: &Value) -> Value {
    serde_json::from_str(&app.execute(&request.to_string())).unwrap()
}

fn call(app: &RuntimeExecutor, request: &Value) -> Value {
    let reply = ask(app, request);
    assert_ne!(reply["type"], "error", "{request}: {reply}");
    reply
}

fn item(package: &str) -> String {
    format!("{}:word/{WORD}", package.trim_start_matches("example."))
}

fn look_up(app: &RuntimeExecutor, package: &str) -> Value {
    let met = json!({"packageId": package, "expectedRevision": null, "item": item(package), "seen": []});
    call(app, &json!({"type": "look_up", "met": met}))["item"].clone()
}

/// The saved events of a kind, oldest first.
fn events(root: &Path, kind: &str) -> Vec<Value> {
    let db = rusqlite::Connection::open(root.join("profile.sqlite3")).unwrap();
    let mut all = db.prepare("SELECT body FROM event ORDER BY rowid").unwrap();
    let all = all.query_map([], |row| row.get::<_, String>(0)).unwrap();
    all.map(|body| serde_json::from_str::<Value>(&body.unwrap()).unwrap())
        .filter(|event| event["k"] == kind)
        .collect()
}

/// Asks what the character means, shows the solution and takes the answer as right.
fn practise(app: &RuntimeExecutor, package: &str, name: &str, drawn: &[&str]) -> Value {
    let mode = json!({"kind": "target_practice", "items": [{"packageId": package,
        "packageRevision": look_up(app, package)["packageRevision"], "targetId": item(package),
        "capabilities": [format!("{package}:understand")], "source": null}]});
    let review = |command: Value| {
        let reply = call(app, &json!({"type": "review", "command": command}));
        reply["commit"]["session"].clone()
    };
    let asked = review(json!({"kind": "start",
        "start": {"commandId": format!("{name}-start"), "sessionId": name, "mode": mode}}));
    let next = |session: &Value, step: &str| {
        json!({"commandId": format!("{name}-{step}"), "sessionId": name, "expectedRevision": session["revision"]})
    };
    let id = &asked["encounter"]["id"];
    let shown = review(json!({"kind": "reveal", "mutation": next(&asked, "reveal"),
        "encounterId": id, "drawn": drawn}));
    let target = &shown["encounter"]["targets"][0]["id"];
    let grade = json!({"targetId": target, "quality": "fluent", "method": "remembered", "easy": false});
    review(json!({"kind": "submit", "mutation": next(&shown, "submit"),
        "response": {"encounterId": id, "grades": [grade], "drawn": drawn}}));
    shown["encounter"].clone()
}

#[test]
fn a_question_says_its_writing_and_the_answer_keeps_it_only_if_it_was_drawn() {
    let folder = tempfile::tempdir().unwrap();
    let app = open(folder.path());
    let encounter = practise(&app, NORTH, "drawn", &["zh-Hans"]);
    assert_eq!((&encounter["cue"], &encounter["cueWriting"]), (&json!(WORD), &json!("zh-Hans")));
    // The meaning is in the learner's language, and nobody claims anything about it.
    assert_eq!((&encounter["answer"], &encounter["answerWriting"]), (&json!("straight"), &Value::Null));
    // This device had no font for the second package.
    practise(&app, SOUTH, "not-drawn", &[]);
    // And this one names shapes the question was never in.
    practise(&app, SOUTH, "another", &["zh-Hans"]);
    drop(app);
    let cues: Vec<_> = events(folder.path(), "answer/1").iter().map(|answer| answer["cue"].clone()).collect();
    let plain = json!([{"ch": "text", "v": WORD}]);
    assert_eq!(cues, [json!([{"ch": "text", "v": WORD, "writing": "zh-Hans"}]), plain.clone(), plain]);
}

#[test]
fn knowing_a_character_in_one_language_says_nothing_about_it_in_another() {
    let folder = tempfile::tempdir().unwrap();
    let app = open(folder.path());
    practise(&app, NORTH, "north", &["zh-Hans"]);
    let link = |package: &str| look_up(&app, package)["item"]["main"][format!("{package}:understand")].clone();
    assert_eq!(look_up(&app, NORTH)["states"], json!([{"link": link(NORTH), "state": "known"}]));
    assert_eq!(look_up(&app, SOUTH)["states"], json!([]));
    // Nor after the app was opened again and worked its views out anew.
    let known = link(NORTH);
    drop(app);
    let app = open(folder.path());
    assert_eq!(look_up(&app, NORTH)["states"], json!([{"link": known, "state": "known"}]));
    assert_eq!(look_up(&app, SOUTH)["states"], json!([]));
}

#[test]
fn a_host_learns_which_letters_the_font_of_a_writing_must_have() {
    let mut north = package(NORTH, Some("zh-Hans"), Some("zh-Hans"));
    for bad in ["", "直 骨", "直\n", &"直".repeat(65)] {
        north.manifest.letters = Some(bad.to_owned());
        assert!(north.manifest.validate().is_err(), "{bad:?}");
    }
    // One without the other leaves the look for a font without its check.
    north.manifest.letters = None;
    assert!(north.manifest.validate().is_err());
    north.manifest.letters = Some("直骨".into());
    let mut nameless = north.manifest.clone();
    nameless.writing = None;
    assert!(nameless.validate().is_err());

    let folder = tempfile::tempdir().unwrap();
    let runtime = Runtime::open(folder.path(), CodePolicy::MobileBundled, None, vec![north]);
    let app = RuntimeExecutor::new(runtime.unwrap());
    let letters = |tag: &str| app.letters_of(&WritingTag::parse(tag).unwrap()).unwrap();
    assert_eq!((letters("zh-Hans"), letters("zh-Hant")), ("直骨".into(), String::new()));
}

fn meeting(command: &str, writing: Option<&str>) -> Value {
    let mut meeting = json!({
        "commandId": command, "packageId": SOUTH, "at": "reader",
        "source": {"id": "book", "revision": "1"}, "began": 1_700_000_000_000_i64,
        "minutesEast": 60, "shownMs": 4_000, "played": null, "acts": [],
        "things": [{"place": [0, 3], "soundShown": false, "meaningShown": false,
            "candidates": [{"item": item(SOUTH), "seen": [], "link": format!("south:written/{WORD}>sense")}]}],
    });
    if let Some(writing) = writing {
        meeting["writing"] = json!(writing);
    }
    meeting
}

#[test]
fn a_meeting_keeps_its_writing_also_if_the_app_ends_in_the_middle_of_it() {
    let folder = tempfile::tempdir().unwrap();
    let app = open(folder.path());
    call(&app, &json!({"type": "meet", "meeting": meeting("over", Some("zh-Hant"))}));
    // The print of a page image.
    call(&app, &json!({"type": "meet", "meeting": meeting("print", None)}));
    call(&app, &json!({"type": "keep_meeting", "meeting": meeting("cut", Some("zh-Hant"))}));
    drop(app);
    let app = open(folder.path());
    call(&app, &json!({"type": "save_kept_meetings"}));
    drop(app);
    let met = events(folder.path(), "met/1");
    let writings: Vec<_> = met.iter().map(|met| met.get("writing")).collect();
    assert_eq!(writings, [Some(&json!("zh-Hant")), None, Some(&json!("zh-Hant"))]);
}

#[test]
fn a_writing_that_is_not_well_formed_goes_nowhere() {
    let folder = tempfile::tempdir().unwrap();
    let app = open(folder.path());
    let refused = json!({"type": "meet", "meeting": meeting("odd", Some("zh_hant"))});
    assert_eq!(ask(&app, &refused)["type"], "error");
    drop(app);
    assert!(events(folder.path(), "met/1").is_empty());

    let describe = |package: BundledPlugin| {
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::open(folder.path(), CodePolicy::MobileBundled, None, vec![package]);
        let app = RuntimeExecutor::new(runtime.unwrap());
        ask(&app, &json!({"type": "describe_language", "packageId": NORTH}))
    };
    let good = describe(package(NORTH, Some("zh-Hans"), Some("zh-Hans")));
    assert_eq!(good["description"]["writing"], "zh-Hans");
    let silent = describe(package(NORTH, None, None));
    assert_eq!((&silent["type"], &silent["description"]["writing"]), (&json!("language"), &Value::Null));
    assert_eq!(describe(package(NORTH, Some("ZH-hans"), None))["type"], "error");
    // The name in a list and the texts would be drawn differently.
    for (described, named) in [
        (Some("zh-Hans"), Some("zh-Hant")),
        (Some("zh-Hans"), None),
        (None, Some("zh-Hans")),
    ] {
        assert_eq!(describe(package(NORTH, described, named))["type"], "error", "{described:?} {named:?}");
    }
}
