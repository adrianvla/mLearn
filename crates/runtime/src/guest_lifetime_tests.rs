use super::*;
use mlearn_core::{ClaimChange, KnowledgeKey, Tap};

#[test]
fn device_pin_guards_claims_and_reconnect_replays_only_new_receipts() {
    let (directory, a, _) = fixture();
    let b = RuntimeExecutor::new(english_runtime(&directory.path().join("peer")).0);
    let mut change = old_claim();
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
    let (directory, a, _) = fixture();
    let profile = directory.path().join("peer");
    let b = RuntimeExecutor::new(
        Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![]).unwrap(),
    );
    let change = old_claim();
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

/// What an older device sends about "child". It goes when devices exchange events.
fn old_claim() -> ClaimChange {
    ClaimChange {
        key: KnowledgeKey {
            package_id: "org.mlearn.english".into(),
            target_id: "wn30:n:09917593:child".into(),
            capability: "org.mlearn.english:meaning".into(),
        },
        claim: Some(true),
        command_id: "first".into(),
    }
}

fn send(executor: &RuntimeExecutor, request: &Request) -> Value {
    let request = serde_json::to_string(request).unwrap();
    serde_json::from_str(&executor.execute(&request)).unwrap()
}

/// The analysed source, and a tap on its first word.
fn tap_on_first_word(executor: &RuntimeExecutor, source: &SourceRecord) -> (Value, Tap) {
    let request = Request::AnalyzeSource {
        source_id: source.id.clone(),
        position_ms: 0,
    };
    let analysis = send(executor, &request);
    assert_eq!(analysis["type"], "analysis", "{analysis}");
    let word = &analysis["batch"]["cues"][0]["tokens"][0]["words"][0];
    let tap = json!({
        "commandId": "held-tap", "link": word["link"], "said": "known", "at": "watch",
        "cue": [], "aid": [], "minutesEast": 60,
        "word": {"packageId": source.package_id, "expectedRevision": null,
            "item": word["item"], "seen": word["seen"]},
    });
    let tap = serde_json::from_value(tap).unwrap();
    (analysis, tap)
}

#[test]
fn a_text_shows_a_tap_that_was_saved_while_it_was_analysed() {
    let (_directory, executor, source) = fixture();
    let (before, tap) = tap_on_first_word(&executor, &source);
    assert_eq!(before["batch"]["annotations"][0]["status"], "untracked");
    let request = Request::AnalyzeSource {
        source_id: source.id.clone(),
        position_ms: 0,
    };
    let (tapped, completed) = with_held_guest(&executor, request, || {
        send(&executor, &Request::Tap { tap })
    });
    assert_eq!(tapped["type"], "word", "{tapped}");
    assert_eq!(completed["batch"]["cues"], before["batch"]["cues"]);
    assert_eq!(completed["batch"]["annotations"][0]["status"], "known");
}

#[test]
fn a_look_up_shows_a_tap_that_was_saved_while_it_ran() {
    let (_directory, executor, source) = fixture();
    let (_, tap) = tap_on_first_word(&executor, &source);
    let request = Request::LookUp {
        word: tap.word.clone(),
    };
    let (tapped, completed) = with_held_guest(&executor, request, || {
        send(&executor, &Request::Tap { tap })
    });
    assert_eq!(completed["type"], "word", "{completed}");
    assert_eq!(completed["word"]["states"][0]["state"], "known");
    assert_eq!(completed["word"]["states"], tapped["word"]["states"]);
}

#[test]
fn a_tap_is_saved_once_although_its_source_was_closed() {
    let (directory, executor, source) = fixture();
    let (_, tap) = tap_on_first_word(&executor, &source);
    let request = Request::Tap { tap: tap.clone() };
    let cancellation = executor.cancellation_handle();
    let ((), completed) = with_held_guest(&executor, request.clone(), || {
        cancellation.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(completed["type"], "word", "{completed}");
    assert_eq!(send(&executor, &request), completed);
    let store = ProfileStore::open(&directory.path().join("profile/profile.sqlite3")).unwrap();
    let states = store.link_states(&[tap.link]).unwrap();
    assert_eq!(states, [mlearn_core::history::KnowledgeState::Known]);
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
