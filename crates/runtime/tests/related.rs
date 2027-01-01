//! The items near an item, from the real packages.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPackage, Runtime, catalog::Manifest};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[path = "support/words.rs"]
mod words;

fn open(root: &Path, package: &str) -> Runtime {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|item| item.id == package).unwrap();
    let assets = manifest.assets.iter().map(|(key, artifact)| {
        let bytes = std::fs::read(artifacts.join(&artifact.path)).unwrap();
        (key.clone(), bytes.into())
    });
    let bundled = BundledPackage {
        code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
        assets: assets.collect::<BTreeMap<_, _>>(),
        manifest,
    };
    Runtime::open(root, CodePolicy::MobileBundled, None, vec![bundled]).unwrap()
}

fn execute(runtime: &mut Runtime, request: &Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

/// The first word a text is read as.
fn read(runtime: &mut Runtime, package: &str, text: &str) -> Value {
    let page = execute(runtime, &words::read(package, text));
    let found = &page["output"]["found"][0][0]["items"][0];
    assert!(found["item"].is_string(), "{page}");
    json!({"item": found["item"], "seen": found["dots"]})
}

fn request(package: &str, word: &Value, after: &Value) -> Value {
    json!({"type": "related", "query": {"after": after, "met": {"packageId": package,
        "expectedRevision": null, "item": word["item"], "seen": word["seen"]}}})
}

/// Every page around a word. Each related item has a reason to be there.
fn all(runtime: &mut Runtime, package: &str, word: &Value) -> Vec<Value> {
    let (mut pages, mut after) = (Vec::new(), Value::Null);
    let mut names = BTreeSet::new();
    loop {
        let reply = execute(runtime, &request(package, word, &after));
        assert_eq!(reply["type"], "related", "{reply}");
        let page = reply["page"].clone();
        for related in page["related"].as_array().unwrap() {
            let item = &related["item"];
            assert_ne!(item["item"], word["item"]);
            assert!(names.insert(item["item"].to_string()), "{item} came twice");
            let own = item["links"].as_array().unwrap().iter();
            let own: Vec<_> = own.map(|link| link["link"].as_str().unwrap()).collect();
            let mut bridges = page["bridges"].as_array().unwrap().iter();
            assert!(bridges.any(|bridge| {
                let to = bridge["to"].as_str().unwrap();
                own.contains(&to.rsplit_once('>').unwrap().0) && bridge["label"] != ""
            }));
        }
        after = page["next"].clone();
        pages.push(page);
        assert!(pages.len() < 64);
        if after.is_null() {
            return pages;
        }
    }
}

fn related(pages: &[Value]) -> impl Iterator<Item = &Value> {
    let pages = pages.iter();
    pages.flat_map(|page| page["related"].as_array().unwrap())
}

#[test]
fn knowing_a_word_says_nothing_about_the_words_that_share_its_meaning() {
    let directory = tempfile::tempdir().unwrap();
    let package = "org.mlearn.english";
    let mut runtime = open(directory.path(), package);
    let run = read(&mut runtime, package, "run");
    let before = all(&mut runtime, package, &run);
    assert!(before.len() > 1);
    assert!(related(&before).all(|word| word["states"] == json!([])));
    let looked_up = execute(&mut runtime, &words::look_up(package, &run))["item"].clone();
    let mut word = run.clone();
    word["link"] = looked_up["item"]["main"]["org.mlearn.english:meaning"].clone();
    let tapped = execute(&mut runtime, &words::tap("run", package, &word, "known"));
    assert_eq!(words::state(&tapped["item"], &word), "known");

    drop(runtime);
    let mut runtime = open(directory.path(), package);
    let after = all(&mut runtime, package, &run);
    assert_eq!(words::state(&after[0]["center"], &word), "known");
    assert_eq!(
        related(&after).collect::<Vec<_>>(),
        related(&before).collect::<Vec<_>>()
    );
    let mut outdated = request(package, &run, &Value::Null);
    outdated["query"]["met"]["expectedRevision"] = json!("0".repeat(64));
    assert_eq!(execute(&mut runtime, &outdated)["type"], "error");
}

#[test]
fn a_word_leads_to_the_ones_that_sound_the_same_and_to_the_characters_it_is_written_with() {
    let directory = tempfile::tempdir().unwrap();
    let package = "org.mlearn.japanese";
    let mut runtime = open(directory.path(), package);
    let bridge = read(&mut runtime, package, "橋");
    let pages = all(&mut runtime, package, &bridge);
    let titled = |title: &str| -> Vec<&Value> {
        let mut found: Vec<_> = related(&pages).collect();
        found.retain(|word| word["item"]["shown"][0]["v"] == title);
        found
    };
    assert!(!titled("箸").is_empty() || !titled("端").is_empty());
    let character = titled("橋");
    let facts = character
        .iter()
        .find_map(|word| word["item"]["facts"].as_array());
    let facts = facts.expect("the character tells about itself");
    let value = |label: &str| facts.iter().find(|fact| fact["label"] == label).unwrap();
    assert_eq!(value("Strokes")["values"], json!(["16"]));
    assert_eq!(value("School grade")["values"], json!(["3"]));
    let parts = value("Parts")["values"].as_array().unwrap();
    assert!(parts.contains(&json!("木")));
}

#[test]
fn a_package_that_cannot_tell_what_is_near_is_an_error_and_not_an_empty_list() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), "example.hello");
    let word = json!({"item": "hello:word", "seen": []});
    let reply = execute(&mut runtime, &request("example.hello", &word, &Value::Null));
    assert_eq!(reply["type"], "error");
}
