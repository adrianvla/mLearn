use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, catalog::Manifest};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[path = "support/review_practice.rs"]
mod practice;
#[path = "support/review_practice_target.rs"]
mod practice_target;

fn open(root: &Path, packages: bool) -> Runtime {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let bundled = if packages {
        let manifests: Vec<Manifest> =
            serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
        manifests
            .into_iter()
            .filter(|m| m.id == "org.mlearn.english")
            .map(|manifest| {
                assert!(
                    manifest.capabilities.iter().any(|c| c == "ask"),
                    "Rebuild the actual Review package fixture before running this owner suite"
                );
                BundledPlugin {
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
                }
            })
            .collect()
    } else {
        vec![]
    };
    Runtime::open(root, CodePolicy::MobileBundled, None, bundled).unwrap()
}

fn execute(runtime: &mut Runtime, request: Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

fn call(runtime: &mut Runtime, request: Value) -> Value {
    let response = execute(runtime, request);
    assert_ne!(response["type"], "error", "{response}");
    response
}

fn create(runtime: &mut Runtime, id: &str, phrase: &str, meaning: &str) -> Value {
    call(
        runtime,
        json!({"type":"create_material","command":{
            "commandId":id,"distinct":true,"content":{
                "packageId":"org.mlearn.english","targetId":null,"packageRevision":null,
                "sense":null,"phrase":phrase,"sound":"","meaning":meaning,"context":"",
                "notes":"","examples":[],"source":null,"attachments":[]
            }
        }}),
    )["outcome"]["material"]
        .clone()
}

fn mutate(runtime: &mut Runtime, session: &Value, id: &str, kind: &str, fields: Value) -> Value {
    let mut command = json!({"kind":kind,"mutation":{
        "commandId":id,"sessionId":session["id"],"expectedRevision":session["revision"]
    }});
    for (key, value) in fields.as_object().unwrap() {
        command[key] = value.clone();
    }
    call(runtime, json!({"type":"review","command":command}))["commit"]["session"].clone()
}

/// Both directions of a new card are equally good, so chance decides which one is asked.
fn sides(session: &Value) -> (&'static str, &'static str) {
    if session["encounter"]["cue"] == "children" {
        ("children", "young people")
    } else {
        ("young people", "children")
    }
}

fn response(session: &Value) -> Value {
    json!({
        "encounterId":session["encounter"]["id"],
        "grades":session["encounter"]["targets"].as_array().unwrap().iter().map(|target| json!({
            "targetId":target["id"],"quality":"fluent","method":"remembered","easy":false
        })).collect::<Vec<_>>()
    })
}

#[test]
fn package_probe_reveal_is_durable_and_start_receipt_replays_without_package() {
    // Given actual authored content and the real bundled package.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    create(&mut runtime, "material", "children", "young people");
    let start = json!({"kind":"start","start":{
        "commandId":"start","sessionId":"session","mode":{"kind":"continuous"}
    }});
    let started = call(&mut runtime, json!({"type":"review","command":start}));
    let session = &started["commit"]["session"];
    let (cue, answer) = sides(session);
    assert_eq!(session["encounter"]["cue"], cue);
    assert!(session["encounter"]["answer"].is_null());
    let revealed = mutate(
        &mut runtime,
        session,
        "reveal",
        "reveal",
        json!({"encounterId":session["encounter"]["id"]}),
    );
    drop(runtime);

    // When restarting without a package and retrying the original Start.
    let mut runtime = open(directory.path(), false);
    let replay = call(&mut runtime, json!({"type":"review","command":start}));

    // Then the original receipt returns the current exact revealed encounter.
    assert_eq!(replay["commit"]["committedRevision"], 1);
    assert_eq!(replay["commit"]["session"], revealed);
    assert_eq!(revealed["encounter"]["answer"], answer);
}

#[test]
fn an_open_question_keeps_its_content_after_an_edit_and_a_restart_without_its_package() {
    // Given a question that was chosen and not answered yet.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    let material = create(&mut runtime, "material", "children", "young people");
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"finite","mode":{"kind":"finite","limit":2}
        }}}),
    );
    let session = &started["commit"]["session"];
    assert_eq!(session["total"], 2);
    let (cue, answer) = sides(session);
    let mut content = material["content"].clone();
    content["phrase"] = json!("changed phrase");
    content["meaning"] = json!("changed meaning");
    call(
        &mut runtime,
        json!({"type":"update_material","command":{
            "commandId":"edit","id":material["id"],"expectedRevision":1,
            "content":content,"excluded":false
        }}),
    );
    drop(runtime);
    let mut runtime = open(directory.path(), false);

    // When it is answered with no executable package.
    let revealed = mutate(
        &mut runtime,
        session,
        "reveal",
        "reveal",
        json!({"encounterId":session["encounter"]["id"]}),
    );

    // Then it is still the question that was chosen.
    assert_eq!(revealed["encounter"]["cue"], cue);
    assert_eq!(revealed["encounter"]["answer"], answer);
    assert_eq!(revealed["encounter"]["materialRevision"], 1);
    let submitted = mutate(
        &mut runtime,
        &revealed,
        "submit",
        "submit",
        json!({"response":response(&revealed)}),
    );
    assert_eq!(submitted["completed"], 1);
}

#[test]
fn the_one_card_that_can_be_asked_is_found_among_many() {
    // Given many cards that leave nothing to ask, and one that does.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    let wanted = (0..35)
        .map(|index| {
            create(
                &mut runtime,
                &format!("material-{index}"),
                &format!("word-{index}"),
                "",
            )
        })
        .max_by_key(|material| material["id"].as_str().unwrap().to_owned())
        .unwrap();
    let mut content = wanted["content"].clone();
    content["meaning"] = json!("a distinct meaning");
    call(
        &mut runtime,
        json!({"type":"update_material","command":{
            "commandId":"make-last-usable","id":wanted["id"],"expectedRevision":1,
            "content":content,"excluded":false
        }}),
    );

    // When Review starts.
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"continuous","mode":{"kind":"continuous"}
        }}}),
    );

    // Then it asks that one.
    assert_eq!(
        started["commit"]["session"]["encounter"]["materialId"],
        wanted["id"]
    );
    assert!(started["commit"]["session"]["total"].is_null());
}

#[test]
fn continuous_empty_session_finishes_and_a_new_start_admits_new_material() {
    // Given a continuous session started with nothing to ask.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"empty","mode":{"kind":"continuous"}
        }}}),
    );
    let session = &started["commit"]["session"];
    assert_eq!(session["state"], "complete");
    assert!(session["message"].is_null());
    let material = create(&mut runtime, "material", "children", "young people");

    // When the learner starts Review again.
    let restarted = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start-again","sessionId":"after","mode":{"kind":"continuous"}
        }}}),
    );

    // Then the new session admits the newly available package-generated encounter.
    let next = &restarted["commit"]["session"];
    assert_eq!(next["encounter"]["materialId"], material["id"]);
    assert_eq!(next["state"], "active");
}

#[test]
fn a_missing_package_does_not_hold_up_the_cards_of_another() {
    // Given an unavailable package sorting before usable English material.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    let mut materials = [
        create(&mut runtime, "first", "children", "young people"),
        create(&mut runtime, "second", "trees", "woody plants"),
    ];
    materials.sort_by_key(|material| material["id"].as_str().unwrap().to_owned());
    let mut content = materials[0]["content"].clone();
    content["packageId"] = json!("unavailable.language");
    call(
        &mut runtime,
        json!({"type":"update_material","command":{
            "commandId":"missing-package","id":materials[0]["id"],"expectedRevision":1,
            "content":content,"excluded":false
        }}),
    );

    // When Review starts.
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"available","mode":{"kind":"continuous"}
        }}}),
    );

    // Then another unavailable package cannot suppress the supported work.
    assert_eq!(
        started["commit"]["session"]["encounter"]["materialId"],
        materials[1]["id"]
    );
}

#[test]
fn unavailable_package_failure_keeps_start_identity_retryable_after_recovery() {
    // Given persisted authored work without its executable language package.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), false);
    create(&mut runtime, "material", "children", "young people");
    let command = json!({"kind":"start","start":{
        "commandId":"start","sessionId":"recovery","mode":{"kind":"continuous"}
    }});
    let failed = execute(&mut runtime, json!({"type":"review","command":command}));
    assert_eq!(failed["code"], "operation_failed");
    drop(runtime);
    let mut runtime = open(directory.path(), true);

    // When the same command retries after package availability is repaired.
    let recovered = call(&mut runtime, json!({"type":"review","command":command}));

    // Then no empty-success receipt or partial session stranded that identity.
    assert_eq!(recovered["commit"]["committedRevision"], 1);
    let session = &recovered["commit"]["session"];
    assert_eq!(session["encounter"]["cue"], sides(session).0);
}

#[test]
fn a_card_that_was_passed_over_gives_way_to_another_after_restart() {
    // Given a revealed question that was passed over.
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    create(&mut runtime, "material", "children", "young people");
    create(&mut runtime, "other", "trees", "woody plants");
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"untested","mode":{"kind":"continuous"}
        }}}),
    );
    let session = &started["commit"]["session"];
    let revealed = mutate(
        &mut runtime,
        session,
        "reveal",
        "reveal",
        json!({"encounterId":session["encounter"]["id"]}),
    );
    let mut untested = response(&revealed);
    for grade in untested["grades"].as_array_mut().unwrap() {
        grade["quality"] = Value::Null;
    }
    let submitted = mutate(
        &mut runtime,
        &revealed,
        "submit",
        "submit",
        json!({"response":untested}),
    );
    drop(runtime);
    let mut runtime = open(directory.path(), true);

    // When continuing the same native session after process restart.
    let next = mutate(&mut runtime, &submitted, "next", "next", json!({}));

    // Then the other card is asked, because its answer and its other direction were just shown.
    let card = |session: &Value| session["encounter"]["materialId"].clone();
    assert!(card(&next).is_string());
    assert_ne!(card(&next), card(session));
}

#[test]
fn review_source_return_uses_admitted_anchor_after_material_source_edit() {
    // Given a Review encounter admitted from an actual saved video cue.
    let directory = tempfile::tempdir().unwrap();
    let profile = directory.path().join("profile");
    let video = directory.path().join("source.mp4");
    let subtitles = directory.path().join("source.srt");
    std::fs::write(&video, b"isolated Review source").unwrap();
    std::fs::write(
        &subtitles,
        "1\n00:00:01,000 --> 00:00:04,000\nChildren walked home.\n",
    )
    .unwrap();
    let mut runtime = open(&profile, true);
    let opened = call(
        &mut runtime,
        json!({
            "type":"open_source","path":video,"packageId":"org.mlearn.english"
        }),
    );
    let source_id = opened["window"]["source"]["id"].clone();
    let associated = call(
        &mut runtime,
        json!({
            "type":"attach_subtitles","sourceId":source_id,"path":subtitles
        }),
    );
    let source = &associated["window"]["source"];
    let anchor = json!({
        "sourceId":source_id,"contentRevision":source["mediaRevision"],
        "packageId":source["packageId"],"packageVersion":source["packageVersion"],
        "text":"Children walked home.","locator":{
            "kind":"video","subtitleRevision":source["subtitleRevision"],"cueIndex":0,
            "selectionStart":0,"selectionEnd":8,"positionMs":1500,
            "subtitleOffsetMs":0,"playbackRate":1.0
        }
    });
    let material = create(&mut runtime, "authored", "Children", "young people");
    let mut content = material["content"].clone();
    content["source"] = anchor.clone();
    call(
        &mut runtime,
        json!({"type":"update_material","command":{
            "commandId":"attach-source","id":material["id"],"expectedRevision":1,
            "content":content,"excluded":false
        }}),
    );
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"source-review","mode":{"kind":"finite","limit":1}
        }}}),
    );
    let encounter_id = started["commit"]["session"]["encounter"]["id"].clone();
    let unmarked = execute(
        &mut runtime,
        json!({
            "type":"return_review_source","sessionId":"source-review","encounterId":encounter_id
        }),
    );
    assert_eq!(unmarked["code"], "invalid_review");
    mutate(
        &mut runtime,
        &started["commit"]["session"],
        "source-assistance",
        "assistance",
        json!({"encounterId":encounter_id,"assistance":"source"}),
    );
    content["source"] = Value::Null;
    call(
        &mut runtime,
        json!({"type":"update_material","command":{
            "commandId":"remove-source","id":material["id"],"expectedRevision":2,
            "content":content,"excluded":false
        }}),
    );
    drop(runtime);
    let mut runtime = open(&profile, true);

    // When returning from the persisted encounter rather than the mutable Material.
    let returned = call(
        &mut runtime,
        json!({
            "type":"return_review_source","sessionId":"source-review","encounterId":encounter_id
        }),
    );

    // Then source identity and original location survive the authored edit/restart.
    assert_eq!(returned["anchor"], anchor);
    assert_eq!(returned["window"]["source"]["positionMs"], 1500);
    assert_eq!(returned["window"]["source"]["id"], source_id);
}

/// Both cards were saved with a word their dictionary had. An update can take it away.
#[test]
fn a_card_that_cannot_be_asked_does_not_hold_up_review() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = open(directory.path(), true);
    let mut ids = [
        create(&mut runtime, "first", "children", "young people"),
        create(&mut runtime, "second", "trees", "woody plants"),
        create(&mut runtime, "third", "houses", "buildings"),
    ]
    .map(|material| material["id"].as_str().unwrap().to_owned());
    ids.sort();
    drop(runtime);
    let profile = rusqlite::Connection::open(directory.path().join("profile.sqlite3")).unwrap();
    for (id, item) in [
        (&ids[0], "not-of-this-package:1"),
        (&ids[1], "wordnet:gone"),
    ] {
        let changed = profile.execute(
            "UPDATE materials SET content=json_set(content,'$.targetId',?2) WHERE id=?1",
            [id.as_str(), item],
        );
        assert_eq!(changed.unwrap(), 1);
    }
    drop(profile);

    let mut runtime = open(directory.path(), true);
    let started = call(
        &mut runtime,
        json!({"type":"review","command":{"kind":"start","start":{
            "commandId":"start","sessionId":"goes-on","mode":{"kind":"finite","limit":9}
        }}}),
    );
    // The word that is gone is asked in the learner's own words; only the first card is passed over.
    let session = &started["commit"]["session"];
    let mut asked = std::collections::BTreeSet::new();
    let mut session = session.clone();
    while session["state"] != "complete" {
        asked.insert(
            session["encounter"]["materialId"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
        let encounter = json!({"encounterId": session["encounter"]["id"]});
        let step = asked.len() * 100 + session["revision"].as_u64().unwrap() as usize;
        let shown = mutate(
            &mut runtime,
            &session,
            &format!("show-{step}"),
            "reveal",
            encounter,
        );
        let answer = json!({"response": response(&shown)});
        session = mutate(
            &mut runtime,
            &shown,
            &format!("answer-{step}"),
            "submit",
            answer,
        );
        if session["state"] != "complete" {
            let next = format!("next-{step}");
            session = mutate(&mut runtime, &session, &next, "next", json!({}));
        }
    }
    assert_eq!(asked.into_iter().collect::<Vec<_>>(), ids[1..]);
}
