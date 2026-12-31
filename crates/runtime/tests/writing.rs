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
        "id": id, "version": "1", "abiVersion": 2,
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
    let grade = json!({"targetId": target, "quality": "fluent", "way": "remembered", "easy": false});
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
        "commandId": command, "packageId": SOUTH, "environment": "reader",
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

/// A book with letters in its pictures: one in the page, one that names its language, one that is
/// broken and one as a file.
fn book_with_pictures(folder: &Path) -> std::path::PathBuf {
    let svg = |rest: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{rest}><text>{WORD}</text></svg>");
    let chapter = format!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>{WORD}</p>{}{}<img src=\"broken.svg\"/><img src=\"drawn.svg\"/></body></html>",
        svg(""),
        svg(" lang=\"ja\""),
    );
    let package = "<package><manifest><item id=\"c\" href=\"c.xhtml\" media-type=\"application/xhtml+xml\"/>\
        <item id=\"b\" href=\"broken.svg\" media-type=\"image/svg+xml\"/>\
        <item id=\"d\" href=\"drawn.svg\" media-type=\"image/svg+xml\"/></manifest><spine><itemref idref=\"c\"/></spine></package>";
    let path = folder.join("pictures.epub");
    let mut book = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let plain = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in [
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", "<container><rootfiles><rootfile full-path=\"book.opf\"/></rootfiles></container>"),
        ("book.opf", package),
        ("c.xhtml", &chapter),
        ("broken.svg", "<svg><text>"),
        ("drawn.svg", &svg(" width=\"9\"")),
    ] {
        book.start_file(name, plain).unwrap();
        std::io::Write::write_all(&mut book, text.as_bytes()).unwrap();
    }
    book.finish().unwrap();
    path
}

/// Every picture of the open book as it is handed out: its place and its text.
fn pictures(app: &RuntimeExecutor, book: &Value) -> Vec<(String, String)> {
    let source = &book["window"]["source"]["id"];
    let blocks = book["window"]["blocks"].as_array().unwrap().iter();
    let images = blocks.filter_map(|block| block["image"]["resourceId"].as_str());
    let hand_out = |image: &str| {
        let request = json!({"type": "document_resource", "sourceId": source, "resourceId": image});
        let location = call(app, &request)["location"].clone();
        let path = location["path"].as_str().unwrap().to_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(location["byteLength"], json!(text.len()), "a host reads exactly this much");
        (path, text)
    };
    images.map(hand_out).collect()
}

#[test]
fn the_letters_in_a_picture_of_a_book_are_in_the_writing_of_the_language_it_is_read_in() {
    let folder = tempfile::tempdir().unwrap();
    let profile = folder.path().join("profile");
    let path = book_with_pictures(folder.path());
    let app = open(&profile);
    let read_in = |app: &RuntimeExecutor, package: &str| {
        let book = call(app, &json!({"type": "open_document", "path": path, "packageId": package}));
        pictures(app, &book)
    };
    let head = "<svg xmlns=\"http://www.w3.org/2000/svg\"";
    let rest = format!("<text>{WORD}</text></svg>");
    let expected = |tag: &str| {
        let named = format!("<svg xml:lang=\"{tag}\" xmlns=\"http://www.w3.org/2000/svg\"");
        [
            format!("{named}>{rest}"),
            format!("{head} lang=\"ja\">{rest}"),
            "<svg><text>".to_owned(),
            format!("{named} width=\"9\">{rest}"),
        ]
    };
    let texts = |all: &[(String, String)]| all.iter().map(|(_, text)| text.clone()).collect::<Vec<_>>();
    let north = read_in(&app, NORTH);
    assert_eq!(texts(&north), expected("zh-Hans"));
    // The same book in the other language is the same book, and its pictures have another address.
    let south = read_in(&app, SOUTH);
    assert_eq!(texts(&south), expected("zh-Hant"));
    assert_ne!(north[0].0, south[0].0);
    assert_eq!(texts(&north), expected("zh-Hans"), "nobody writes over what is being read");
    drop(app);
    // What was made for a language is made again when it is asked for, and the book was never touched.
    let app = open(&profile);
    assert!(!Path::new(&south[0].0).exists());
    assert_eq!(read_in(&app, SOUTH), south);
    let silent = Runtime::open(&profile.with_file_name("silent"), CodePolicy::MobileBundled, None, vec![package(NORTH, None, None)]);
    let silent = read_in(&RuntimeExecutor::new(silent.unwrap()), NORTH);
    assert_eq!(silent[0].1, format!("{head}>{rest}"));
}
