#[path = "support/words.rs"]
mod words;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPackage, Runtime, catalog::Manifest};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn open(root: &Path) -> Runtime {
    open_packages(root, &["org.mlearn.english"])
}
fn open_packages(root: &Path, packages: &[&str]) -> Runtime {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let bundled = manifests
        .into_iter()
        .filter(|manifest| packages.contains(&manifest.id.as_str()))
        .map(|manifest| BundledPackage {
            code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
            assets: manifest
                .assets
                .iter()
                .map(|(key, artifact)| {
                    (
                        key.clone(),
                        std::fs::read(artifacts.join(&artifact.path))
                            .unwrap()
                            .into(),
                    )
                })
                .collect::<BTreeMap<_, _>>(),
            manifest,
        })
        .collect();
    Runtime::open(root, CodePolicy::MobileBundled, None, bundled).unwrap()
}
fn call(runtime: &mut Runtime, request: Value) -> Value {
    let response: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
    assert_ne!(response["type"], "error", "{request}: {response}");
    response
}
fn fixture(extension: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tests/fixtures/reader/journey.{extension}"))
}

#[test]
fn a_file_without_a_word_is_refused_and_never_becomes_a_source() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    for (name, bytes) in [("Empty.txt", ""), ("Blank.txt", " \n\n\t\n")] {
        let path = directory.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let request = json!({"type":"open_document","path":path,"packageId":"org.mlearn.english"});
        let reply: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
        assert_eq!(
            reply["failure"],
            json!({"kind":"refused","why":"empty"}),
            "{name}: {reply}"
        );
    }
    let sources = call(&mut runtime, json!({"type":"recent_documents"}));
    assert_eq!(sources["sources"], json!([]), "{sources}");
}

#[test]
fn native_source_search_returns_the_exact_original_span_without_material_or_provider_admission() {
    // Given: real imported bytes, including text the selected analyzer cannot interpret.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    let imported = call(
        &mut runtime,
        json!({ "type": "open_document", "path": fixture("txt"), "packageId": "org.mlearn.english" }),
    );
    let source = &imported["window"]["source"];

    // When: native literal search returns a span and the shared source owner opens it.
    let found = call(
        &mut runtime,
        json!({ "type": "search_document", "query": {
            "sourceId": source["id"], "contentRevision": source["contentRevision"],
            "parserRevision": source["parserRevision"], "scope": "text", "text": "東京", "after": null,
        } }),
    );
    assert_eq!(found["type"], "document_search");
    let hits = found["page"]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["position"]["offset"], 5);
    let anchor = hits[0]["anchor"].clone();
    let returned = call(
        &mut runtime,
        json!({ "type": "return_source_anchor", "anchor": anchor }),
    );

    // Then: navigation binds the actual parser/block/UTF-8 position, without authored state.
    assert_eq!(returned["type"], "document_material_source");
    assert_eq!(returned["anchor"], anchor);
    assert_eq!(
        returned["window"]["source"]["position"],
        hits[0]["position"]
    );
    let materials = call(
        &mut runtime,
        json!({ "type": "materials", "query": {
            "query": "", "sourceId": null, "after": null, "includeExcluded": true,
        } }),
    );
    assert_eq!(materials["page"]["items"], json!([]));
    let mut fabricated = anchor;
    fabricated["text"] = json!("Not the original source passage");
    let refused: Value = serde_json::from_str(
        &runtime
            .execute(&json!({ "type": "return_source_anchor", "anchor": fabricated }).to_string()),
    )
    .unwrap();
    assert_eq!(refused["type"], "error");
}

#[test]
fn document_analysis_isolates_the_visible_passage_from_unsupported_neighboring_text() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    let document = call(
        &mut runtime,
        json!({
            "type":"open_document", "path":fixture("txt"), "packageId":"org.mlearn.english",
        }),
    );
    let source = &document["window"]["source"];
    let analyzed = call(
        &mut runtime,
        json!({
            "type":"analyze_document","sourceId":source["id"],"position":{
                "parserRevision":source["parserRevision"],"resource":"text","blockId":"byte:0","offset":0,
            },
        }),
    );
    let blocks = analyzed["batch"]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["text"], "A small journey");
    assert!(
        blocks[0]["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .any(|token| token["content"]["kind"] == "word")
    );
    let unsupported: Value = serde_json::from_str(&runtime.execute(&json!({
        "type":"analyze_document","sourceId":source["id"],"position":{
            "parserRevision":source["parserRevision"],"resource":"text","blockId":"byte:17","offset":0,
        },
    }).to_string())).unwrap();
    assert_eq!(unsupported["type"], "error");
}

#[test]
fn interrupted_journal_creation_does_not_prevent_profile_reopening() {
    let directory = tempfile::tempdir().unwrap();
    drop(open(directory.path()));
    for (name, bytes) in [
        ("empty", ""),
        ("partial", "{\"version\":1,"),
        ("pending", "{\"version\":"),
    ] {
        let staging = directory
            .path()
            .join("document-staging")
            .join(format!("import-{name}"));
        std::fs::create_dir_all(&staging).unwrap();
        let filename = if name == "pending" {
            "journal.pending"
        } else {
            "journal.json"
        };
        std::fs::write(staging.join(filename), bytes).unwrap();
    }
    let mut runtime = open(directory.path());
    assert_eq!(
        std::fs::read_dir(directory.path().join("document-staging"))
            .unwrap()
            .count(),
        0
    );
    let imported = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("txt"),"packageId":"org.mlearn.english",
        }),
    );
    assert_eq!(imported["window"]["source"]["totalBlocks"], 7);
}

#[test]
fn reopening_identical_bytes_applies_the_requested_language_without_resetting_progress() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path());
    let imported = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("txt"),"packageId":"org.mlearn.english",
        }),
    );
    let source = &imported["window"]["source"];
    let position = json!({"parserRevision":source["parserRevision"],"resource":"text","blockId":"byte:138","offset":4});
    call(
        &mut runtime,
        json!({"type":"checkpoint_document","checkpoint":{
            "sourceId":source["id"],"contentRevision":source["contentRevision"],"position":position,"appearance":source["appearance"],
        }}),
    );
    drop(runtime);
    {
        let mut store =
            mlearn_storage::ProfileStore::open(&directory.path().join("profile.sqlite3")).unwrap();
        store
            .set_document_language(
                source["id"].as_str().unwrap(),
                "previously-selected-package",
                "old",
            )
            .unwrap();
    }
    let mut runtime = open(directory.path());
    let reopened = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("txt"),"packageId":"org.mlearn.english",
        }),
    );
    assert_eq!(reopened["window"]["source"]["id"], source["id"]);
    assert_eq!(
        reopened["window"]["source"]["packageId"],
        "org.mlearn.english"
    );
    assert_eq!(reopened["window"]["source"]["position"], position);
    assert_eq!(
        reopened["window"]["source"]["appearance"],
        source["appearance"]
    );
}

#[test]
fn an_imported_epub_is_titled_by_its_package_not_its_file_name() {
    let directory = tempfile::tempdir().unwrap();
    let renamed = directory.path().join("renamed-book.epub");
    std::fs::copy(fixture("epub"), &renamed).unwrap();
    let mut runtime = open(directory.path());
    let imported = call(
        &mut runtime,
        json!({"type":"open_document","path":renamed,"packageId":"org.mlearn.english"}),
    );
    assert_eq!(imported["window"]["source"]["title"], "A small journey");
}

#[test]
fn imported_epub_retains_authored_ruby_images_flow_and_exact_progress_after_profile_relocation() {
    let directory = tempfile::tempdir().unwrap();
    let original = directory.path().join("selected.epub");
    std::fs::copy(fixture("epub"), &original).unwrap();
    let profile = directory.path().join("profile");
    let mut runtime = open(&profile);
    let document = call(
        &mut runtime,
        json!({
            "type":"open_document", "path":original, "packageId":"org.mlearn.english",
        }),
    );
    let source = document["window"]["source"].clone();
    assert_ne!(source["documentPath"], original.to_string_lossy().as_ref());
    let blocks = document["window"]["blocks"].as_array().unwrap();
    let seed = blocks.iter().find(|block| block["id"] == "seed").unwrap();
    assert_eq!(seed["text"], "🌱 東京へ歩く。");
    assert_eq!(
        seed["readings"],
        json!([{"start":5,"end":11,"text":"とうきょう"}])
    );
    assert_eq!(seed["writingMode"], "vertical-rl");
    let position = json!({
        "parserRevision":source["parserRevision"],
        "resource":"EPUB/return.xhtml","blockId":"bridge-two","offset":4,
    });
    let appearance = json!({
        "writingMode":"horizontal","font":"serif","fontSize":30,
        "lineHeight":1.8,"letterSpacing":0.5,
    });
    call(
        &mut runtime,
        json!({"type":"checkpoint_document","checkpoint":{
            "sourceId":source["id"],"contentRevision":source["contentRevision"],
            "position":position,"appearance":appearance,
        }}),
    );
    let image_window = call(
        &mut runtime,
        json!({
            "type":"document_window","sourceId":source["id"],"position":{
                "parserRevision":source["parserRevision"],
                "resource":"EPUB/return.xhtml","blockId":"bridge-one","offset":0,
            },
        }),
    );
    let image = image_window["window"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|block| block["image"]["resourceId"].as_str())
        .unwrap();
    let resource = call(
        &mut runtime,
        json!({
            "type":"document_resource","sourceId":source["id"],"resourceId":image,
        }),
    );
    let image_bytes = std::fs::read(resource["location"]["path"].as_str().unwrap()).unwrap();
    assert!(!image_bytes.is_empty());
    assert!(
        resource["location"]["mimeType"]
            .as_str()
            .unwrap()
            .starts_with("image/")
    );
    drop(runtime);
    std::fs::remove_file(original).unwrap();
    let relocated = directory.path().join("relocated");
    std::fs::rename(&profile, &relocated).unwrap();
    let mut runtime = open(&relocated);

    let resumed = call(
        &mut runtime,
        json!({"type":"resume_document","sourceId":source["id"]}),
    );

    assert_eq!(resumed["window"]["source"]["position"], position);
    assert_eq!(resumed["window"]["source"]["appearance"], appearance);
    assert_eq!(resumed["window"]["blocks"][0]["id"], "bridge-two");
    assert_eq!(
        resumed["window"]["blocks"][0]["writingMode"],
        "horizontal-tb"
    );
    let resource = call(
        &mut runtime,
        json!({
            "type":"document_resource","sourceId":source["id"],"resourceId":image,
        }),
    );
    assert_eq!(
        std::fs::read(resource["location"]["path"].as_str().unwrap()).unwrap(),
        image_bytes
    );
    let duplicate = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("epub"),"packageId":"org.mlearn.english",
        }),
    );
    assert_eq!(duplicate["window"]["source"]["position"], position);
    assert_eq!(duplicate["window"]["source"]["appearance"], appearance);
}

#[test]
fn restart_reclaims_uncommitted_document_files_but_preserves_registered_imports() {
    let directory = tempfile::tempdir().unwrap();
    let selected = directory.path().join("reader.txt");
    std::fs::write(&selected, "Children walked home.").unwrap();
    let mut runtime = open(directory.path());
    let opened = call(
        &mut runtime,
        json!({
            "type":"open_document","path":selected,"packageId":"org.mlearn.english",
        }),
    );
    let saved = &opened["window"]["source"];
    let staging = directory.path().join("document-staging");
    let committed = staging.join("import-committed");
    std::fs::create_dir_all(&committed).unwrap();
    std::fs::write(
        committed.join("journal.json"),
        serde_json::to_vec(&json!({
            "version":1,"source_id":saved["id"],"revision":saved["contentRevision"],
            "format":"text","images":[],
        }))
        .unwrap(),
    )
    .unwrap();
    let orphan_id = format!("document-{}", "a".repeat(64));
    let orphan_revision = "b".repeat(64);
    let orphan = directory
        .path()
        .join("documents")
        .join(format!("{orphan_revision}.{orphan_id}.txt"));
    std::fs::write(&orphan, "Partial publication without a source row").unwrap();
    let abandoned = staging.join("import-uncommitted");
    std::fs::create_dir_all(&abandoned).unwrap();
    std::fs::write(
        abandoned.join("journal.json"),
        serde_json::to_vec(&json!({
            "version":1,"source_id":orphan_id,"revision":orphan_revision,
            "format":"text","images":[],
        }))
        .unwrap(),
    )
    .unwrap();
    drop(runtime);

    let mut runtime = open(directory.path());

    assert!(!orphan.exists());
    assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
    let resumed = call(
        &mut runtime,
        json!({"type":"resume_document","sourceId":saved["id"]}),
    );
    assert_eq!(
        resumed["window"]["blocks"][0]["text"],
        "Children walked home."
    );
    assert!(Path::new(saved["documentPath"].as_str().unwrap()).is_file());
}

#[test]
fn pdf_import_preserves_original_blank_page_identity_without_fabricated_text_or_ocr() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path());
    let document = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("pdf"),"packageId":"org.mlearn.english",
        }),
    );
    let source = &document["window"]["source"];
    assert_eq!(source["totalPages"], 3);
    let blocks = document["window"]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0]["page"], 0);
    assert!(blocks[0]["text"].as_str().unwrap().contains("small bridge"));
    assert_eq!(blocks[1]["page"], 1);
    assert_eq!(blocks[1]["text"], "");
    assert_eq!(blocks[1]["image"], Value::Null);
    assert_eq!(blocks[2]["page"], 2);
    assert!(
        blocks[2]["text"]
            .as_str()
            .unwrap()
            .contains("Turn the page.")
    );
    let analysis = call(
        &mut runtime,
        json!({
            "type":"analyze_document","sourceId":source["id"],"position":null,
        }),
    );
    assert_eq!(analysis["batch"]["blocks"].as_array().unwrap().len(), 1);
    assert_eq!(analysis["batch"]["blocks"][0]["blockId"], "pdf-page:0");
    let later = call(
        &mut runtime,
        json!({
            "type":"analyze_document","sourceId":source["id"],"position":{
                "parserRevision":source["parserRevision"],"resource":blocks[2]["resource"],"blockId":"pdf-page:2","offset":0,
            },
        }),
    );
    assert_eq!(later["batch"]["blocks"].as_array().unwrap().len(), 1);
    assert_eq!(later["batch"]["blocks"][0]["blockId"], "pdf-page:2");
}

#[test]
fn document_capture_returns_the_original_duplicate_passage_and_rejects_changed_original_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path());
    let opened = call(
        &mut runtime,
        json!({
            "type":"open_document","path":fixture("epub"),"packageId":"org.mlearn.english",
        }),
    );
    let source = &opened["window"]["source"];
    let anchor = json!({
        "sourceId":source["id"],"contentRevision":source["contentRevision"],
        "packageId":source["packageId"],"packageVersion":source["packageVersion"],
        "text":"The small bridge is quiet.",
        "locator":{"kind":"document","parserRevision":source["parserRevision"],
            "resource":"EPUB/return.xhtml","blockId":"bridge-two","contextStart":0,
            "selectionStart":4,"selectionEnd":16},
    });
    let written = call(
        &mut runtime,
        json!({
            "type":"create_material","command":{"commandId":"capture-bridge","distinct":false,
                "content":{"packageId":"org.mlearn.english","itemId":null,"packageRevision":null,
                    "sense":null,"phrase":"small bridge","sound":"","meaning":"a short bridge","context":"",
                    "notes":"","examples":[],"attachments":[],"source":anchor}},
        }),
    );
    let id = &written["outcome"]["material"]["id"];

    let returned = call(
        &mut runtime,
        json!({"type":"return_material_source","id":id}),
    );

    assert_eq!(returned["type"], "document_material_source");
    assert_eq!(returned["anchor"], anchor);
    assert_eq!(returned["window"]["blocks"][0]["id"], "bridge-two");
    assert_eq!(returned["window"]["source"]["position"]["offset"], 4);
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start-document-review","sessionId":"document-review",
            "mode":{"kind":"finite","limit":1}
        }}}),
    );
    let session = &started["commit"]["session"];
    let encounter = &session["encounter"];
    assert_eq!(encounter["materialId"], *id);
    assert_eq!(encounter["source"], anchor);
    call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"scaffold","mutation":{
            "commandId":"document-source-scaffolds","sessionId":session["id"],
            "expectedRevision":session["revision"]
        },"encounterId":encounter["id"],"scaffold":"source"}}),
    );
    let review_return = call(
        &mut runtime,
        json!({"type":"return_review_source","sessionId":session["id"],
            "encounterId":encounter["id"]}),
    );
    assert_eq!(review_return["type"], "document_material_source");
    assert_eq!(review_return["anchor"], anchor);
    assert_eq!(review_return["window"]["blocks"][0]["id"], "bridge-two");
    assert_eq!(review_return["window"]["source"]["position"]["offset"], 4);
    std::fs::write(
        returned["window"]["source"]["documentPath"]
            .as_str()
            .unwrap(),
        b"changed",
    )
    .unwrap();
    let rejected: Value = serde_json::from_str(
        &runtime.execute(&json!({"type":"return_material_source","id":id}).to_string()),
    )
    .unwrap();
    assert_eq!(rejected["type"], "error");
    let preserved = call(&mut runtime, json!({"type":"material","id":id}));
    assert_eq!(preserved["material"]["content"]["source"], anchor);
}

fn image_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tests/fixtures/ocr/vision/{name}.png"))
}

// The nondeterministic native provider is mocked only at its real wire boundary.
// These observations exercise Rust ownership; they do not claim OCR recognition.
fn ocr_result(id: &str) -> Value {
    json!({
        "requestId":id,
        "provider":{"id":"fixture-provider","label":"Test boundary","revision":"1","availability":"ready",
            "languages":["en"],"scripts":["Latn"],"languageProvenance":"deterministic test fixture"},
        "width":720,"height":300,"crop":null,
        "regions":[
            {"id":"0","text":"Children walked home.",
                "quad":{"topLeft":{"x":0.1,"y":0.1},"topRight":{"x":0.5,"y":0.11},
                    "bottomRight":{"x":0.5,"y":0.2},"bottomLeft":{"x":0.1,"y":0.2}},
                "candidates":[{"text":"Children walked home.","confidence":null}],
                "language":null,"orientation":null,"readingOf":null},
            {"id":"1","text":"A😀 bridge",
                "quad":{"topLeft":{"x":0.7,"y":0.4},"topRight":{"x":0.9,"y":0.4},
                    "bottomRight":{"x":0.9,"y":0.6},"bottomLeft":{"x":0.7,"y":0.6}},
                "candidates":[],"language":null,"orientation":null,"readingOf":null},
        ]
    })
}

fn ocr_request(source: &Value, id: &str) -> Value {
    json!({"requestId":id,"sourceId":source["id"],"contentRevision":source["contentRevision"],
        "resourceId":"image-0","providerId":"fixture-provider","recognitionLanguages":["en"],"crop":null})
}

#[test]
fn image_collection_ocr_uses_shared_analysis_and_frozen_capture_review_return_after_correction() {
    // Given a real source-owned imported raster and actual installed language package.
    let directory = tempfile::tempdir().unwrap();
    let profile = directory.path().join("profile");
    let mut runtime = open(&profile);
    let imported = call(
        &mut runtime,
        json!({
            "type":"import_image_collection","paths":[image_fixture("horizontal-mixed"),image_fixture("no-text")],
            "title":"Two source pages","packageId":"org.mlearn.english",
        }),
    );
    let source = imported["window"]["source"].clone();
    assert_eq!(source["format"], "images");
    assert_eq!(source["totalPages"], 2);
    let request = ocr_request(&source, "recognize");
    assert_eq!(
        call(
            &mut runtime,
            json!({"type":"ocr_recovery","request":request})
        )["recovery"]["state"],
        "unknown"
    );
    let plan = call(&mut runtime, json!({"type":"plan_ocr","request":request}));
    assert_eq!(plan["plan"]["pageIndex"], Value::Null);
    assert!(Path::new(plan["plan"]["path"].as_str().unwrap()).starts_with(&profile));
    assert_eq!(
        call(
            &mut runtime,
            json!({"type":"ocr_recovery","request":request})
        )["recovery"]["state"],
        "pending"
    );
    let output = ocr_result("recognize");
    let recognized = call(&mut runtime, json!({"type":"complete_ocr","result":output}));
    let page = recognized["page"].clone();
    let analyzed = call(
        &mut runtime,
        json!({
            "type":"analyze_ocr","sourceId":source["id"],"resourceId":"image-0","ocrRevision":1,"regionIds":["0"],
        }),
    );
    assert_eq!(
        analyzed["batch"]["regions"][0]["text"],
        "Children walked home."
    );
    let word = words::first(&analyzed["batch"]["regions"][0]["tokens"][0]);
    call(
        &mut runtime,
        words::tap("ocr", "org.mlearn.english", &word, "unknown"),
    );
    let refreshed = call(
        &mut runtime,
        json!({
            "type":"analyze_ocr","sourceId":source["id"],"resourceId":"image-0","ocrRevision":1,"regionIds":["0"],
        }),
    );
    assert_eq!(refreshed["batch"]["regions"], analyzed["batch"]["regions"]);
    assert_eq!(words::shown(&refreshed["batch"], &word), "unknown");
    let anchor = json!({
        "sourceId":source["id"],"contentRevision":source["contentRevision"],
        "packageId":source["packageId"],"packageVersion":source["packageVersion"],"text":"A😀 bridge",
        "locator":{"kind":"image","resourceId":"image-0","pageIndex":0,"ocrRevision":1,"regionId":"1",
            "contextStart":0,"selectionStart":6,"selectionEnd":12},
    });
    for (index, locator) in [
        json!({"kind":"image","resourceId":"image-0","pageIndex":0,"ocrRevision":1,"regionId":"1",
            "contextStart":0,"selectionStart":2,"selectionEnd":5}),
        json!({"kind":"image","resourceId":"image-0","pageIndex":0,"ocrRevision":999,"regionId":"1",
            "contextStart":0,"selectionStart":6,"selectionEnd":12}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut invalid = anchor.clone();
        invalid["locator"] = locator;
        let rejected:Value = serde_json::from_str(&runtime.execute(&json!({
            "type":"create_material","command":{"commandId":format!("invalid-image-selection-{index}"),"distinct":false,
                "content":{"packageId":"org.mlearn.english","itemId":null,"packageRevision":null,"sense":null,
                    "phrase":"bridge","sound":"","meaning":"a crossing","context":"","notes":"","examples":[],"attachments":[],"source":invalid}},
        }).to_string())).unwrap();
        assert_eq!(rejected["type"], "error");
    }
    let written = call(
        &mut runtime,
        json!({
            "type":"create_material","command":{"commandId":"capture-image","distinct":false,"content":{
                "packageId":"org.mlearn.english","itemId":null,"packageRevision":null,"sense":null,
                "phrase":"bridge","sound":"","meaning":"a crossing","context":"","notes":"","examples":[],"attachments":[],"source":anchor}},
        }),
    );
    let id = written["outcome"]["material"]["id"].clone();
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start-image-review","sessionId":"image-review","mode":{"kind":"finite","limit":1},
        }}}),
    );
    let session = started["commit"]["session"].clone();
    assert_eq!(session["encounter"]["source"], anchor);
    let mut correction = page["regions"][1].clone();
    correction["text"] = json!("Different corrected text");
    call(
        &mut runtime,
        json!({"type":"correct_ocr","correction":{
            "commandId":"correct-image","sourceId":source["id"],"contentRevision":source["contentRevision"],
            "resourceId":"image-0","expectedRevision":1,"region":correction,
        }}),
    );
    drop(runtime);
    // When Material and the exact Review encounter resume after correction/restart.
    let mut runtime = open(&profile);
    let current = call(
        &mut runtime,
        json!({"type":"read_ocr","sourceId":source["id"],"resourceId":"image-0","ocrRevision":null}),
    );
    assert_eq!(current["page"]["ocrRevision"], 2);
    assert_eq!(
        call(
            &mut runtime,
            json!({"type":"ocr_recovery","request":request})
        )["recovery"],
        json!({"state":"completed","page":page})
    );
    let returned = call(
        &mut runtime,
        json!({"type":"return_material_source","id":id}),
    );
    assert_eq!(returned["type"], "image_material_source");
    assert_eq!(returned["anchor"], anchor);
    assert_eq!(returned["page"], page);
    let frozen_analysis = call(
        &mut runtime,
        json!({
            "type":"analyze_ocr","sourceId":source["id"],"resourceId":"image-0","ocrRevision":1,"regionIds":["0"],
        }),
    );
    assert_eq!(frozen_analysis["batch"]["ocrRevision"], 1);
    assert_eq!(
        frozen_analysis["batch"]["regions"],
        analyzed["batch"]["regions"]
    );
    let resumed = call(
        &mut runtime,
        json!({"type":"review_session","sessionId":session["id"]}),
    );
    assert_eq!(resumed["session"]["encounter"], session["encounter"]);
    call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"scaffold","mutation":{
        "commandId":"image-source-scaffolds","sessionId":session["id"],"expectedRevision":session["revision"],
    },"encounterId":session["encounter"]["id"],"scaffold":"source"}}),
    );
    let review_return = call(
        &mut runtime,
        json!({
            "type":"return_review_source","sessionId":session["id"],"encounterId":session["encounter"]["id"],
        }),
    );
    // Then neither path silently substitutes the newer corrected region.
    assert_eq!(review_return["type"], "image_material_source");
    assert_eq!(review_return["page"], page);
    assert_eq!(review_return["anchor"], anchor);
    let evidence = call(
        &mut runtime,
        json!({"type":"ocr_evidence","sourceId":source["id"],"resourceId":"image-0","ocrRevision":1}),
    );
    assert_eq!(evidence["evidence"]["result"], output);
    std::fs::write(plan["plan"]["path"].as_str().unwrap(), b"changed").unwrap();
    let failed: Value = serde_json::from_str(
        &runtime.execute(&json!({"type":"return_material_source","id":id}).to_string()),
    )
    .unwrap();
    assert_eq!(failed["type"], "error");
    assert_eq!(
        call(&mut runtime, json!({"type":"material","id":id}))["material"]["content"]["source"],
        anchor
    );
}

#[test]
fn image_registry_relocates_and_interrupted_ocr_can_retry_without_exposing_arbitrary_paths() {
    // Given an owned collection and in-flight request in a disposable profile.
    let directory = tempfile::tempdir().unwrap();
    let profile = directory.path().join("original");
    let moved = directory.path().join("moved");
    let mut runtime = open(&profile);
    let imported = call(
        &mut runtime,
        json!({"type":"import_image_collection","paths":[image_fixture("horizontal-mixed")],
        "title":"Retained image","packageId":"org.mlearn.english"}),
    );
    let source = imported["window"]["source"].clone();
    let request = ocr_request(&source, "interrupted");
    call(&mut runtime, json!({"type":"plan_ocr","request":request}));
    drop(runtime);
    std::fs::rename(&profile, &moved).unwrap();
    // When the original callback races a restarted/relocated runtime.
    let mut runtime = open(&moved);
    assert_eq!(
        call(
            &mut runtime,
            json!({"type":"ocr_recovery","request":request})
        )["recovery"]["state"],
        "cancelled"
    );
    let stale: Value =
        serde_json::from_str(&runtime.execute(
            &json!({"type":"complete_ocr","result":ocr_result("interrupted")}).to_string(),
        ))
        .unwrap();
    assert_eq!(stale["type"], "error");
    let plan = call(
        &mut runtime,
        json!({"type":"plan_ocr","request":ocr_request(&source,"retry")}),
    );
    assert!(Path::new(plan["plan"]["path"].as_str().unwrap()).starts_with(&moved));
    let completed = call(
        &mut runtime,
        json!({"type":"complete_ocr","result":ocr_result("retry")}),
    );
    assert_eq!(completed["page"]["ocrRevision"], 1);
    let unregistered: Value = serde_json::from_str(
        &runtime.execute(
            &json!({
                "type":"image_page_location","sourceId":source["id"],"resourceId":"/etc/passwd",
            })
            .to_string(),
        ),
    )
    .unwrap();
    // Then only registered immutable source pages resolve.
    assert_eq!(unregistered["type"], "error");
    let location = call(
        &mut runtime,
        json!({"type":"image_page_location","sourceId":source["id"],"resourceId":"image-0"}),
    );
    assert_eq!(location["location"]["path"], plan["plan"]["path"]);
}

#[test]
fn image_collection_admission_failure_leaves_previous_library_and_staging_recoverable() {
    // Given a source collection already admitted from a deterministic filename order.
    let directory = tempfile::tempdir().unwrap();
    let selected = directory.path().join("selected");
    std::fs::create_dir(&selected).unwrap();
    std::fs::copy(image_fixture("no-text"), selected.join("02.png")).unwrap();
    std::fs::copy(image_fixture("horizontal-mixed"), selected.join("10.png")).unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    let imported = call(
        &mut runtime,
        json!({"type":"import_image_collection","paths":[selected],
        "title":"Ordered folder","packageId":"org.mlearn.english"}),
    );
    let source = &imported["window"]["source"];
    let first = call(
        &mut runtime,
        json!({"type":"image_page","sourceId":source["id"],"pageIndex":0}),
    );
    let page = call(
        &mut runtime,
        json!({"type":"image_page","sourceId":source["id"],"pageIndex":1}),
    );
    assert_eq!(first["page"]["resourceId"], "image-0");
    assert_eq!(page["page"]["resourceId"], "image-1");
    let bad = directory.path().join("bad.png");
    std::fs::write(&bad, b"not an image").unwrap();
    // When a subsequent import fails after staging a valid first image.
    let rejected: Value = serde_json::from_str(
        &runtime.execute(
            &json!({
                "type":"import_image_collection","paths":[image_fixture("horizontal-mixed"),bad],
                "title":"Rejected","packageId":"org.mlearn.english",
            })
            .to_string(),
        ),
    )
    .unwrap();
    // Then the existing collection remains usable and staging owns no leaked files.
    assert_eq!(rejected["type"], "error");
    assert_eq!(
        call(&mut runtime, json!({"type":"recent_documents"}))["sources"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        std::fs::read_dir(directory.path().join("profile/document-staging"))
            .unwrap()
            .count(),
        0
    );
    let location = call(
        &mut runtime,
        json!({"type":"image_page_location","sourceId":source["id"],"resourceId":"image-0"}),
    );
    assert_eq!(
        std::fs::read(location["location"]["path"].as_str().unwrap()).unwrap(),
        std::fs::read(image_fixture("no-text")).unwrap()
    );
}

#[test]
fn pdf_page_locations_use_original_registry_indices_without_automatic_ocr_of_authored_text() {
    // Given the M05 PDF containing authored text and a genuinely blank source page.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path());
    let imported = call(
        &mut runtime,
        json!({"type":"open_document","path":fixture("pdf"),"packageId":"org.mlearn.english"}),
    );
    let source = &imported["window"]["source"];
    // When a bounded original page descriptor and raster location are requested.
    let descriptor = call(
        &mut runtime,
        json!({"type":"image_page","sourceId":source["id"],"pageIndex":1}),
    );
    let location = call(
        &mut runtime,
        json!({"type":"image_page_location","sourceId":source["id"],"resourceId":descriptor["page"]["resourceId"]}),
    );
    // Then host rasterization uses original page 1, and text pages remain unrecognized.
    assert_eq!(location["location"]["pageIndex"], 1);
    assert_eq!(location["location"]["mimeType"], "application/pdf");
    assert_eq!(location["location"]["path"], source["documentPath"]);
    let text_descriptor = call(
        &mut runtime,
        json!({"type":"image_page","sourceId":source["id"],"pageIndex":0}),
    );
    let cached = call(
        &mut runtime,
        json!({"type":"read_ocr","sourceId":source["id"],"resourceId":text_descriptor["page"]["resourceId"],"ocrRevision":null}),
    );
    assert_eq!(cached["page"], Value::Null);
}

#[test]
fn a_long_plain_text_book_opens_with_generated_contents_within_storage_bounds() {
    // Given a plain-text book with more paragraphs than storage admits contents rows.
    let directory = tempfile::tempdir().unwrap();
    let book = directory.path().join("long.txt");
    let text = (0..4097)
        .map(|index| format!("Paragraph {index}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    std::fs::write(&book, text).unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    // When it is opened.
    let opened = call(
        &mut runtime,
        json!({ "type": "open_document", "path": book, "packageId": "org.mlearn.english" }),
    );
    // Then every paragraph is stored and contents remain readable.
    assert_eq!(opened["window"]["source"]["totalBlocks"], 4097);
    let id = opened["window"]["source"]["id"].clone();
    let contents = call(
        &mut runtime,
        json!({ "type": "document_contents", "sourceId": id, "after": null }),
    );
    let named = contents["page"]["items"].as_array().unwrap();
    assert!(!named.is_empty());
    assert!(named.iter().all(|item| item["name"]["kind"] == "text"));
}

#[test]
fn every_passage_of_ordinary_prose_is_analysed_within_the_package_and_knowledge_bounds() {
    // Given: ordinary book paragraphs. An English paragraph carries many sense alternatives per
    // word and a Japanese one costs the analyzer real fuel per character.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open_packages(
        &directory.path().join("profile"),
        &["org.mlearn.english", "org.mlearn.japanese"],
    );
    let book = |name: &str| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/reader/{name}"))
    };
    for (path, package) in [
        (book("war-and-peace-pg2600.epub"), "org.mlearn.english"),
        (book("aozora-missing-resources.epub"), "org.mlearn.japanese"),
    ] {
        let document = call(
            &mut runtime,
            json!({ "type": "open_document", "path": path, "packageId": package }),
        );
        let source = &document["window"]["source"];
        let mut analysed = 0;
        for block in document["window"]["blocks"].as_array().unwrap() {
            let length = block["text"].as_str().unwrap().len();
            if length == 0 || !block["image"].is_null() {
                continue;
            }
            // When: the Reader walks the block passage by passage, as it does on screen.
            let mut offset = 0;
            let mut requests = 0;
            while offset < length {
                requests += 1;
                let analysis = call(
                    &mut runtime,
                    json!({ "type": "analyze_document", "sourceId": source["id"], "position": {
                        "parserRevision": source["parserRevision"], "resource": block["resource"],
                        "blockId": block["id"], "offset": offset,
                    } }),
                );
                // Then: the passage holding the offset is analysed as contiguous spans of the
                // block, and the next passage starts where it ended.
                let mut end = None;
                for slice in analysis["batch"]["blocks"].as_array().unwrap() {
                    assert_eq!(slice["blockId"], block["id"]);
                    let start = slice["start"].as_u64().unwrap() as usize;
                    assert!(
                        end.is_none_or(|end| end == start),
                        "{path:?}: spans are contiguous"
                    );
                    end = Some(start + slice["text"].as_str().unwrap().len());
                }
                let first = analysis["batch"]["blocks"][0]["start"].as_u64().unwrap() as usize;
                let end = end.unwrap();
                assert!(
                    first <= offset && end > offset,
                    "{path:?} {offset}: {first}..{end}"
                );
                offset = end;
                analysed += 1;
            }
            assert!(
                requests <= length.div_ceil(160),
                "{length} bytes: {requests} requests"
            );
        }
        assert!(analysed > 3, "{path:?} has ordinary paragraphs");
    }
}

/// Every passage of a block as the Reader requests them: each from where the last one ended.
fn walk(runtime: &mut Runtime, source: &Value, block: &Value) -> Vec<Vec<Value>> {
    let length = block["text"].as_str().unwrap().len();
    let mut passages = Vec::new();
    let mut offset = 0;
    while offset < length {
        let slices = passage(runtime, source, block, offset);
        assert_eq!(slices.len(), 1, "guest spans are joined before publication");
        assert!(
            slices[0]["text"].as_str().unwrap().len() <= 256
                || slices[0]["tokens"].as_array().unwrap().len() == 1,
            "only a single long token can exceed the passage limit"
        );
        let previous = offset;
        assert_eq!(
            slices[0]["start"], offset,
            "a passage starts where the last ended"
        );
        offset = slices.iter().fold(offset, |at, slice| {
            assert_eq!(slice["start"], at, "spans are contiguous");
            let mut token_at = at;
            for token in slice["tokens"].as_array().unwrap() {
                assert_eq!(token["start"], token_at, "tokens are contiguous");
                token_at += token["text"].as_str().unwrap().len();
                assert_eq!(token["end"], token_at);
            }
            let end = at + slice["text"].as_str().unwrap().len();
            assert_eq!(token_at, end, "tokens cover the entire slice");
            end
        });
        assert!(offset > previous, "every passage advances the Reader");
        passages.push(slices);
    }
    let read = passages
        .iter()
        .flatten()
        .map(|slice| slice["text"].as_str().unwrap())
        .collect::<String>();
    assert_eq!(read, block["text"], "no text is lost or repeated");
    passages
}
fn passage(runtime: &mut Runtime, source: &Value, block: &Value, offset: usize) -> Vec<Value> {
    let response = call(
        runtime,
        json!({ "type": "analyze_document", "sourceId": source["id"], "position": {
            "parserRevision": source["parserRevision"], "resource": block["resource"],
            "blockId": block["id"], "offset": offset,
        } }),
    );
    response["batch"]["blocks"].as_array().unwrap().clone()
}
/// What the package itself recognises in uncut pieces of the text: (start, end, items).
fn uncut(runtime: &mut Runtime, package: &str, pieces: &[&str]) -> Vec<(u64, u64, Value)> {
    let mut found = Vec::new();
    let mut base = 0;
    for piece in pieces {
        let response = call(runtime, words::read(package, piece));
        for entry in response["output"]["found"][0].as_array().unwrap() {
            let place = |end: usize| base + entry["places"][0][end].as_u64().unwrap();
            found.push((place(0), place(1), entry["items"].clone()));
        }
        base += piece.len() as u64;
    }
    found
}
/// Edges of the passages and their spans that fall inside a recognised word, and all inner edges.
fn cut_words(
    text: &str,
    passages: &[Vec<Value>],
    words: &[(u64, u64, Value)],
) -> (Vec<String>, usize) {
    let edges = passages
        .iter()
        .flatten()
        .skip(1)
        .map(|slice| slice["start"].as_u64().unwrap())
        .collect::<Vec<_>>();
    let cut = edges
        .iter()
        .filter_map(|edge| {
            let (start, end, _) = words
                .iter()
                .find(|(start, end, items)| start < edge && edge < end && items != &json!([]))?;
            let (start, edge, end) = (*start as usize, *edge as usize, *end as usize);
            Some(format!("{}|{}", &text[start..edge], &text[edge..end]))
        })
        .collect();
    (cut, edges.len())
}
fn open_text(runtime: &mut Runtime, path: &Path, text: &str, package: &str) -> (Value, Value) {
    std::fs::write(path, text).unwrap();
    let document = call(
        runtime,
        json!({ "type": "open_document", "path": path, "packageId": package }),
    );
    let block = document["window"]["blocks"][0].clone();
    assert_eq!(block["text"], text);
    (document["window"]["source"].clone(), block)
}
/// Invented prose without spaces: every sentence runs past 32 characters without punctuation.
const UNSPACED: [&str; 2] = [
    "昨日の夕方に駅前の小さな本屋で見つけた古い旅行記を読みながら祖母が淹れてくれた温かいお茶をゆっくり飲んでいました。長い冬が終わって山の雪が溶け始めると村の人たちは畑へ出かけて新しい種を蒔く準備を急がなければなりませんでした。子供たちは川の近くで遊びたがっていたのに先生に止められてしまったので仕方なく教室へ戻って静かに絵を描き続けていたそうです。",
    "彼女が最後に送ってくれた手紙には引っ越したばかりの町で働き始めた工場の様子が細かく書かれていたので何度も読み返さずにはいられませんでした。電車が遅れていたせいで約束の時間に間に合わなかった友人は息を切らして走ってくると申し訳なさそうに頭を下げて謝りました。忘れられない景色を写真に撮っておけばよかったと後悔しながら私たちは暗くなりかけた坂道を黙って歩き続けました。",
];

#[test]
fn no_edge_falls_inside_a_word_the_package_recognises_in_the_uncut_text() {
    // Given: long paragraphs of a real spaced book and of unspaced prose with inflected verbs.
    let directory = tempfile::tempdir().unwrap();
    let (english, japanese) = ("org.mlearn.english", "org.mlearn.japanese");
    let mut runtime = open_packages(&directory.path().join("profile"), &[english, japanese]);
    let book = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/reader/war-and-peace-pg2600.epub");
    let mut document = call(
        &mut runtime,
        json!({ "type": "open_document", "path": book, "packageId": english }),
    );
    let mut paragraphs = Vec::new();
    while paragraphs.len() < 12 {
        let source = document["window"]["source"].clone();
        let blocks = document["window"]["blocks"].as_array().unwrap().clone();
        let last = blocks.last().unwrap();
        paragraphs.extend(
            blocks
                .iter()
                .filter(|block| block["text"].as_str().unwrap().len() > 512)
                .map(|block| (english, source.clone(), block.clone())),
        );
        document = call(
            &mut runtime,
            json!({ "type": "document_window", "sourceId": source["id"], "position": {
                "parserRevision": source["parserRevision"], "resource": last["resource"],
                "blockId": last["id"], "offset": 0,
            } }),
        );
    }
    for (index, text) in UNSPACED.iter().enumerate() {
        let path = directory.path().join(format!("unspaced-{index}.txt"));
        let (source, block) = open_text(&mut runtime, &path, text, japanese);
        paragraphs.push((japanese, source, block));
    }
    let path = directory.path().join("combined.txt");
    let (source, block) = open_text(&mut runtime, &path, &UNSPACED.concat(), japanese);
    paragraphs.push((japanese, source, block));

    // When: the Reader walks each paragraph, beside the package's own reading of whole
    // sentences (unspaced) or of a hundred whole words at a time (spaced).
    let mut failures = Vec::new();
    for package in [english, japanese] {
        let (mut cut, mut edges) = (Vec::new(), 0);
        for (_, source, block) in paragraphs.iter().filter(|(owner, ..)| *owner == package) {
            let text = block["text"].as_str().unwrap();
            let spaces = text.match_indices(' ').map(|(at, _)| at + 1);
            let stops = text.match_indices('。').map(|(at, stop)| at + stop.len());
            let mut ends = spaces
                .skip(99)
                .step_by(100)
                .chain(stops)
                .collect::<Vec<_>>();
            ends.push(text.len());
            ends.dedup();
            let mut from = 0;
            let pieces = ends
                .iter()
                .map(|end| &text[std::mem::replace(&mut from, *end)..*end])
                .collect::<Vec<_>>();
            let words = uncut(&mut runtime, package, &pieces);
            let passages = walk(&mut runtime, source, block);
            assert!(
                passages.len() <= text.len().div_ceil(160),
                "{package}: {} bytes took {} requests",
                text.len(),
                passages.len()
            );
            let (found, inner) = cut_words(text, &passages, &words);
            cut.extend(found);
            edges += inner;
        }
        println!(
            "{package}: {} of {edges} edges cut a word: {cut:?}",
            cut.len()
        );
        assert!(edges > 6, "{package}: the paragraphs have inner edges");
        failures.extend(cut);
    }

    // Then: no edge falls inside a recognised word.
    assert_eq!(failures, Vec::<String>::new());
}

#[test]
fn a_passage_is_the_same_from_any_offset_and_after_a_restart() {
    // Given: a paragraph read from its start.
    let directory = tempfile::tempdir().unwrap();
    let (profile, package) = (directory.path().join("profile"), "org.mlearn.japanese");
    let mut runtime = open_packages(&profile, &[package]);
    let (text, path) = (UNSPACED[0], directory.path().join("unspaced.txt"));
    let (source, block) = open_text(&mut runtime, &path, text, package);
    let passages = walk(&mut runtime, &source, &block);
    assert!(passages.len() > 1);
    let holding = |offset: usize| {
        passages
            .iter()
            .rfind(|slices| slices[0]["start"].as_u64().unwrap() as usize <= offset)
            .unwrap()
    };

    // When/Then: every character offset, served from the analysis cache, opens the same passage.
    for (offset, _) in text.char_indices() {
        assert_eq!(
            &passage(&mut runtime, &source, &block, offset),
            holding(offset)
        );
    }
    // And so does a jump into the text after a restart, with nothing analysed before it.
    for slices in &passages {
        let start = slices[0]["start"].as_u64().unwrap() as usize;
        let last = slices.last().unwrap();
        let end = last["start"].as_u64().unwrap() as usize + last["text"].as_str().unwrap().len();
        let final_character = text[..end].char_indices().last().unwrap().0;
        // A byte midpoint need not be a legal UTF-8 document position.
        let mut middle = (start + end) / 2;
        while !text.is_char_boundary(middle) {
            middle -= 1;
        }
        for offset in [start, middle, final_character] {
            drop(runtime);
            runtime = open_packages(&profile, &[package]);
            assert_eq!(&passage(&mut runtime, &source, &block, offset), slices);
        }
    }
    let rejected: Value = serde_json::from_str(
        &runtime.execute(
            &json!({
                "type": "analyze_document", "sourceId": source["id"], "position": {
                    "parserRevision": source["parserRevision"], "resource": block["resource"],
                    "blockId": block["id"], "offset": 127,
                }
            })
            .to_string(),
        ),
    )
    .unwrap();
    assert_eq!(
        rejected["type"], "error",
        "a jump inside a scalar is invalid"
    );
}

#[test]
fn text_without_a_usable_edge_is_read_whole_and_never_repeated() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(&directory.path().join("profile"));
    let prose = "Children walked home through the quiet old village. ".repeat(8);
    for (index, text) in [
        prose[..96].to_owned(),
        prose[..256].to_owned(),
        "a".repeat(96),
        "a".repeat(256),
        "a".repeat(1000),
        "a".repeat(4097),
        format!("{}walked home", "a".repeat(256)),
        format!("before {} after", "a".repeat(300)),
        "e\u{301}\u{323}".repeat(200),
        "👩‍👩‍👧‍👦".repeat(40),
        format!("a {}", "…".repeat(300)),
    ]
    .iter()
    .enumerate()
    {
        let path = directory.path().join(format!("{index}.txt"));
        let (source, block) = open_text(&mut runtime, &path, text, "org.mlearn.english");
        // The walk itself proves that it ends, covers the text once and joins up.
        let passages = walk(&mut runtime, &source, &block);
        assert!(!passages.is_empty());
        if text.chars().all(|c| c == 'a') {
            assert_eq!(passages.len(), 1, "one uninterrupted word");
        }
        if text.ends_with("walked home") {
            let first = &passages[0][0]["tokens"][0];
            // A word ends before the space, also one without an entry.
            assert_eq!(first["text"], text.strip_suffix(" home").unwrap());
            assert_ne!(first["content"]["kind"], "word", "no lookup for a suffix");
            assert!(passages.iter().flatten().any(|slice| {
                slice["tokens"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|token| token["text"] == "home" && token["content"]["kind"] == "word")
            }));
        }
    }
}
