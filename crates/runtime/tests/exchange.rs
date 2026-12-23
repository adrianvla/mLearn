use mlearn_core::ImportedReview;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, RuntimeExecutor, catalog::Manifest};
use mlearn_storage::anki_collection::{AnkiDeckExport, AnkiNote, write_anki_collection};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::Path};
use zip::write::SimpleFileOptions;

const ENGLISH: &str = "org.mlearn.english";
const PNG: &[u8] = include_bytes!("../../../tests/fixtures/exchange/v2-profile/flashcard-images/river.png");

fn open(root: &Path) -> RuntimeExecutor {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let bundled = manifests
        .into_iter()
        .filter(|m| m.id == ENGLISH)
        .map(|manifest| BundledPlugin {
            code: fs::read(artifacts.join(&manifest.code.path)).unwrap(),
            assets: manifest
                .assets
                .iter()
                .map(|(key, artifact)| (key.clone(), fs::read(artifacts.join(&artifact.path)).unwrap().into()))
                .collect::<BTreeMap<_, _>>(),
            manifest,
        })
        .collect();
    RuntimeExecutor::new(Runtime::open(root, CodePolicy::MobileBundled, None, bundled).unwrap())
}

fn exchange(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&json!({"type":"exchange","command":command}).to_string())).unwrap();
    assert_eq!(reply["type"], "exchange", "{reply}");
    reply["result"].clone()
}

fn refused(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&json!({"type":"exchange","command":command}).to_string())).unwrap();
    assert_eq!(reply["type"], "error", "{reply}");
    reply
}

fn import_all(runtime: &RuntimeExecutor, preview: &Value, language: Value, package: &str) -> Value {
    let (mut offset, mut totals) = (0, json!({"created":0,"reused":0,"updated":0,"reviews":0,"knowledgeAdded":0,"knowledgePresent":0,"issues":[]}));
    loop {
        let progress = exchange(runtime, json!({"action":"import","source":preview["source"],"language":language,"packageId":package,"offset":offset}))["progress"].clone();
        for key in ["created", "reused", "updated", "reviews", "knowledgeAdded", "knowledgePresent"] {
            totals[key] = json!(totals[key].as_u64().unwrap() + progress["tally"][key].as_u64().unwrap());
        }
        totals["issues"].as_array_mut().unwrap().extend(progress["tally"]["issues"].as_array().unwrap().iter().cloned());
        match progress["next"].as_u64() {
            Some(next) => offset = next,
            None => return totals,
        }
    }
}

fn materials(runtime: &RuntimeExecutor, query: &str) -> Vec<Value> {
    let reply: Value = serde_json::from_str(&runtime.execute(&json!({"type":"materials","query":{"after":null,"query":query,"sourceId":null,"includeExcluded":true}}).to_string())).unwrap();
    reply["page"]["items"].as_array().unwrap().clone()
}

const MEANING: &str = "org.mlearn.english:meaning";

fn knowledge(runtime: &RuntimeExecutor, target: &str) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&json!({"type":"knowledge","keys":[{"packageId":ENGLISH,"targetId":target,"capability":MEANING}]}).to_string())).unwrap();
    reply["projections"][0].clone()
}

fn issue_pairs(issues: &Value) -> Vec<(String, String)> {
    issues.as_array().unwrap().iter().map(|i| (i["reason"].as_str().unwrap().into(), i["subject"].as_str().unwrap().into())).collect()
}

fn tree_digest(root: &Path) -> String {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { stack.push(path) } else { files.push(path) }
        }
    }
    files.sort();
    let mut hash = Sha256::new();
    for file in files {
        hash.update(file.strip_prefix(root).unwrap().to_string_lossy().as_bytes());
        hash.update(fs::read(&file).unwrap());
    }
    format!("{:x}", hash.finalize())
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() { copy_tree(&path, &target) } else { fs::copy(&path, &target).unwrap(); }
    }
}

fn anki_package(path: &Path, modified: i64, meaning: &str) {
    let review = |id: i64, rating: u8| (id, ImportedReview { answered_at_ms: id, rating, interval_days: 3, duration_ms: 4000 });
    write_package(path, vec![
        AnkiNote { id: 1_700_000_000_001, guid: "Gx1&river".into(), note_type: "Basic".into(),
            fields: vec![("Front".into(), "stream<img src=\"river.png\">".into()), ("Back".into(), meaning.into()), ("Hint".into(), "water".into())],
            tags: vec!["nature".into()], modified, reviews: vec![review(1_700_000_100_000, 3), review(1_700_000_200_000, 1)] },
        AnkiNote { id: 1_700_000_000_002, guid: "Gx2&bank".into(), note_type: "Basic".into(),
            fields: vec![("Front".into(), "<b>bank</b>".into()), ("Back".into(), "the side of a river".into()), ("Hint".into(), String::new())],
            tags: vec![], modified, reviews: vec![] },
    ], &[("river.png", PNG)]);
}

fn write_package(path: &Path, notes: Vec<AnkiNote>, media: &[(&str, &[u8])]) {
    let staging = tempfile::tempdir().unwrap();
    let collection = staging.path().join("collection.anki2");
    write_anki_collection(&collection, &AnkiDeckExport {
        deck: "Vocabulary".into(),
        note_type: "Basic".into(),
        field_names: vec!["Front".into(), "Back".into(), "Hint".into()],
        notes,
    }, 1_733_000_000_000).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    zip.start_file("collection.anki2", SimpleFileOptions::default()).unwrap();
    zip.write_all(&fs::read(&collection).unwrap()).unwrap();
    zip.start_file("media", SimpleFileOptions::default()).unwrap();
    let names: BTreeMap<String, &str> = media.iter().enumerate().map(|(index, (name, _))| (index.to_string(), *name)).collect();
    zip.write_all(json!(names).to_string().as_bytes()).unwrap();
    for (index, (_, bytes)) in media.iter().enumerate() {
        zip.start_file(index.to_string(), SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn v2_profile_copy_imports_once_with_provenance_and_leaves_the_source_unchanged() {
    // Given a copy of a sanitized v2 profile.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/exchange/v2-profile");
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("v2-copy");
    copy_tree(&fixture, &source);
    let before = tree_digest(&source);
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());

    // When it is inspected, the groups, media and unsupported parts are reported before any write.
    let preview = exchange(&runtime, json!({"action":"inspect","path":source}))["preview"].clone();
    assert_eq!(preview["format"], "mlearn_v2");
    let groups = preview["groups"].as_array().unwrap();
    assert_eq!(groups.iter().map(|g| (g["language"].as_str().unwrap(), g["items"].as_u64().unwrap(), g["knowledge"].as_u64().unwrap())).collect::<Vec<_>>(), vec![("de", 1, 1), ("en", 2, 9)]);
    let issues = issue_pairs(&preview["issues"]);
    for expected in [("unmapped", "settings"), ("unmapped", "conversations"), ("missing_media", "missing.png"), ("unmapped", "tags"), ("unmapped", "schedule"),
        ("unmapped", "known words stored without their text"), ("unmapped", "word study exclusions"), ("unmapped", "word candidates")] {
        assert!(issues.contains(&(expected.0.into(), expected.1.into())), "{issues:?}");
    }
    assert!(materials(&runtime, "").is_empty(), "inspection must not write");
    assert_eq!(knowledge(&runtime, "wn30:n:09411430:river")["imported"], Value::Null, "inspection must not write");

    // And the learner already asserted a word here that the source calls unknown.
    let meadow = "wn30:n:08570634:meadow";
    let asserted: Value = serde_json::from_str(&runtime.execute(&json!({"type":"change_claim","change":{"commandId":"meadow-known",
        "key":{"packageId":ENGLISH,"targetId":meadow,"capability":MEANING},"claim":true}}).to_string())).unwrap();
    assert_eq!(asserted["projection"]["claim"], true, "{asserted}");

    // Then importing the English group creates its items with media and origin, and its word knowledge.
    let first = import_all(&runtime, &preview, json!("en"), ENGLISH);
    assert_eq!((first["created"].as_u64(), first["reused"].as_u64()), (Some(2), Some(0)), "{first}");
    assert_eq!((first["knowledgeAdded"].as_u64(), first["knowledgePresent"].as_u64(), first["reviews"].as_u64()), (Some(9), Some(0), Some(2)), "{first}");
    let issues = issue_pairs(&first["issues"]);
    for expected in [("conflict", "meadow"), ("unmapped", "words this language doesn’t recognise"), ("unmapped", "words marked without saying which meaning")] {
        assert!(issues.contains(&(expected.0.into(), expected.1.into())), "{issues:?}");
    }
    // An explicit statement naming one target becomes a claim; nothing becomes Review evidence.
    let river_knowledge = knowledge(&runtime, "wn30:n:09411430:river");
    assert_eq!((river_knowledge["claim"].clone(), river_knowledge["assessed"].clone()), (json!(true), Value::Null), "{river_knowledge}");
    assert_eq!(river_knowledge["imported"], json!({"format":"mlearn_v2","kind":"assertion","status":"known","exact":true,"atMs":1733100000000_i64,"seen":22}));
    // This profile's own claim is kept; the source's statement stays beside it.
    let meadow_knowledge = knowledge(&runtime, meadow);
    assert_eq!((meadow_knowledge["claim"].clone(), meadow_knowledge["imported"]["status"].clone()), (json!(true), json!("unknown")));
    // What the source only inferred, or a status without a v3 equivalent, is never a claim.
    let pebble = knowledge(&runtime, "wn30:n:09388023:pebble");
    assert_eq!((pebble["claim"].clone(), pebble["imported"]["kind"].clone(), pebble["imported"]["seen"].clone()), (Value::Null, json!("inference"), json!(14)));
    assert_eq!(pebble["imported"]["status"], "learning");
    assert_eq!(pebble["assessed"], Value::Null);
    let riverbank = knowledge(&runtime, "wn30:n:09415584:riverbank");
    assert_eq!((riverbank["claim"].clone(), riverbank["imported"]["status"].clone()), (Value::Null, json!("learning")));
    // A word with several meanings carries the statement to each of them without claiming any.
    let shore = knowledge(&runtime, "wn30:v:02710981:shore");
    assert_eq!((shore["claim"].clone(), shore["imported"]["exact"].clone(), shore["imported"]["status"].clone()), (Value::Null, json!(false), json!("known")));
    let river = materials(&runtime, "river").into_iter().find(|m| m["content"]["phrase"] == "river").unwrap();
    assert_eq!(river["content"]["meaning"], "a large natural stream of water");
    assert_eq!(river["content"]["examples"], json!(["The children walked home along the river."]));
    assert_eq!(river["media"].as_array().unwrap().iter().map(|m| m["mimeType"].as_str().unwrap()).collect::<Vec<_>>(), vec!["image/png", "audio/wav"]);
    let origins = exchange(&runtime, json!({"action":"origins","materialId":river["id"]}))["origins"].clone();
    assert_eq!(origins[0]["originId"], "mlearn-v2:card:a1f4c2e0-0000-4000-8000-000000000001");
    // The card's own answers become imported history: one per attempt, an undone answer left out.
    assert_eq!(origins[0]["reviews"], json!([
        {"answeredAtMs":1733000000000_i64,"rating":3,"intervalDays":3,"durationMs":4300},
        {"answeredAtMs":1732900000000_i64,"rating":1,"intervalDays":0,"durationMs":8000},
    ]));
    assert!(origins[0]["unmapped"].as_array().unwrap().contains(&json!("ease")));
    // Learners see those fields by the names the import reported: grouped, each once.
    let kept = origins[0]["kept"].as_array().unwrap();
    assert!(kept.contains(&json!("schedule")) && !kept.contains(&json!("ease")));
    assert_eq!(kept.iter().filter(|name| **name == json!("schedule")).count(), 1);

    // A rerun duplicates nothing; a removed item is not resurrected by importing again.
    let again = exchange(&runtime, json!({"action":"inspect","path":source}))["preview"].clone();
    assert_eq!(again["groups"][1]["imported"], 2);
    let rerun = import_all(&runtime, &again, json!("en"), ENGLISH);
    assert_eq!((rerun["created"].as_u64(), rerun["reused"].as_u64()), (Some(0), Some(2)));
    assert_eq!((rerun["knowledgeAdded"].as_u64(), rerun["knowledgePresent"].as_u64(), rerun["reviews"].as_u64()), (Some(0), Some(9), Some(0)), "{rerun}");
    assert!(!issue_pairs(&rerun["issues"]).iter().any(|(reason, _)| reason == "conflict"), "{rerun}");
    let walk = materials(&runtime, "walk home").into_iter().find(|m| m["content"]["phrase"] == "walk home").unwrap();
    let removed: Value = serde_json::from_str(&runtime.execute(&json!({"type":"remove_material","command":{"commandId":"remove-walk","id":walk["id"],"expectedRevision":walk["revision"]}}).to_string())).unwrap();
    assert_eq!(removed["type"], "material_removed", "{removed}");
    import_all(&runtime, &again, json!("en"), ENGLISH);
    assert_eq!(materials(&runtime, "").len(), 1);

    // After a restart the imported state persists and a further import still duplicates nothing.
    drop(runtime);
    let runtime = open(profile.path());
    let reopened = exchange(&runtime, json!({"action":"inspect","path":source}))["preview"].clone();
    let after_restart = import_all(&runtime, &reopened, json!("en"), ENGLISH);
    assert_eq!((after_restart["created"].as_u64(), after_restart["reused"].as_u64()), (Some(0), Some(2)));
    assert_eq!(materials(&runtime, "").len(), 1);
    let again = reopened;

    // Importing a group into a package that is not installed is refused, not substituted.
    assert_eq!(refused(&runtime, json!({"action":"import","source":again["source"],"language":"de","packageId":"org.mlearn.german","offset":0}))["code"], "exchange_package");
    assert_eq!(tree_digest(&source), before, "the source copy is only read");

    // An mLearn archive carries the imported knowledge with its original source into another profile.
    let archive = work.path().join("knowledge.mlearn");
    let exported = exchange(&runtime, json!({"action":"export","path":archive,"format":"mlearn_archive"}))["exported"].clone();
    assert_eq!(exported["knowledge"], 9, "{exported}");
    let mut zip = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap();
    let manifest: Value = serde_json::from_reader(zip.by_name("mlearn-exchange.json").unwrap()).unwrap();
    let unresolved = manifest["knowledge"].as_array().unwrap().iter()
        .find(|record| record["origin"] == "mlearn-v2:word:en:914cb64a1bfac4c6f9507c9d26b81ed91757fa051e3f8508140053834d1dda81").unwrap();
    assert_eq!(unresolved["word"], Value::Null);
    assert_eq!(unresolved["targets"], json!([]));
    assert_eq!(unresolved["payload"]["events"][0]["source"], "knownWordsList");
    let other = tempfile::tempdir().unwrap();
    let elsewhere = open(other.path());
    let restored = exchange(&elsewhere, json!({"action":"inspect","path":archive}))["preview"].clone();
    let tally = import_all(&elsewhere, &restored, Value::Null, ENGLISH);
    assert_eq!(tally["knowledgeAdded"].as_u64(), Some(9), "{tally}");
    let river_elsewhere = knowledge(&elsewhere, "wn30:n:09411430:river");
    assert_eq!((river_elsewhere["claim"].clone(), river_elsewhere["imported"]["format"].clone()), (json!(true), json!("mlearn_v2")));
    assert_eq!(knowledge(&elsewhere, meadow)["claim"], false, "the archived statement applies where nothing contradicts it");
}

#[test]
fn anki_packages_round_trip_identity_history_and_resolve_changes_explicitly() {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Vocabulary.apkg");
    anki_package(&package, 1_700_000_500, "a small river");
    let first = tempfile::tempdir().unwrap();
    let runtime = open(first.path());

    // Import keeps note identity, review history, media and the unmapped field.
    let preview = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    assert_eq!((preview["format"].as_str(), preview["reviews"].as_u64(), preview["media"].as_u64()), (Some("anki"), Some(2), Some(1)));
    let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
    assert_eq!((tally["created"].as_u64(), tally["reviews"].as_u64()), (Some(2), Some(2)), "{tally}");
    let stream = materials(&runtime, "stream")[0].clone();
    assert_eq!((stream["content"]["meaning"].as_str(), stream["media"].as_array().unwrap().len()), (Some("a small river"), 1));
    let origins = exchange(&runtime, json!({"action":"origins","materialId":stream["id"]}))["origins"].clone();
    assert_eq!(origins[0]["originId"], "anki:note:1700000000001");
    assert_eq!(origins[0]["reviews"].as_array().unwrap().iter().map(|r| r["rating"].as_u64().unwrap()).collect::<Vec<_>>(), vec![1, 3]);
    assert_eq!(origins[0]["unmapped"], json!(["Hint"]));
    assert_eq!(origins[0]["kept"], json!(["Hint"]));

    // A newer package updates untouched items; an item edited here and in Anki is a conflict.
    let bank = materials(&runtime, "bank")[0].clone();
    let mut content = bank["content"].clone();
    content["notes"] = json!("edited here");
    let edited: Value = serde_json::from_str(&runtime.execute(&json!({"type":"update_material","command":{"commandId":"edit-bank","id":bank["id"],"expectedRevision":1,"content":content,"excluded":false}}).to_string())).unwrap();
    assert_eq!(edited["type"], "material_written", "{edited}");
    anki_package(&package, 1_700_000_900, "a narrow river");
    let newer = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    let changes = import_all(&runtime, &newer, Value::Null, ENGLISH);
    assert_eq!((changes["created"].as_u64(), changes["updated"].as_u64(), changes["reviews"].as_u64()), (Some(0), Some(1), Some(0)), "{changes}");
    assert!(changes["issues"].as_array().unwrap().iter().any(|i| i["reason"] == "conflict" && i["subject"] == "bank"));
    assert_eq!(materials(&runtime, "stream")[0]["content"]["meaning"], "a narrow river");
    assert_eq!(materials(&runtime, "bank")[0]["content"]["notes"], "edited here");

    // Export as an Anki package and an mLearn archive, then import both into a new profile.
    let apkg = work.path().join("export.apkg");
    let archive = work.path().join("export.zip");
    let exported = exchange(&runtime, json!({"action":"export","path":apkg,"format":"anki_package"}))["exported"].clone();
    assert_eq!(exported, json!({"items":2,"media":1,"reviews":2,"knowledge":0}));
    exchange(&runtime, json!({"action":"export","path":archive,"format":"mlearn_archive"}));
    let second = tempfile::tempdir().unwrap();
    let other = open(second.path());
    let round = exchange(&other, json!({"action":"inspect","path":apkg}))["preview"].clone();
    let tally = import_all(&other, &round, Value::Null, ENGLISH);
    assert_eq!((tally["created"].as_u64(), tally["reviews"].as_u64()), (Some(2), Some(2)), "{tally}");
    let moved = materials(&other, "stream")[0].clone();
    assert_eq!(exchange(&other, json!({"action":"origins","materialId":moved["id"]}))["origins"][0]["originId"], "anki:note:1700000000001");
    let restored = exchange(&other, json!({"action":"inspect","path":archive}))["preview"].clone();
    let linked = import_all(&other, &restored, Value::Null, ENGLISH);
    assert_eq!((linked["created"].as_u64(), linked["reused"].as_u64()), (Some(0), Some(2)), "archive origins link to the same items");
    let third = tempfile::tempdir().unwrap();
    let fresh = open(third.path());
    let restored = exchange(&fresh, json!({"action":"inspect","path":archive}))["preview"].clone();
    import_all(&fresh, &restored, Value::Null, ENGLISH);
    assert_eq!(materials(&fresh, "stream")[0]["id"], stream["id"], "the archive keeps Material identity");
    assert_eq!(materials(&fresh, "bank")[0]["content"]["notes"], "edited here");
}

#[test]
fn groups_larger_than_one_chunk_import_every_item_and_word() {
    for (items, words) in [(101, 0), (250, 0), (250, 500), (50, 200)] {
        // Given a profile copy whose items and words end at different chunk boundaries.
        let source = tempfile::tempdir().unwrap();
        let cards: BTreeMap<String, Value> = (0..items)
            .map(|n| (format!("card-{n:04}"), json!({"content":{"front":format!("phrase {n}"),"back":format!("meaning {n}")},"language":"en"})))
            .collect();
        let tracked: BTreeMap<String, Value> = (0..words)
            .map(|n| (format!("en:{n:04}"), json!({"word":format!("xq{n}"),"language":"en","claim":"known","claimAt":1_733_100_000_000_i64})))
            .collect();
        fs::write(source.path().join("flashcards.json"), json!({"flashcards":cards,"wordKnowledge":tracked}).to_string()).unwrap();
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path());

        // When its one group is imported chunk by chunk.
        let preview = exchange(&runtime, json!({"action":"inspect","path":source.path()}))["preview"].clone();
        let tally = import_all(&runtime, &preview, json!("en"), ENGLISH);

        // Then every item and word is there once, and after a restart a second import finds all of them.
        assert_eq!((tally["created"].as_u64(), tally["knowledgeAdded"].as_u64()), (Some(items), Some(words)), "{items} items, {words} words");
        drop(runtime);
        let runtime = open(profile.path());
        assert_eq!(materials(&runtime, &format!("phrase {}", items - 1)).len(), 1, "the last of {items} items");
        let preview = exchange(&runtime, json!({"action":"inspect","path":source.path()}))["preview"].clone();
        assert_eq!(preview["groups"][0]["imported"], items);
        let again = import_all(&runtime, &preview, json!("en"), ENGLISH);
        assert_eq!((again["reused"].as_u64(), again["knowledgePresent"].as_u64()), (Some(items), Some(words)), "{items} items, {words} words");
    }
}

/// Files whose names promise media this app stores but whose bytes are not.
const UNSUPPORTED: [(&str, &[u8]); 4] =
    [("empty.mp3", b""), ("song.flac", b"fLaC\0\0\0\x22river"), ("wave.gif", b"GIF89a\x01\0\x01\0river"), ("word.aac", b"\xff\xf1\x50\x80river")];

#[test]
fn an_anki_note_with_an_unsupported_file_is_kept_and_the_file_is_reported() {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Vocabulary.apkg");
    let notes = UNSUPPORTED.iter().zip(1..).map(|((name, _), id)| AnkiNote {
        id, guid: format!("guid-{id}"), note_type: "Basic".into(),
        fields: vec![("Front".into(), format!("phrase {id}<img src=\"river.png\">[sound:{name}]")), ("Back".into(), format!("meaning {id}")), ("Hint".into(), String::new())],
        tags: vec![], modified: 1_700_000_500, reviews: vec![],
    }).collect();
    write_package(&package, notes, &[&[("river.png", PNG)], UNSUPPORTED.as_slice()].concat());
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());

    let preview = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    assert_eq!(issue_pairs(&preview["issues"]), UNSUPPORTED.map(|(name, _)| ("missing_media".into(), name.into())));
    let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
    assert_eq!((&tally["created"], &tally["issues"]), (&json!(4), &json!([])));
    for id in 1..=4 {
        let note = materials(&runtime, &format!("phrase {id}"))[0].clone();
        assert_eq!(note["content"]["meaning"], format!("meaning {id}"));
        assert_eq!(note["media"].as_array().unwrap().iter().map(|media| &media["name"]).collect::<Vec<_>>(), ["river.png"]);
    }
}

#[test]
fn identical_files_on_a_note_become_one_attachment() {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Vocabulary.apkg");
    let note = |modified: i64, front: &str| vec![AnkiNote {
        id: 1, guid: "guid-1".into(), note_type: "Basic".into(),
        fields: vec![("Front".into(), front.into()), ("Back".into(), "a stream".into()), ("Hint".into(), String::new())],
        tags: vec![], modified, reviews: vec![],
    }];
    let other = [PNG, b"other"].concat();
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());
    let import = || {
        let preview = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
        assert_eq!(preview["issues"], json!([]));
        let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
        let names: Vec<Value> = materials(&runtime, "river").iter().flat_map(|item| item["media"].as_array().unwrap().clone()).map(|media| media["name"].clone()).collect();
        (tally["created"].clone(), tally["updated"].clone(), tally["issues"].clone(), names)
    };

    write_package(&package, note(100, "river<img src=\"one.png\"><img src=\"two.png\">"), &[("one.png", PNG), ("two.png", PNG)]);
    assert_eq!(import(), (json!(1), json!(0), json!([]), vec![json!("one.png")]));

    // A newer note that repeats a new file adds it once too.
    write_package(&package, note(200, "river<img src=\"one.png\"><img src=\"three.png\"><img src=\"four.png\">"),
        &[("one.png", PNG), ("three.png", &other), ("four.png", &other)]);
    assert_eq!(import(), (json!(0), json!(1), json!([]), vec![json!("one.png"), json!("three.png")]));
}

#[test]
fn a_v2_card_with_unsupported_files_is_kept_and_the_files_are_reported() {
    let source = tempfile::tempdir().unwrap();
    for (directory, name) in [("flashcard-images", "wave.gif"), ("flashcard-audio", "song.flac")] {
        fs::create_dir(source.path().join(directory)).unwrap();
        fs::write(source.path().join(directory).join(name), UNSUPPORTED.iter().find(|(known, _)| *known == name).unwrap().1).unwrap();
    }
    fs::write(source.path().join("flashcards.json"), json!({"flashcards":{"one":{"language":"en","content":{"front":"wave","back":"moving water",
        "imageUrl":"flashcard-image://wave.gif","audioUrl":"flashcard-audio://song.flac"}}}}).to_string()).unwrap();
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());

    let preview = exchange(&runtime, json!({"action":"inspect","path":source.path()}))["preview"].clone();
    assert_eq!(issue_pairs(&preview["issues"]), ["song.flac", "wave.gif"].map(|name| ("missing_media".into(), name.into())));
    let tally = import_all(&runtime, &preview, json!("en"), ENGLISH);
    assert_eq!((&tally["created"], &tally["issues"]), (&json!(1), &json!([])));
    assert_eq!(materials(&runtime, "wave")[0]["content"]["meaning"], "moving water");
}

#[test]
fn hostile_or_unsupported_archives_are_rejected_before_any_write() {
    let work = tempfile::tempdir().unwrap();
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());
    let write = |name: &str, entries: &[(&str, Vec<u8>)]| {
        let path = work.path().join(name);
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (entry, bytes) in entries {
            zip.start_file(*entry, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    };
    let bomb = write("bomb.zip", &[("flashcards.json", vec![b' '; 64 * 1024 * 1024])]);
    assert_eq!(refused(&runtime, json!({"action":"inspect","path":bomb}))["code"], "exchange_rejected");
    let newer = write("new.apkg", &[("collection.anki2", vec![0; 16]), ("collection.anki21b", vec![0; 16])]);
    assert_eq!(refused(&runtime, json!({"action":"inspect","path":newer}))["code"], "exchange_newer_anki");
    let other = write("other.zip", &[("notes.txt", b"hello".to_vec())]);
    assert_eq!(refused(&runtime, json!({"action":"inspect","path":other}))["code"], "exchange_rejected");
    let stale = refused(&runtime, json!({"action":"import","source":"0000","language":null,"packageId":ENGLISH,"offset":0}));
    assert_eq!(stale["code"], "exchange_stale");
    assert!(materials(&runtime, "").is_empty());
}
