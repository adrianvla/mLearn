use super::*;
use mlearn_core::Tap;

#[test]
fn a_pin_guards_the_history_and_a_reconnect_sends_only_what_is_new() {
    let (directory, a, source) = fixture();
    let (_, tap) = tap_on_first_word(&a, &source);
    let b = RuntimeExecutor::new(english_runtime(&directory.path().join("peer")).0);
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
    let mut tap = json!({"type":"tap","tap":tap});
    assert_eq!(send(&a, tap.clone())["type"], "item");
    assert_eq!(connect(Value::Null, false)["type"], "error");
    let link = tap["tap"]["link"].clone();
    let read = |e: &RuntimeExecutor| {
        let query = json!({"link":link,"after":null});
        send(e, json!({"type":"evidence","query":query}))["page"].clone()
    };
    assert_eq!(read(&b)["state"], "untracked");
    let first = connect(Value::Null, true);
    assert_eq!(first["type"], "devices", "{first}");
    assert_eq!(read(&b)["state"], "known");
    let peer = first["status"]["peers"][0]["id"].clone();
    tap["tap"]["commandId"] = "second".into();
    tap["tap"]["said"] = "unknown".into();
    assert_eq!(send(&b, tap)["type"], "item");
    assert_eq!(connect(peer.clone(), true)["type"], "devices");
    let after = read(&a);
    assert_eq!(after["state"], "unknown");
    assert_eq!(after["items"].as_array().unwrap().len(), 2);
    assert_eq!(connect(peer.clone(), true)["type"], "devices");
    assert_eq!(read(&a), after);
    assert_eq!(
        devices(&a, json!({"kind":"unpair","peer":peer}))["status"]["peers"],
        json!([])
    );
}

#[test]
fn a_tap_counts_on_a_device_that_does_not_have_the_language_yet() {
    let (directory, a, source) = fixture();
    let (_, tap) = tap_on_first_word(&a, &source);
    let profile = directory.path().join("peer");
    let b = RuntimeExecutor::new(
        Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![]).unwrap(),
    );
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
    let link = tap.link.clone();
    assert_eq!(send(&a, json!({"type":"tap","tap":tap}))["type"], "item");
    let status = connect(&b, Value::Null);
    assert_eq!(status["conflicts"], json!([]));
    let query = json!({"link":link,"after":null});
    let read = json!({"type":"evidence","query":query});
    assert_eq!(send(&b, read.clone())["page"]["state"], "known");
    drop(b);

    // An app update brings the language; nothing has to be sent again.
    let b = RuntimeExecutor::new(english_runtime(&profile).0);
    assert_eq!(send(&b, read)["page"]["state"], "known");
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
    let word = &analysis["batch"]["cues"][0]["tokens"][0]["content"]["candidates"][0];
    let tap = json!({
        "commandId": "held-tap", "link": word["link"], "said": "known", "environment": "watch",
        "cue": [], "minutesEast": 60,
        "thing": {"place": [0, 1], "candidates": [word], "scaffolds": []},
        "met": {"packageId": source.package_id, "expectedRevision": null,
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
    assert_eq!(tapped["type"], "item", "{tapped}");
    assert_eq!(completed["batch"]["cues"], before["batch"]["cues"]);
    assert_eq!(completed["batch"]["annotations"][0]["status"], "known");
}

#[test]
fn a_look_up_shows_a_tap_that_was_saved_while_it_ran() {
    let (_directory, executor, source) = fixture();
    let (_, tap) = tap_on_first_word(&executor, &source);
    let request = Request::LookUp {
        met: tap.met.clone(),
    };
    let (tapped, completed) = with_held_guest(&executor, request, || {
        send(&executor, &Request::Tap { tap })
    });
    assert_eq!(completed["type"], "item", "{completed}");
    assert_eq!(completed["item"]["states"][0]["state"], "known");
    assert_eq!(completed["item"]["states"], tapped["item"]["states"]);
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
    assert_eq!(completed["type"], "item", "{completed}");
    assert_eq!(send(&executor, &request), completed);
    let store = ProfileStore::open(&directory.path().join("profile/profile.sqlite3")).unwrap();
    let states = store.link_states(&[tap.link]).unwrap();
    assert_eq!(states, [mlearn_core::history::KnowledgeState::Known]);
}

#[test]
fn what_fills_in_the_page_waits_for_the_guest_and_metadata_bypasses_it() {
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
        (json!({"type":"plan_goals"}), "plan_goals"),
        (json!({"type":"recent_sources"}), "sources"),
        (json!({"type":"snapshot"}), "snapshot"),
    ] {
        let response: Value =
            serde_json::from_str(&executor.execute(&request.to_string())).unwrap();
        assert_eq!(response["type"], expected);
    }
    let runtime = executor.runtime.lock().unwrap();
    // When words of the page are asked for meanwhile, while even Runtime is unavailable.
    let (before_release, worker, response) = foreground_attempt(
        &executor,
        json!({"type":"item_summaries","packageId":source.package_id,"packageRevision":"","words":[]}),
    );
    drop(runtime);
    drop(admission);
    let eventual = worker.join().unwrap();
    drop(response);
    // Then they are not refused, and get their own answer once it is their turn.
    assert!(before_release.is_err(), "refused: {before_release:?}");
    assert_ne!(eventual["failure"]["kind"], "busy", "{eventual}");
}

#[test]
fn what_fills_in_the_page_is_told_that_the_core_is_busy_once_its_time_is_up() {
    let (_directory, mut executor, source) = fixture();
    Arc::get_mut(&mut executor).unwrap().patience = std::time::Duration::ZERO;
    let _admission = executor.guest.lock().unwrap();
    let asked = json!({"type":"item_summaries","packageId":source.package_id,"packageRevision":"","words":[]});
    let answer: Value = serde_json::from_str(&executor.execute(&asked.to_string())).unwrap();
    assert_eq!(answer["failure"]["kind"], "busy");
}

#[test]
fn resumed_caption_analysis_waits_for_guest_capacity() {
    let (_directory, executor, source) = fixture();
    let admission = executor.guest.lock().unwrap();
    let ready = executor.guest.observe_waiter();
    let request = json!({"type":"analyze_source","sourceId":source.id,"positionMs":26_500});
    let executor = Arc::clone(&executor);
    let worker = std::thread::spawn(move || {
        serde_json::from_str::<Value>(&executor.execute(&request.to_string())).unwrap()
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
fn a_fourth_call_waits_for_a_place_and_every_way_out_gives_one_back() {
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
    drop(permits.pop());
    let eventual = worker.join().unwrap();
    drop(response);
    // Then it waits, is served once a place is free, and every way out gives its place back.
    assert!(before_release.is_err(), "refused: {before_release:?}");
    assert_eq!(eventual["type"], "snapshot", "{eventual}");
    for (request, expected) in [
        ("not-json".to_owned(), "declined"),
        (
            json!({"type":"analyze_source","sourceId":"missing","positionMs":0}).to_string(),
            "bug",
        ),
    ] {
        let failed: Value = serde_json::from_str(&executor.execute(&request)).unwrap();
        assert_eq!(failed["failure"]["kind"], expected);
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
