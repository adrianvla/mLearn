#[path = "support/review.rs"]
mod support;
use mlearn_core::*;
use mlearn_storage::{
    EntryKind, ExchangeOutcome, ExchangeRecord, ExchangeText, JournalEntry, KnowledgeImport,
    KnowledgeImportKind, ProfileStore, device_messages,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::*;

const SECRET: [u8; 32] = [3; 32];

fn paired(dir: &tempfile::TempDir, name: &str) -> (ProfileStore, String) {
    let store = ProfileStore::open(&dir.path().join(name)).unwrap();
    let peer = format!("{:x}", Sha256::digest(SECRET));
    store.pair_device(&peer, &SECRET, name == "b").unwrap();
    (store, peer)
}

fn deliver(to: &mut ProfileStore, peer: &str, entries: &[JournalEntry]) {
    for entry in entries {
        if entry.kind == EntryKind::Claim {
            to.admit_claim(&entry.claim().unwrap(), Some((entry.clock, peer)))
                .unwrap();
        } else {
            to.receive_entry(peer, entry).unwrap();
        }
    }
}

fn sync(from: &mut ProfileStore, to: &mut ProfileStore, peer: &str) -> Vec<JournalEntry> {
    let mut sent = Vec::new();
    loop {
        let (end, batch) = from.device_batch(peer, false, true).unwrap();
        if batch.is_empty() {
            return sent;
        }
        for message in device_messages(&batch).unwrap() {
            assert!(message.len() + 16 <= 262_144, "a message the peer refuses");
            for value in serde_json::from_slice::<Vec<Value>>(&message).unwrap() {
                if value["kind"] != "piece" {
                    deliver(to, peer, &[serde_json::from_value(value).unwrap()]);
                } else if let Some((id, entry)) = to.receive_piece(peer, &value).unwrap() {
                    deliver(to, peer, &[serde_json::from_value(entry).unwrap()]);
                    to.forget_pieces(peer, &id).unwrap();
                }
            }
        }
        from.acknowledge_device(peer, end, false).unwrap();
        sent.extend(batch);
    }
}

fn state(store: &ProfileStore, capability: &str) -> (Option<bool>, Option<bool>, String) {
    let projection = store.knowledge(&[key(capability)]).unwrap().remove(0);
    (projection.claim, projection.assessed, projection.status)
}

fn edit(store: &mut ProfileStore, id: &MaterialId, command: &str, notes: &str) {
    let material = store.material(id).unwrap();
    store
        .update_material(&MaterialEdit {
            command_id: command.into(),
            id: id.clone(),
            expected_revision: material.revision,
            content: MaterialContent {
                notes: notes.into(),
                ..material.content
            },
            excluded: false,
            media_imports: vec![],
        })
        .unwrap();
}

#[test]
fn review_paused_on_one_device_resumes_on_the_other_without_double_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let item = admission(&mut a, "authored");
    let session = start(
        &mut a,
        "session",
        std::slice::from_ref(&item),
        practice(std::slice::from_ref(&item)),
    );
    let session = reveal(&mut a, &session, "reveal");
    let paused = a
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&session, "pause"),
            },
            101,
        )
        .unwrap()
        .session;
    let sent_a = sync(&mut a, &mut b, &peer);
    assert!(sent_a.iter().any(|e| e.kind == EntryKind::ReviewStart));
    assert_eq!(
        b.material(&material_id(&item)).unwrap(),
        a.material(&material_id(&item)).unwrap()
    );
    assert_eq!(b.review_session(&paused.id).unwrap(), paused);

    let resumed = b
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&paused, "resume"),
            },
            103,
        )
        .unwrap()
        .session;
    let finished = submit(&mut b, &resumed, "submit");
    let sent_b = sync(&mut b, &mut a, &peer);
    assert_eq!(a.review_session(&finished.id).unwrap(), finished);
    let evidence = |store: &ProfileStore| state(store, "meaning");
    assert_eq!(evidence(&a).1, Some(true));
    assert_eq!(evidence(&a), evidence(&b));

    // Redelivering everything changes nothing and records no conflict.
    deliver(&mut b, &peer, &sent_a);
    deliver(&mut a, &peer, &sent_b);
    assert_eq!(b.review_session(&finished.id).unwrap(), finished);
    assert_eq!(evidence(&a), evidence(&b));
    assert!(a.device_conflicts().unwrap().is_empty());
    assert!(b.device_conflicts().unwrap().is_empty());
}

#[test]
fn offline_removal_beats_concurrent_edit_and_never_resurrects() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let removed = material_id(&admission(&mut a, "removed"));
    let shared = material_id(&admission(&mut a, "shared"));
    sync(&mut a, &mut b, &peer);

    // Offline: A edits what B removes; both edit the shared item.
    edit(&mut a, &removed, "a-edit-removed", "kept?");
    let revision = b.material(&removed).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove".into(),
        id: removed.clone(),
        expected_revision: revision,
    })
    .unwrap();
    edit(&mut a, &shared, "a-edit", "from a");
    edit(&mut b, &shared, "b-edit", "from b");
    sync(&mut a, &mut b, &peer);
    sync(&mut b, &mut a, &peer);

    for store in [&a, &b] {
        assert!(store.material(&removed).is_err(), "removal resurrected");
    }
    assert_eq!(
        a.material(&shared).unwrap().content.notes,
        b.material(&shared).unwrap().content.notes
    );
    // The superseded shared edit, plus the removed item's lost edit listed on both devices.
    let conflicts = [a.device_conflicts().unwrap(), b.device_conflicts().unwrap()].concat();
    assert_eq!(conflicts.len(), 3, "{conflicts:?}");
    assert!(conflicts.iter().all(|c| (c.kind, c.reason)
        == (
            DeviceConflictKind::Material,
            DeviceConflictReason::Superseded
        )));

    // Only an explicit re-create brings the phrase back, as a new item on both devices.
    let recreated = material_id(&admission(&mut b, "removed again"));
    sync(&mut b, &mut a, &peer);
    assert_ne!(recreated, removed);
    assert!(a.material(&recreated).is_ok());
    assert!(a.material(&removed).is_err());
}

#[test]
fn edit_lost_to_offline_removal_is_listed_on_both_devices() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let id = material_id(&admission(&mut a, "river"));
    sync(&mut a, &mut b, &peer);

    edit(&mut a, &id, "a-edit", "offline notes");
    let revision = b.material(&id).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove".into(),
        id: id.clone(),
        expected_revision: revision,
    })
    .unwrap();
    sync(&mut b, &mut a, &peer);
    sync(&mut a, &mut b, &peer);

    for store in [&a, &b] {
        assert!(store.material(&id).is_err(), "removal resurrected");
        let conflicts = store.device_conflicts().unwrap();
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!(
            (conflicts[0].kind, conflicts[0].reason),
            (
                DeviceConflictKind::Material,
                DeviceConflictReason::Superseded
            )
        );
    }

    // An edit the remover had already seen is not a conflict.
    let seen = material_id(&admission(&mut a, "harbour"));
    edit(&mut a, &seen, "a-edit-seen", "seen");
    sync(&mut a, &mut b, &peer);
    let revision = b.material(&seen).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove-seen".into(),
        id: seen,
        expected_revision: revision,
    })
    .unwrap();
    sync(&mut b, &mut a, &peer);
    assert_eq!(a.device_conflicts().unwrap().len(), 1);
    assert_eq!(b.device_conflicts().unwrap().len(), 1);
}

#[test]
fn concurrent_claims_keep_the_newest_and_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let change = |id: &str, claim| ClaimChange {
        key: key("reading"),
        command_id: id.into(),
        claim,
    };
    a.change_claim(&change("first", Some(true))).unwrap();
    sync(&mut a, &mut b, &peer);
    a.change_claim(&change("a-unknown", Some(false))).unwrap();
    b.change_claim(&change("b-clear", None)).unwrap();
    sync(&mut a, &mut b, &peer);
    sync(&mut b, &mut a, &peer);
    let reading = state(&a, "reading");
    assert_eq!(reading, state(&b, "reading"));
    // Equal clocks: the larger command identity wins on both devices.
    assert_eq!(reading.0, None);

    drop(a);
    let mut a = ProfileStore::open(&dir.path().join("a")).unwrap();
    assert_eq!(a.device_key(&peer).unwrap(), (SECRET.to_vec(), false));
    assert!(
        a.change_claim(&change("first", Some(false))).is_err(),
        "command identity reused"
    );
    a.change_claim(&change("first", Some(true))).unwrap();
    assert_eq!(state(&a, "reading"), reading);

    let (_, batch) = a.device_batch(&peer, false, true).unwrap();
    assert!(batch.is_empty(), "nothing new to send after restart");
    let mut forged = JournalEntry {
        kind: EntryKind::Claim,
        command_id: "other".into(),
        payload: serde_json::to_value(change("b-clear", None)).unwrap(),
        clock: 1,
    };
    assert!(forged.claim().is_err());
    forged.command_id = "b-clear".into();
    assert!(forged.claim().is_ok());

    a.unpair_device(&peer).unwrap();
    assert!(a.device_key(&peer).is_err());
    assert!(a.device_peers().unwrap().is_empty());
}

#[test]
fn one_card_reviewed_on_both_devices_apart_does_not_stop_later_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let item = admission(&mut a, "shared card");
    sync(&mut a, &mut b, &peer);

    // Apart: each device reviews the same due card in its own session, then marks a word.
    let mut finished = Vec::new();
    for (store, name) in [(&mut a, "a"), (&mut b, "b")] {
        let session = start(
            store,
            name,
            std::slice::from_ref(&item),
            ReviewMode::Finite { limit: 1 },
        );
        let session = reveal(store, &session, &format!("{name}-reveal"));
        finished.push(submit(store, &session, &format!("{name}-submit")));
        store
            .change_claim(&ClaimChange {
                key: key(&format!("after-{name}")),
                command_id: format!("{name}-claim"),
                claim: Some(true),
            })
            .unwrap();
    }
    sync(&mut a, &mut b, &peer);
    sync(&mut b, &mut a, &peer);

    for store in [&a, &b] {
        assert_eq!(
            state(store, "after-a").0,
            Some(true),
            "a change behind the review was lost"
        );
        assert_eq!(
            state(store, "after-b").0,
            Some(true),
            "a change behind the review was lost"
        );
        for session in &finished {
            assert_eq!(
                &store.review_session(&session.id).unwrap(),
                session,
                "an answer did not arrive"
            );
        }
        assert!(store.device_conflicts().unwrap().is_empty());
    }
}

#[test]
fn undo_and_correction_of_a_refused_answer_never_touch_the_other_devices_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let item = admission(&mut a, "open question");
    let session = start(
        &mut a,
        "session",
        std::slice::from_ref(&item),
        practice(std::slice::from_ref(&item)),
    );
    let open = reveal(&mut a, &session, "reveal");
    sync(&mut a, &mut b, &peer);

    // Apart: both answer the same open question; B then takes its own answer back and corrects it.
    let answered = submit(&mut a, &open, "a-submit");
    let refused = submit(&mut b, &open, "b-submit");
    let undone = b
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&refused, "b-undo"),
            },
            103,
        )
        .unwrap()
        .session;
    sync(&mut b, &mut a, &peer);
    assert_eq!(
        a.review_session(&answered.id).unwrap(),
        answered,
        "B's Undo removed A's answer"
    );
    assert_eq!(state(&a, "meaning").1, Some(true));

    b.review_apply(
        &ReviewCommand::Correct {
            mutation: mutation(&undone, "b-correct"),
            response: response(&undone, Some(AttemptQuality::Fluent)),
        },
        104,
    )
    .unwrap();
    sync(&mut b, &mut a, &peer);
    assert_eq!(
        a.review_session(&answered.id).unwrap(),
        answered,
        "B's correction changed A's answer"
    );
}

/// A typed task answered and checked on this device, then submitted.
fn checked_session(store: &mut ProfileStore, name: &str) -> ReviewSession {
    let mut item = admission(store, name);
    item.task = Some(TaskContract {
        revision: 1,
        response_spec: ResponseSpec::TypedText { max_bytes: 2048 },
        validator_id: Some("package:finite".into()),
        answer_supplied: item
            .probe
            .targets
            .iter()
            .filter_map(|row| row.key.clone())
            .collect(),
        attribution: "Original test content".into(),
        limitations: "Finite validation fixture".into(),
    });
    let session = start(
        store,
        name,
        std::slice::from_ref(&item),
        practice(std::slice::from_ref(&item)),
    );
    let output = ValidationOutput {
        contract_version: 1,
        task_id: item.probe.id.clone(),
        task_revision: 1,
        validator_id: "package:finite".into(),
        outcomes: [
            ("meaning", ValidationResult::Accepted),
            ("reading", ValidationResult::Rejected),
        ]
        .map(|(target, result)| ValidationOutcome {
            target_id: target.into(),
            result,
            reason: "finite_match".into(),
        })
        .into(),
    };
    let captured = store
        .review_capture(
            &ReviewCommand::CaptureResponse {
                mutation: mutation(&session, &format!("{name}-capture")),
                encounter_id: session.encounter.as_ref().unwrap().id.clone(),
                response: TaskResponse::TypedText {
                    text: "  raw ANSWER  ".into(),
                },
            },
            &output,
        )
        .unwrap()
        .session;
    let revealed = reveal(store, &captured, &format!("{name}-reveal"));
    let capture = revealed.encounter.as_ref().unwrap().capture.clone();
    let mut graded = response(&revealed, Some(AttemptQuality::Fluent));
    graded.capture_id = capture.map(|capture| capture.id);
    store
        .review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(&revealed, &format!("{name}-submit")),
                response: graded,
            },
            102,
        )
        .unwrap()
        .session
}

#[test]
fn a_checked_answer_arrives_with_its_result_and_identity() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let finished = checked_session(&mut a, "typed");
    sync(&mut a, &mut b, &peer);
    assert_eq!(b.review_session(&finished.id).unwrap(), finished);
    for capability in ["meaning", "reading"] {
        assert_eq!(state(&b, capability), state(&a, capability));
    }
    assert!(b.device_conflicts().unwrap().is_empty());
    let captures = |name: &str| {
        rusqlite::Connection::open(dir.path().join(name))
            .unwrap()
            .query_row(
                "SELECT id||command_id||response||outcome||conditions FROM review_captures",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
    };
    assert_eq!(captures("b"), captures("a"));
    // A second delivery adds nothing, and the answer can still be taken back on the other device.
    let undone = b
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&finished, "b-undo"),
            },
            103,
        )
        .unwrap()
        .session;
    sync(&mut b, &mut a, &peer);
    assert_eq!(a.review_session(&finished.id).unwrap(), undone);
}

#[test]
fn a_large_practice_travels_in_pieces_and_waits_for_a_peer_on_the_previous_version() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let items: Vec<_> = (0..128)
        .map(|index| {
            let mut item = admission(&mut a, &format!("言葉 {index}"));
            item.source.as_mut().unwrap().text = "\"長い段落\" ".repeat(120);
            item
        })
        .collect();
    let session = start(&mut a, "large", &items, practice(&items));
    let revealed = reveal(&mut a, &session, "large-reveal");
    let answered = submit(&mut a, &revealed, "large-submit");
    let checked = checked_session(&mut a, "typed");
    a.change_claim(&ClaimChange {
        key: key("after"),
        command_id: "after".into(),
        claim: Some(true),
    })
    .unwrap();

    // The previous version gets everything it can read, and nothing it would refuse.
    let mut old = Vec::new();
    loop {
        let (end, batch) = a.device_batch(&peer, false, false).unwrap();
        if batch.is_empty() {
            break;
        }
        let messages = device_messages(&batch).unwrap();
        assert_eq!(messages.len(), 1);
        a.acknowledge_device(&peer, end, false).unwrap();
        old.extend(batch);
    }
    assert!(old.iter().any(|entry| entry.command_id == "after"));
    assert_eq!(
        old.iter()
            .filter(|entry| entry.kind == EntryKind::MaterialPut)
            .count(),
        129
    );
    assert!(
        old.iter().all(|entry| {
            !entry.payload.to_string().contains("large")
                && entry.payload.get("output").is_none()
                && !entry.command_id.starts_with("typed-")
        }),
        "an entry the previous version refuses, or one that depends on it, was sent"
    );
    deliver(&mut b, &peer, &old);

    // After the update the withheld entries follow, whole and once.
    sync(&mut a, &mut b, &peer);
    for expected in [&answered, &checked] {
        assert_eq!(&b.review_session(&expected.id).unwrap(), expected);
    }
    assert!(b.device_conflicts().unwrap().is_empty());
    assert!(sync(&mut a, &mut b, &peer).is_empty());
    let left: i64 = rusqlite::Connection::open(dir.path().join("b"))
        .unwrap()
        .query_row("SELECT count(*) FROM device_pieces", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

fn import_item(store: &mut ProfileStore, origin: &str) -> (ExchangeOutcome, MaterialId) {
    import_as(store, origin, None)
}

fn import_as(
    store: &mut ProfileStore,
    origin: &str,
    material_id: Option<MaterialId>,
) -> (ExchangeOutcome, MaterialId) {
    let (outcome, id, _) = store
        .import_exchange_record(
            &ExchangeRecord {
                origin: origin.into(),
                format: ExchangeFormat::Anki,
                material_id,
                content: MaterialContent {
                    package_id: "package".into(),
                    target_id: None,
                    package_revision: None,
                    sense: None,
                    phrase: origin.into(),
                    reading: "".into(),
                    meaning: "imported".into(),
                    context: "".into(),
                    notes: "".into(),
                    examples: vec![],
                    source: None,
                    attachments: vec![],
                },
                text: ExchangeText::default(),
                media_imports: vec![],
                payload: json!({}),
                peer_modified: None,
                linked: vec![],
                reviews: vec![],
                membership: None,
                now_ms: 2000,
            },
            &[],
        )
        .unwrap();
    (outcome, id)
}

fn imported_word(target: &str, origin: &str, known: bool, at_ms: i64) -> KnowledgeImport {
    KnowledgeImport {
        origin: origin.into(),
        format: ExchangeFormat::MlearnV2,
        language: "en".into(),
        package_id: "package".into(),
        word: Some(target.into()),
        kind: KnowledgeImportKind::Assertion,
        status: Some(if known {
            ImportedKnowledgeStatus::Known
        } else {
            ImportedKnowledgeStatus::Unknown
        }),
        at_ms: Some(at_ms),
        seen: None,
        capability: "meaning".into(),
        targets: vec![target.into()],
        payload: json!({"claim": known}),
    }
}

#[test]
fn imported_items_and_words_reach_the_other_device_as_imported() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let word = |target: &str| KnowledgeKey {
        target_id: target.into(),
        ..key("meaning")
    };
    let (_, before) = import_item(&mut a, "before the update");
    a.import_knowledge(&imported_word("plain", "a:plain", true, 5), 10)
        .unwrap();
    drop(a);
    // The previous version imported without telling the journal and had none of the new tables.
    let db = rusqlite::Connection::open(dir.path().join("a")).unwrap();
    db.execute_batch(
        "DELETE FROM device_journal; DROP TABLE device_held; DROP TABLE device_parted;
         DROP TABLE device_pieces; DROP TABLE device_current; DROP TABLE device_withheld;
         DROP TABLE device_imports;",
    )
    .unwrap();
    drop(db);
    let mut a = ProfileStore::open(&dir.path().join("a")).unwrap();
    let (_, after) = import_item(&mut a, "after the update");

    // Apart: two imports disagree, and the learner corrects another imported word.
    a.import_knowledge(&imported_word("disputed", "a:disputed", true, 100), 10)
        .unwrap();
    b.import_knowledge(&imported_word("disputed", "b:disputed", false, 200), 10)
        .unwrap();
    a.import_knowledge(&imported_word("corrected", "a:corrected", true, 900), 10)
        .unwrap();
    b.change_claim(&ClaimChange {
        key: word("corrected"),
        command_id: "b-corrects".into(),
        claim: Some(false),
    })
    .unwrap();
    // The third exchange offers the other device its own import once more; it changes nothing.
    for _ in 0..2 {
        sync(&mut a, &mut b, &peer);
        sync(&mut b, &mut a, &peer);
    }
    assert!(sync(&mut a, &mut b, &peer).is_empty());

    for id in [&before, &after] {
        assert_eq!(
            b.material(id).unwrap().content,
            a.material(id).unwrap().content
        );
    }
    for store in [&a, &b] {
        let claims: Vec<_> = store
            .knowledge(&[word("plain"), word("disputed"), word("corrected")])
            .unwrap()
            .into_iter()
            .map(|known| (known.claim, known.imported.is_some()))
            .collect();
        assert_eq!(
            claims,
            [(Some(true), true), (Some(false), true), (Some(false), true)]
        );
        assert_eq!(store.knowledge_imports(None, 100).unwrap().len(), 4);
    }

    // Removed, then imported again: the learner's removal stands, here as where it was imported.
    let revision = b.material(&after).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove-imported".into(),
        id: after.clone(),
        expected_revision: revision,
    })
    .unwrap();
    assert_eq!(
        import_item(&mut b, "after the update").0,
        ExchangeOutcome::Reused
    );
    sync(&mut b, &mut a, &peer);
    assert!(a.material(&after).is_err() && b.material(&after).is_err());

    // An archive brings back an item made here and removed: a new item, because the removal of
    // the old one stands on every device.
    let own = material_id(&admission(&mut a, "own"));
    let revision = a.material(&own).unwrap().revision;
    a.remove_material(&MaterialRemove {
        command_id: "a-remove-own".into(),
        id: own.clone(),
        expected_revision: revision,
    })
    .unwrap();
    let (outcome, again) = import_as(&mut a, "archive:own", Some(own.clone()));
    assert_eq!(outcome, ExchangeOutcome::Created);
    assert_ne!(again, own);
    sync(&mut a, &mut b, &peer);
    assert!(b.material(&own).is_err());
    assert!(b.material(&again).is_ok());
}

#[test]
fn a_record_of_an_unknown_kind_is_kept_whole_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut b, peer) = paired(&dir, "b");
    let later =
        json!({"kind": "event", "commandId": "say-1", "payload": {"deep": [1, "二"]}, "clock": 4});
    b.hold_unknown(&peer, &later).unwrap();
    b.hold_unknown(&peer, &later).unwrap();
    drop(b);
    let b = ProfileStore::open(&dir.path().join("b")).unwrap();
    let listed = b.device_conflicts().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].kind, listed[0].reason),
        (DeviceConflictKind::Other, DeviceConflictReason::Newer)
    );
    let db = rusqlite::Connection::open(dir.path().join("b")).unwrap();
    let kept: String = db
        .query_row("SELECT entry FROM device_held", [], |r| r.get(0))
        .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&kept).unwrap(), later);
    let journaled: i64 = db
        .query_row("SELECT count(*) FROM device_journal", [], |r| r.get(0))
        .unwrap();
    assert_eq!(journaled, 0, "the previous version could not send it");
}

#[test]
fn a_refused_session_stays_apart_after_more_than_a_hundred_refusals_and_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let items: Vec<_> = (0..101)
        .map(|index| admission(&mut a, &format!("card {index}")))
        .collect();
    let mut open = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let one = std::slice::from_ref(item);
        let session = start(&mut a, &format!("session-{index}"), one, practice(one));
        open.push(reveal(&mut a, &session, &format!("reveal-{index}")));
    }
    sync(&mut a, &mut b, &peer);
    let mut kept = Vec::new();
    let mut other = Vec::new();
    for (index, session) in open.iter().enumerate() {
        kept.push(submit(&mut a, session, &format!("a-{index}")));
        other.push(submit(&mut b, session, &format!("b-{index}")));
    }
    sync(&mut b, &mut a, &peer);
    drop(a);
    let mut a = ProfileStore::open(&dir.path().join("a")).unwrap();
    // The sessions are finished on both sides; the other device now takes every answer back.
    for (index, session) in other.iter().enumerate() {
        b.review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(session, &format!("b-undo-{index}")),
            },
            103,
        )
        .unwrap();
    }
    sync(&mut b, &mut a, &peer);
    for session in &kept {
        assert_eq!(&a.review_session(&session.id).unwrap(), session);
    }
    assert!(!a.device_conflicts().unwrap().is_empty());
    let aside: i64 = rusqlite::Connection::open(dir.path().join("a"))
        .unwrap()
        .query_row("SELECT count(*) FROM device_held", [], |r| r.get(0))
        .unwrap();
    assert_eq!(aside, 202, "every refused answer and Undo is kept");
}

#[test]
fn a_tap_made_while_an_older_claim_waits_still_wins_when_that_claim_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let (mut b, peer) = paired(&dir, "b");
    let change = |id: &str, claim| ClaimChange {
        key: key("meaning"),
        command_id: id.into(),
        claim: Some(claim),
    };
    let waiting = JournalEntry {
        kind: EntryKind::Claim,
        command_id: "a-known".into(),
        payload: serde_json::to_value(change("a-known", true)).unwrap(),
        clock: 50,
    };
    b.hold_entry(&peer, &waiting, DeviceConflictReason::Unavailable)
        .unwrap();
    // The language arrives, and the learner taps before the waiting claim is tried again.
    b.change_claim(&change("b-unknown", false)).unwrap();
    let (_, _, entry) = b.held_claims().unwrap().remove(0);
    b.admit_claim(&entry.claim().unwrap(), Some((entry.clock, &peer)))
        .unwrap();
    assert_eq!(state(&b, "meaning").0, Some(false));
}

#[test]
fn item_with_a_picture_waits_for_its_file_without_stopping_later_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let picture = AuthoredMedia {
        id: AuthoredMediaId("picture".into()),
        kind: MaterialMediaKind::Image,
        name: "lantern.png".into(),
        mime_type: "image/png".into(),
        byte_length: 68,
    };
    a.register_authored_media(&picture).unwrap();
    let plain = material_id(&admission(&mut a, "lantern"));
    let mut content = a.material(&plain).unwrap().content;
    content.phrase = "lantern with picture".into();
    content.attachments = vec![MaterialAttachment {
        media_id: picture.id.clone(),
        segment: None,
        audio_binding: None,
    }];
    let MaterialWriteResult::Saved { material, .. } = a
        .create_material(&MaterialCreate {
            command_id: "illustrated".into(),
            distinct: true,
            media_imports: vec![],
            content,
        })
        .unwrap()
    else {
        panic!("item was not saved");
    };
    a.change_claim(&ClaimChange {
        key: key("after"),
        command_id: "after".into(),
        claim: Some(true),
    })
    .unwrap();
    sync(&mut a, &mut b, &peer);

    assert_eq!(
        state(&b, "after").0,
        Some(true),
        "a change behind the picture was lost"
    );
    let waiting = b.device_conflicts().unwrap();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(
        (waiting[0].kind, waiting[0].reason),
        (
            DeviceConflictKind::Material,
            DeviceConflictReason::Unavailable
        )
    );

    // The file arrives on this device: the waiting item appears whole and is no longer listed.
    b.register_authored_media(&picture).unwrap();
    assert_eq!(b.material(&material.id).unwrap().content, material.content);
    assert!(b.device_conflicts().unwrap().is_empty());
}
