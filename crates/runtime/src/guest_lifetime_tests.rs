use super::*;
use mlearn_core::{ClaimChange, KnowledgeKey};

#[test]
fn device_pin_guards_claims_and_reconnect_replays_only_new_receipts() {
    let (directory, a, source) = fixture();
    let b = RuntimeExecutor::new(english_runtime(&directory.path().join("peer")).0);
    let (_, mut change) = claim_for_first_token(&a, &source);
    let send = |executor: &RuntimeExecutor, request: Value| -> Value {
        serde_json::from_str(&executor.execute(&request.to_string())).unwrap()
    };
    let devices = |executor: &RuntimeExecutor, command: Value| {
        send(executor, json!({"type":"devices","command":command}))
    };
    let connect = |peer: Value, correct: bool| {
        let invite = devices(&a, json!({"kind":"receive","peer":peer}));
        let status = &invite["status"];
        let pin = if correct {
            status["pin"].clone()
        } else if status["pin"] == "00000000" {
            json!("11111111")
        } else {
            json!("00000000")
        };
        let result = devices(
            &b,
            json!({"kind":"connect","peer":peer,"pin":pin,
            "address":format!("127.0.0.1:{}",status["port"])}),
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let host = devices(&a, json!({"kind":"status"}));
            if host["status"]["port"].is_null() {
                assert_eq!(host["status"]["failed"], !correct);
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        result
    };
    assert_eq!(
        send(&a, json!({"type":"change_claim","change":change}))["type"],
        "claim_changed"
    );
    assert_eq!(connect(Value::Null, false)["type"], "error");
    let key = change.key.clone();
    let read = |e: &RuntimeExecutor| {
        send(e, json!({"type":"knowledge","keys":[key]}))["projections"][0].clone()
    };
    assert_eq!(read(&b)["status"], "untracked");
    let first = connect(Value::Null, true);
    assert_eq!(first["type"], "devices", "{first}");
    assert_eq!(read(&b)["claim"], true);
    let peer = first["status"]["peers"][0]["id"].clone();
    change.command_id = "second".into();
    change.claim = Some(false);
    assert_eq!(
        send(&b, json!({"type":"change_claim","change":change}))["type"],
        "claim_changed"
    );
    assert_eq!(connect(peer.clone(), true)["type"], "devices");
    let after = read(&a);
    assert_eq!(after["claim"], false);
    assert_eq!(connect(peer.clone(), true)["type"], "devices");
    assert_eq!(read(&a), after);
    assert_eq!(
        devices(&a, json!({"kind":"unpair","peer":peer}))["status"]["peers"],
        json!([])
    );
}

#[test]
fn known_word_waits_on_a_device_without_its_language_and_applies_once_it_arrives() {
    let (directory, a, source) = fixture();
    let profile = directory.path().join("peer");
    let b = RuntimeExecutor::new(
        Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![]).unwrap(),
    );
    let (_, change) = claim_for_first_token(&a, &source);
    let send = |executor: &RuntimeExecutor, request: Value| -> Value {
        serde_json::from_str(&executor.execute(&request.to_string())).unwrap()
    };
    let connect = |b: &RuntimeExecutor, peer: Value| {
        let invite = send(
            &a,
            json!({"type":"devices","command":{"kind":"receive","peer":peer}}),
        );
        let result = send(
            b,
            json!({"type":"devices","command":{"kind":"connect","peer":peer,
            "pin":invite["status"]["pin"],"address":format!("127.0.0.1:{}",invite["status"]["port"])}}),
        );
        assert_eq!(result["type"], "devices", "{result}");
        result["status"].clone()
    };
    assert_eq!(
        send(&a, json!({"type":"change_claim","change":change}))["type"],
        "claim_changed"
    );
    let status = connect(&b, Value::Null);
    assert_eq!(status["conflicts"][0]["kind"], "knowledge");
    assert_eq!(status["conflicts"][0]["reason"], "unavailable");
    let peer = status["peers"][0]["id"].clone();
    drop(b);

    // An app update brings the language; the next sync applies the word that waited.
    let b = RuntimeExecutor::new(english_runtime(&profile).0);
    let status = connect(&b, peer);
    assert_eq!(status["conflicts"], json!([]));
    let known = send(&b, json!({"type":"knowledge","keys":[change.key]}));
    assert_eq!(known["projections"][0]["claim"], true);
}

fn claim_for_first_token(
    executor: &RuntimeExecutor,
    source: &SourceRecord,
) -> (Value, ClaimChange) {
    let analysis: Value = serde_json::from_str(
        &executor.execute(
            &json!({
                "type":"analyze_source","sourceId":source.id,"positionMs":0,
            })
            .to_string(),
        ),
    )
    .unwrap();
    assert_eq!(analysis["type"], "analysis");
    let description: Value = serde_json::from_str(
        &executor.execute(
            &json!({
                "type":"describe_language","packageId":source.package_id,
            })
            .to_string(),
        ),
    )
    .unwrap();
    assert_eq!(description["type"], "language");
    let annotation = &description["description"]["annotationCapability"];
    let target = &analysis["batch"]["cues"][0]["tokens"][0]["targets"][0];
    let projection = analysis["batch"]["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .find(|projection| {
            &projection["key"]["targetId"] == target
                && &projection["key"]["capability"] == annotation
        })
        .unwrap();
    let key: KnowledgeKey = serde_json::from_value(projection["key"].clone()).unwrap();
    (
        analysis,
        ClaimChange {
            key,
            claim: Some(true),
            command_id: "held-claim-receipt".into(),
        },
    )
}

#[test]
fn analysis_projects_current_knowledge_when_claim_commits_before_completion() {
    // Given cached real analysis with untracked, ambiguous lexical alternatives.
    let (_directory, executor, source) = fixture();
    let (before, change) = claim_for_first_token(&executor, &source);
    assert_eq!(before["batch"]["annotations"][0]["status"], "untracked");
    assert!(
        before["batch"]["cues"][0]["tokens"][0]["targets"]
            .as_array()
            .unwrap()
            .len()
            > 1
    );
    // When a normal claim commits between guest return and analysis completion.
    let (claimed, completed) = with_held_guest(
        &executor,
        Request::AnalyzeSource {
            source_id: source.id.clone(),
            position_ms: 0,
        },
        || {
            serde_json::from_str::<Value>(
                &executor.execute(
                    &serde_json::to_string(&Request::ChangeClaim {
                        change: change.clone(),
                    })
                    .unwrap(),
                ),
            )
            .unwrap()
        },
    );
    // Then unchanged tokens reflect one claimed alternative, not a fabricated disambiguation.
    assert_eq!(claimed["type"], "claim_changed");
    assert_eq!(claimed["projection"]["claim"], true);
    assert_eq!(completed["type"], "analysis");
    assert_eq!(completed["batch"]["cues"], before["batch"]["cues"]);
    let key = serde_json::to_value(&change.key).unwrap();
    let projection = completed["batch"]["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .find(|projection| projection["key"] == key)
        .unwrap();
    assert_eq!(projection, &claimed["projection"]);
    assert_eq!(completed["batch"]["annotations"][0]["status"], "mixed");
}

#[test]
fn inspection_projects_claims_committed_after_dictionary_work() {
    let (_directory, executor, source) = fixture();
    let (_, change) = claim_for_first_token(&executor, &source);
    let (claimed, completed) = with_held_guest(
        &executor,
        Request::InspectTarget {
            package_id: source.package_id.clone(),
            target_id: change.key.target_id.clone(),
            expected_revision: None,
        },
        || {
            serde_json::from_str::<Value>(
                &executor.execute(
                    &serde_json::to_string(&Request::ChangeClaim {
                        change: change.clone(),
                    })
                    .unwrap(),
                ),
            )
            .unwrap()
        },
    );
    assert_eq!(claimed["type"], "claim_changed");
    assert_eq!(completed["type"], "entry");
    let key = serde_json::to_value(&change.key).unwrap();
    let projection = completed["knowledge"]["projections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|projection| projection["key"] == key)
        .unwrap();
    assert_eq!(projection, &claimed["projection"]);
    assert_eq!(projection["assessed"], Value::Null);
    assert_eq!(projection["prediction"], Value::Null);
}

#[test]
fn admitted_claim_preserves_receipt_when_source_cancellation_advances() {
    // Given a real target and claim whose guest validation has completed.
    let (directory, executor, source) = fixture();
    let (_analysis, change) = claim_for_first_token(&executor, &source);
    let cancellation = executor.cancellation_handle();
    // When source cancellation occurs before the admitted durable claim commits.
    let ((), completed) = with_held_guest(
        &executor,
        Request::ChangeClaim {
            change: change.clone(),
        },
        || {
            cancellation.fetch_add(1, Ordering::Relaxed);
        },
    );
    // Then the exact command commits once and its retry retains the receipt.
    assert_eq!(completed["type"], "claim_changed");
    assert_eq!(completed["projection"]["claim"], true);
    let replay: Value = serde_json::from_str(
        &executor.execute(
            &serde_json::to_string(&Request::ChangeClaim {
                change: change.clone(),
            })
            .unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(replay, completed);
    let store = ProfileStore::open(&directory.path().join("profile/profile.sqlite3")).unwrap();
    assert_eq!(
        serde_json::to_value(store.knowledge(&[change.key]).unwrap()[0].clone()).unwrap(),
        completed["projection"]
    );
}

#[test]
fn guest_admission_is_nonwaiting_before_runtime_lock_and_metadata_bypasses_it() {
    // Given occupied guest admission, independent foreground work still succeeds.
    let (_directory, executor, source) = fixture();
    let admission = executor.guest.lock().unwrap();
    for (request, expected) in [
        (
            json!({"type":"source_window","sourceId":source.id,"positionMs":26_500}),
            "source",
        ),
        (
            json!({"type":"save_position","sourceId":source.id,"positionMs":1234,"durationMs":40_000}),
            "position_saved",
        ),
        (json!({"type":"knowledge","keys":[]}), "knowledge"),
        (json!({"type":"recent_sources"}), "sources"),
        (json!({"type":"snapshot"}), "snapshot"),
    ] {
        let response: Value =
            serde_json::from_str(&executor.execute(&request.to_string())).unwrap();
        assert_eq!(response["type"], expected);
    }
    let runtime = executor.runtime.lock().unwrap();
    // When another guest request arrives while even Runtime is unavailable.
    let (before_release, worker, response) = foreground_attempt(
        &executor,
        json!({"type":"analyze_source","sourceId":source.id,"positionMs":0}),
    );
    drop(runtime);
    drop(admission);
    let eventual = worker.join().unwrap();
    drop(response);
    // Then busy is returned without waiting for either occupied owner.
    assert_eq!(eventual["code"], "busy");
    assert_eq!(before_release.unwrap()["code"], "busy");
}

#[test]
fn resumed_caption_analysis_waits_for_guest_capacity() {
    let (_directory, executor, source) = fixture();
    let admission = executor.guest.lock().unwrap();
    let ready = executor.guest.observe_waiter();
    let ticket = executor.begin_bounded_read().unwrap();
    let request = json!({"type":"analyze_source","sourceId":source.id,"positionMs":26_500});
    let executor = Arc::clone(&executor);
    let worker = std::thread::spawn(move || {
        serde_json::from_str::<Value>(&executor.execute_bounded_read(&ticket, &request.to_string()))
            .unwrap()
    });
    let waited = ready.recv_timeout(std::time::Duration::from_secs(2));
    drop(admission);
    let response = worker.join().unwrap();
    assert_eq!(response["type"], "analysis", "{response}");
    waited.expect("caption analysis did not wait for occupied guest capacity");
    assert_eq!(response["batch"]["sourceId"], source.id);
}

#[test]
fn foreground_lookup_waits_for_guest_capacity_without_holding_runtime() {
    // Given occupied guest capacity, a user lookup must not fail as busy merely
    // because background subtitle analysis is still running.
    let (_directory, executor, source) = fixture();
    let admission = executor.guest.lock().unwrap();
    let (before_release, worker, response) = foreground_attempt(
        &executor,
        json!({"type":"describe_language","packageId":source.package_id}),
    );
    // When bounded source reads complete before guest capacity is released.
    let raw: Value = serde_json::from_str(
        &executor.execute(
            &json!({
                "type":"source_window","sourceId":source.id,"positionMs":0,
            })
            .to_string(),
        ),
    )
    .unwrap();
    drop(admission);
    let eventual = worker.join().unwrap();
    drop(response);
    // Then lookup succeeds after capacity returns; raw reads did not wait on it.
    assert_eq!(raw["type"], "source");
    assert!(
        before_release.is_err(),
        "Foreground lookup rejected occupied capacity: {before_release:?}"
    );
    assert_eq!(eventual["type"], "language");
}

#[test]
fn total_admission_rejects_a_fourth_call_and_recovers_after_release_and_errors() {
    // Given all three call permits occupied and Runtime unavailable.
    let (_directory, executor, source) = fixture();
    let mut permits = (0..3)
        .map(|_| executor.admit().unwrap())
        .collect::<Vec<_>>();
    let runtime = executor.runtime.lock().unwrap();
    // When a fourth foreground request arrives.
    let (before_release, worker, response) =
        foreground_attempt(&executor, json!({"type":"snapshot"}));
    drop(runtime);
    let eventual = worker.join().unwrap();
    drop(response);
    // Then it is rejected before Runtime, and releasing capacity works on every exit path.
    assert_eq!(eventual["code"], "busy");
    assert_eq!(before_release.unwrap()["code"], "busy");
    drop(permits.pop());
    for (request, expected) in [
        ("not-json".to_owned(), "invalid_request"),
        (
            json!({"type":"analyze_source","sourceId":"missing","positionMs":0}).to_string(),
            "operation_failed",
        ),
    ] {
        let failed: Value = serde_json::from_str(&executor.execute(&request)).unwrap();
        assert_eq!(failed["code"], expected);
    }
    let available: Value = serde_json::from_str(
        &executor.execute(
            &json!({
                "type":"source_window","sourceId":source.id,"positionMs":26_500,
            })
            .to_string(),
        ),
    )
    .unwrap();
    assert_eq!(available["type"], "source");
    assert_eq!(available["window"]["totalCues"], 40);
}
