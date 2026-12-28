use mlearn_core::ImportedReview;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{catalog::Manifest, BundledPlugin, Runtime, RuntimeExecutor};
use mlearn_storage::anki_collection::{write_anki_collection, AnkiDeckExport, AnkiNote};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::Write, path::Path};
use zip::write::SimpleFileOptions;

const ENGLISH: &str = "org.mlearn.english";
const PNG: &[u8] = include_bytes!("../../../tests/fixtures/exchange/river.png");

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
                .map(|(key, artifact)| {
                    (
                        key.clone(),
                        fs::read(artifacts.join(&artifact.path)).unwrap().into(),
                    )
                })
                .collect::<BTreeMap<_, _>>(),
            manifest,
        })
        .collect();
    RuntimeExecutor::new(Runtime::open(root, CodePolicy::MobileBundled, None, bundled).unwrap())
}

fn exchange(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &runtime.execute(&json!({"type":"exchange","command":command}).to_string()),
    )
    .unwrap();
    assert_eq!(reply["type"], "exchange", "{reply}");
    reply["result"].clone()
}

fn refused(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &runtime.execute(&json!({"type":"exchange","command":command}).to_string()),
    )
    .unwrap();
    assert_eq!(reply["type"], "error", "{reply}");
    reply
}

fn deck_ids(layout: &Value) -> Vec<&Value> {
    let decks = layout["decks"].as_array().unwrap().iter();
    decks.map(|deck| &deck["id"]).collect()
}

/// Says which field is what, for the types of these tests and for the one mLearn writes itself.
fn set_up(runtime: &RuntimeExecutor, source: &Value, package: &str) {
    let found = loop {
        let found = exchange(runtime, json!({"action":"anki_layouts","source":source}));
        if found["layouts"]["read"] == found["layouts"]["total"] {
            break found;
        }
    };
    for layout in found["layouts"]["layouts"].as_array().unwrap() {
        let is_own = layout["fieldNames"][0] == "Phrase";
        let fields = if is_own {
            json!({"word":"Phrase","reading":"Reading","meaning":"Meaning","sound":null,"sentence":"Examples"})
        } else {
            json!({"word":"Front","reading":null,"meaning":"Back","sound":null,"sentence":null})
        };
        let setup = json!({"language":{"packageId":package,"name":"English"},"fields":fields,"leftOut":false});
        let command = json!({"action":"set_up_anki","source":source,"noteType":layout["noteType"],"decks":deck_ids(layout),"setup":setup});
        let after = exchange(runtime, command.clone());
        let after = after["layouts"]["layouts"].as_array().unwrap().clone();
        let mine = after
            .iter()
            .find(|one| one["noteType"] == layout["noteType"] && one["decks"] == layout["decks"]);
        if mine.unwrap()["state"] == "unsure" {
            exchange(runtime, command);
        }
    }
}

fn import_all(runtime: &RuntimeExecutor, preview: &Value, language: Value, package: &str) -> Value {
    let is_anki = preview["format"] == "anki";
    if is_anki {
        set_up(runtime, &preview["source"], package);
    }
    let (mut offset, mut totals) = (
        0,
        json!({"created":0,"reused":0,"updated":0,"reviews":0,"issues":[]}),
    );
    loop {
        let command = if is_anki {
            json!({"action":"import_anki","source":preview["source"],"offset":offset})
        } else {
            json!({"action":"import","source":preview["source"],"language":language,"packageId":package,"offset":offset})
        };
        let progress = exchange(runtime, command)["progress"].clone();
        for key in ["created", "reused", "updated", "reviews"] {
            totals[key] =
                json!(totals[key].as_u64().unwrap() + progress["tally"][key].as_u64().unwrap());
        }
        totals["issues"].as_array_mut().unwrap().extend(
            progress["tally"]["issues"]
                .as_array()
                .unwrap()
                .iter()
                .cloned(),
        );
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

fn issue_pairs(issues: &Value) -> Vec<(String, String)> {
    issues
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["reason"].as_str().unwrap().into(),
                i["subject"].as_str().unwrap().into(),
            )
        })
        .collect()
}

fn anki_package(path: &Path, modified: i64, meaning: &str) {
    let review = |id: i64, rating: u8| {
        (
            id,
            ImportedReview {
                answered_at_ms: id,
                rating,
                interval_days: 3,
                duration_ms: 4000,
                card: None,
                front: None,
            },
        )
    };
    write_package(
        path,
        vec![
            AnkiNote {
                id: 1_700_000_000_001,
                guid: "Gx1&river".into(),
                note_type: "Basic".into(),
                fields: vec![
                    ("Front".into(), "stream<img src=\"river.png\">".into()),
                    ("Back".into(), meaning.into()),
                    ("Hint".into(), "water".into()),
                ],
                tags: vec!["nature".into()],
                modified,
                reviews: vec![review(1_700_000_100_000, 3), review(1_700_000_200_000, 1)],
            },
            AnkiNote {
                id: 1_700_000_000_002,
                guid: "Gx2&bank".into(),
                note_type: "Basic".into(),
                fields: vec![
                    ("Front".into(), "<b>bank</b>".into()),
                    ("Back".into(), "the side of a river".into()),
                    ("Hint".into(), String::new()),
                ],
                tags: vec![],
                modified,
                reviews: vec![],
            },
        ],
        &[("river.png", PNG)],
    );
}

fn write_package(path: &Path, notes: Vec<AnkiNote>, media: &[(&str, &[u8])]) {
    write_cards(path, "{{Front}}", notes, media);
}

/// `front` is the template of what each card shows first.
fn write_cards(path: &Path, front: &str, notes: Vec<AnkiNote>, media: &[(&str, &[u8])]) {
    let staging = tempfile::tempdir().unwrap();
    let collection = staging.path().join("collection.anki2");
    write_anki_collection(
        &collection,
        &AnkiDeckExport {
            deck: "Vocabulary".into(),
            note_type: "Basic".into(),
            field_names: vec!["Front".into(), "Back".into(), "Hint".into()],
            notes,
        },
        1_733_000_000_000,
    )
    .unwrap();
    let db = rusqlite::Connection::open(&collection).unwrap();
    let models: String = db
        .query_row("SELECT models FROM col", [], |r| r.get(0))
        .unwrap();
    let mut models: Value = serde_json::from_str(&models).unwrap();
    for model in models.as_object_mut().unwrap().values_mut() {
        model["tmpls"][0]["qfmt"] = json!(front);
    }
    db.execute("UPDATE col SET models=?1", [models.to_string()])
        .unwrap();
    drop(db);
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    zip.start_file("collection.anki2", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&fs::read(&collection).unwrap()).unwrap();
    zip.start_file("media", SimpleFileOptions::default())
        .unwrap();
    let names: BTreeMap<String, &str> = media
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (index.to_string(), *name))
        .collect();
    zip.write_all(json!(names).to_string().as_bytes()).unwrap();
    for (index, (_, bytes)) in media.iter().enumerate() {
        zip.start_file(index.to_string(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

/// Imports one card with one past review, and says what then stands about reading and hearing it.
fn after_one_review(front: &str, rating: u8) -> [String; 2] {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Cards.apkg");
    let at = 1_700_000_100_000;
    let review = ImportedReview {
        answered_at_ms: at,
        rating,
        interval_days: 30,
        duration_ms: 2_100,
        card: None,
        front: None,
    };
    let note = AnkiNote {
        id: 1_700_000_000_004,
        guid: "Gx4".into(),
        note_type: "Basic".into(),
        fields: vec![
            // No word of the dictionary, so its links are those of its own card.
            ("Front".into(), "the small brook".into()),
            ("Back".into(), "a small stream".into()),
            ("Hint".into(), "[sound:brook.mp3]".into()),
        ],
        tags: vec![],
        modified: 1_700_000_500,
        reviews: vec![(at, review)],
    };
    write_cards(&package, front, vec![note], &[]);
    let runtime = open(work.path().join("profile").as_path());
    let preview = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
    assert_eq!(tally["reviews"], 1, "{front}: {tally}");
    let again = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    let again = import_all(&runtime, &again, Value::Null, ENGLISH);
    assert_eq!(again["reviews"], 0, "{front}: {again}");
    let card = materials(&runtime, "the small brook")[0]["id"].clone();
    let origins = json!({"action": "origins", "materialId": card});
    let kept = &exchange(&runtime, origins)["origins"][0]["reviews"][0];
    assert_eq!(kept["rating"], rating);
    assert_eq!(
        (&kept["intervalDays"], &kept["durationMs"]),
        (&json!(30), &json!(2_100))
    );
    ["written", "heard"].map(|kind| {
        let link = format!("en:own/{}/{kind}>sense", card.as_str().unwrap());
        let request = json!({"type": "evidence", "query": {"link": link, "after": null}});
        let reply: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
        reply["page"]["state"].as_str().unwrap().to_owned()
    })
}

#[test]
fn a_copied_review_counts_for_what_the_front_of_its_card_really_showed() {
    let (known, unknown, open) = ("inferred_known", "inferred_unknown", "untracked");
    for (front, rating, expected) in [
        ("{{Front}}", 3, [known, open]),
        ("{{Front}}", 1, [unknown, open]),
        // "Hard" is a near miss.
        ("{{Front}}", 2, [open, open]),
        ("{{Hint}}", 3, [open, known]),
        // One of the two was enough, and nobody knows which.
        ("{{Front}} {{Hint}}", 3, [open, open]),
        // The answer was there.
        ("{{Front}}<br>{{Back}}", 3, [open, open]),
        ("{{cloze:Front}}", 3, [open, open]),
        // The word stood in a sentence, so nobody knows whether it was read or heard.
        ("They crossed the {{Front}}. {{Hint}}", 3, [open, open]),
        // What the template writes on every card is no part of the note.
        ("Listen: {{Hint}}", 3, [open, known]),
    ] {
        assert_eq!(
            after_one_review(front, rating),
            expected,
            "{front} rated {rating}"
        );
    }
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
    assert_eq!(
        (
            preview["format"].as_str(),
            preview["reviews"].as_u64(),
            preview["media"].as_u64()
        ),
        (Some("anki"), Some(2), Some(1))
    );
    let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
    assert_eq!(
        (tally["created"].as_u64(), tally["reviews"].as_u64()),
        (Some(2), Some(2)),
        "{tally}"
    );
    let stream = materials(&runtime, "stream")[0].clone();
    assert_eq!(
        (
            stream["content"]["meaning"].as_str(),
            stream["media"].as_array().unwrap().len()
        ),
        (Some("a small river"), 1)
    );
    let origins = exchange(
        &runtime,
        json!({"action":"origins","materialId":stream["id"]}),
    )["origins"]
        .clone();
    assert_eq!(origins[0]["originId"], "anki:note:1700000000001");
    assert_eq!(
        origins[0]["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["rating"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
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
    assert_eq!(
        (
            changes["created"].as_u64(),
            changes["updated"].as_u64(),
            changes["reviews"].as_u64()
        ),
        (Some(0), Some(1), Some(0)),
        "{changes}"
    );
    assert!(changes["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["reason"] == "conflict" && i["subject"] == "bank"));
    assert_eq!(
        materials(&runtime, "stream")[0]["content"]["meaning"],
        "a narrow river"
    );
    assert_eq!(
        materials(&runtime, "bank")[0]["content"]["notes"],
        "edited here"
    );

    // Export as an Anki package and an mLearn archive, then import both into a new profile.
    let apkg = work.path().join("export.apkg");
    let archive = work.path().join("export.zip");
    let exported = exchange(
        &runtime,
        json!({"action":"export","path":apkg,"format":"anki_package"}),
    )["exported"]
        .clone();
    assert_eq!(exported, json!({"items":2,"media":1,"reviews":2}));
    exchange(
        &runtime,
        json!({"action":"export","path":archive,"format":"mlearn_archive"}),
    );
    let second = tempfile::tempdir().unwrap();
    let other = open(second.path());
    let round = exchange(&other, json!({"action":"inspect","path":apkg}))["preview"].clone();
    let tally = import_all(&other, &round, Value::Null, ENGLISH);
    assert_eq!(
        (tally["created"].as_u64(), tally["reviews"].as_u64()),
        (Some(2), Some(2)),
        "{tally}"
    );
    let moved = materials(&other, "stream")[0].clone();
    assert_eq!(
        exchange(&other, json!({"action":"origins","materialId":moved["id"]}))["origins"][0]
            ["originId"],
        "anki:note:1700000000001"
    );
    let restored = exchange(&other, json!({"action":"inspect","path":archive}))["preview"].clone();
    let linked = import_all(&other, &restored, Value::Null, ENGLISH);
    assert_eq!(
        (linked["created"].as_u64(), linked["reused"].as_u64()),
        (Some(0), Some(2)),
        "archive origins link to the same items"
    );
    let third = tempfile::tempdir().unwrap();
    let fresh = open(third.path());
    let restored = exchange(&fresh, json!({"action":"inspect","path":archive}))["preview"].clone();
    import_all(&fresh, &restored, Value::Null, ENGLISH);
    assert_eq!(
        materials(&fresh, "stream")[0]["id"],
        stream["id"],
        "the archive keeps Material identity"
    );
    assert_eq!(
        materials(&fresh, "bank")[0]["content"]["notes"],
        "edited here"
    );
}

/// Files whose names promise media this app stores but whose bytes are not.
const UNSUPPORTED: [(&str, &[u8]); 4] = [
    ("empty.mp3", b""),
    ("song.flac", b"fLaC\0\0\0\x22river"),
    ("wave.gif", b"GIF89a\x01\0\x01\0river"),
    ("word.aac", b"\xff\xf1\x50\x80river"),
];

#[test]
fn an_anki_note_with_an_unsupported_file_is_kept_and_the_file_is_reported() {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Vocabulary.apkg");
    let notes = UNSUPPORTED
        .iter()
        .zip(1..)
        .map(|((name, _), id)| AnkiNote {
            id,
            guid: format!("guid-{id}"),
            note_type: "Basic".into(),
            fields: vec![
                (
                    "Front".into(),
                    format!("phrase {id}<img src=\"river.png\">[sound:{name}]"),
                ),
                ("Back".into(), format!("meaning {id}")),
                ("Hint".into(), String::new()),
            ],
            tags: vec![],
            modified: 1_700_000_500,
            reviews: vec![],
        })
        .collect();
    write_package(
        &package,
        notes,
        &[&[("river.png", PNG)], UNSUPPORTED.as_slice()].concat(),
    );
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());

    let preview = exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
    // What a file holds is known once it is unpacked, which waits until its note is taken in.
    assert_eq!(preview["issues"], json!([]));
    let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
    assert_eq!(tally["created"], 4);
    assert_eq!(
        issue_pairs(&tally["issues"]),
        UNSUPPORTED.map(|(name, _)| ("missing_media".into(), name.into()))
    );
    for id in 1..=4 {
        let note = materials(&runtime, &format!("phrase {id}"))[0].clone();
        assert_eq!(note["content"]["meaning"], format!("meaning {id}"));
        assert_eq!(
            note["media"]
                .as_array()
                .unwrap()
                .iter()
                .map(|media| &media["name"])
                .collect::<Vec<_>>(),
            ["river.png"]
        );
    }
}

#[test]
fn identical_files_on_a_note_become_one_attachment() {
    let work = tempfile::tempdir().unwrap();
    let package = work.path().join("Vocabulary.apkg");
    let note = |modified: i64, front: &str| {
        vec![AnkiNote {
            id: 1,
            guid: "guid-1".into(),
            note_type: "Basic".into(),
            fields: vec![
                ("Front".into(), front.into()),
                ("Back".into(), "a stream".into()),
                ("Hint".into(), String::new()),
            ],
            tags: vec![],
            modified,
            reviews: vec![],
        }]
    };
    let other = [PNG, b"other"].concat();
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path());
    let import = || {
        let preview =
            exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
        assert_eq!(preview["issues"], json!([]));
        let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
        let names: Vec<Value> = materials(&runtime, "river")
            .iter()
            .flat_map(|item| item["media"].as_array().unwrap().clone())
            .map(|media| media["name"].clone())
            .collect();
        (
            tally["created"].clone(),
            tally["updated"].clone(),
            tally["issues"].clone(),
            names,
        )
    };

    write_package(
        &package,
        note(100, "river<img src=\"one.png\"><img src=\"two.png\">"),
        &[("one.png", PNG), ("two.png", PNG)],
    );
    assert_eq!(
        import(),
        (json!(1), json!(0), json!([]), vec![json!("one.png")])
    );

    // A newer note that repeats a new file adds it once too.
    write_package(
        &package,
        note(
            200,
            "river<img src=\"one.png\"><img src=\"three.png\"><img src=\"four.png\">",
        ),
        &[
            ("one.png", PNG),
            ("three.png", &other),
            ("four.png", &other),
        ],
    );
    assert_eq!(
        import(),
        (
            json!(0),
            json!(1),
            json!([]),
            vec![json!("one.png"), json!("three.png")]
        )
    );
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
            zip.start_file(
                *entry,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    };
    let bomb = write(
        "bomb.zip",
        &[("mlearn-exchange.json", vec![b' '; 64 * 1024 * 1024])],
    );
    assert_eq!(
        refused(&runtime, json!({"action":"inspect","path":bomb}))["code"],
        "exchange_rejected"
    );
    let newer = write(
        "new.apkg",
        &[
            ("meta", vec![8, 9]),
            ("collection.anki2", vec![0; 16]),
            ("collection.anki21b", vec![0; 16]),
        ],
    );
    assert_eq!(
        refused(&runtime, json!({"action":"inspect","path":newer}))["code"],
        "exchange_newer_anki"
    );
    let other = write("other.zip", &[("notes.txt", b"hello".to_vec())]);
    assert_eq!(
        refused(&runtime, json!({"action":"inspect","path":other}))["code"],
        "exchange_rejected"
    );
    let stale = refused(
        &runtime,
        json!({"action":"import","source":"0000","language":null,"packageId":ENGLISH,"offset":0}),
    );
    assert_eq!(stale["code"], "exchange_stale");
    assert!(materials(&runtime, "").is_empty());
}

#[test]
fn more_notes_than_one_chunk_are_all_imported_once() {
    for count in [101_i64, 250] {
        let work = tempfile::tempdir().unwrap();
        let package = work.path().join("Many.apkg");
        let note = |n: i64| AnkiNote {
            id: 1_700_000_000_000 + n,
            guid: format!("many-{n}"),
            note_type: "Basic".into(),
            fields: vec![
                ("Front".into(), format!("phrase {n}")),
                ("Back".into(), format!("meaning {n}")),
            ],
            tags: vec![],
            modified: 1_700_000_500,
            reviews: vec![],
        };
        write_package(&package, (0..count).map(note).collect(), &[]);
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path());
        let preview =
            exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
        let tally = import_all(&runtime, &preview, Value::Null, ENGLISH);
        assert_eq!(tally["created"], count, "{tally}");
        drop(runtime);

        let runtime = open(profile.path());
        assert_eq!(
            materials(&runtime, &format!("phrase {}", count - 1)).len(),
            1
        );
        let preview =
            exchange(&runtime, json!({"action":"inspect","path":package}))["preview"].clone();
        let again = import_all(&runtime, &preview, Value::Null, ENGLISH);
        assert_eq!(
            (&again["created"], &again["reused"]),
            (&json!(0), &json!(count))
        );
    }
}

#[test]
fn a_folder_is_not_an_export() {
    let (folder, profile) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let runtime = open(profile.path());
    let answer = refused(&runtime, json!({"action":"inspect","path":folder.path()}));
    assert_eq!(answer["code"], "exchange_rejected");
}
