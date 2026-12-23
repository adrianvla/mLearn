//! Attacks on sync by reviewers who wrote none of it. Each test states what must hold.
#![allow(dead_code)]
#[path = "support/assessment.rs"]
mod asm;
#[path = "support/conversation.rs"]
mod chat;
#[path = "support/collection.rs"]
mod col;
#[path = "support/review.rs"]
mod support;
use mlearn_core::*;
use mlearn_storage::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::panic::{AssertUnwindSafe, catch_unwind};
use support::*;
use tempfile::TempDir;

fn pair(a: &ProfileStore, b: &ProfileStore, n: u8) -> String {
    let secret = [n; 32];
    let id = format!("{:x}", Sha256::digest(secret));
    a.pair_device(&id, &secret, false).unwrap();
    b.pair_device(&id, &secret, true).unwrap();
    id
}
fn open(dir: &TempDir, name: &str) -> ProfileStore {
    ProfileStore::open(&dir.path().join(name)).unwrap()
}
fn two() -> (TempDir, ProfileStore, ProfileStore, String) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (open(&dir, "a"), open(&dir, "b"));
    let peer = pair(&a, &b, 3);
    (dir, a, b, peer)
}

/// One received entry, as the runtime admits it; no language package checks the claim here.
fn admit(to: &mut ProfileStore, peer: &str, entry: &JournalEntry) -> Result<(), StorageError> {
    if to.device_known(entry)? {
        return Ok(());
    }
    if entry.kind == EntryKind::Claim {
        return match to.admit_claim(&entry.claim()?, Some((entry.clock, peer))) {
            Ok(_) => Ok(()),
            Err(_) => to.hold_entry(peer, entry, DeviceConflictReason::Unavailable),
        };
    }
    to.receive_entry(peer, entry)
}

fn receive(to: &mut ProfileStore, peer: &str, message: &[u8]) -> Result<(), StorageError> {
    for value in serde_json::from_slice::<Vec<Value>>(message)? {
        if value["kind"] == "piece" {
            if let Some((id, entry)) = to.receive_piece(peer, &value)? {
                admit(to, peer, &serde_json::from_value(entry)?)?;
                to.forget_pieces(peer, &id)?;
            }
        } else {
            admit(to, peer, &serde_json::from_value(value)?)?;
        }
    }
    Ok(())
}
/// The messages one route would send now, acknowledged as sent.
fn take(from: &ProfileStore, peer: &str, relay: bool, current: bool) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    loop {
        let (end, batch) = from.device_batch(peer, relay, current).unwrap();
        if batch.is_empty() {
            return all;
        }
        all.extend(device_messages(&batch).unwrap());
        from.acknowledge_device(peer, end, relay).unwrap();
    }
}
fn give(to: &mut ProfileStore, peer: &str, messages: &[Vec<u8>]) {
    for message in messages {
        receive(to, peer, message).unwrap();
    }
    to.device_synced(peer).unwrap();
}
fn send(from: &ProfileStore, to: &mut ProfileStore, peer: &str) {
    let messages = take(from, peer, false, true);
    give(to, peer, &messages);
}
fn both(a: &mut ProfileStore, b: &mut ProfileStore, peer: &str) {
    send(a, b, peer);
    send(b, a, peer);
    send(a, b, peer);
}

fn claim(store: &mut ProfileStore, capability: &str, id: &str, claim: Option<bool>) {
    store
        .change_claim(&ClaimChange {
            key: key(capability),
            command_id: id.into(),
            claim,
        })
        .unwrap();
}
fn known(store: &ProfileStore, capability: &str) -> Option<bool> {
    store.knowledge(&[key(capability)]).unwrap()[0].claim
}
fn assessed(store: &ProfileStore, capability: &str) -> Option<bool> {
    store.knowledge(&[key(capability)]).unwrap()[0].assessed
}
fn edit(
    store: &mut ProfileStore,
    id: &MaterialId,
    command: &str,
    change: impl Fn(&mut MaterialContent),
) {
    let material = store.material(id).unwrap();
    let mut content = material.content;
    change(&mut content);
    store
        .update_material(&MaterialEdit {
            command_id: command.into(),
            id: id.clone(),
            expected_revision: material.revision,
            content,
            excluded: false,
            media_imports: vec![],
        })
        .unwrap();
}
fn remove(store: &mut ProfileStore, id: &MaterialId, command: &str) {
    let revision = store.material(id).unwrap().revision;
    store
        .remove_material(&MaterialRemove {
            command_id: command.into(),
            id: id.clone(),
            expected_revision: revision,
        })
        .unwrap();
}
fn answer(
    store: &mut ProfileStore,
    session: &ReviewSession,
    id: &str,
    now: i64,
    quality: AttemptQuality,
) -> ReviewSession {
    let open = store
        .review_apply(
            &ReviewCommand::Reveal {
                mutation: mutation(session, &format!("{id}-reveal")),
                encounter_id: session.encounter.as_ref().unwrap().id.clone(),
            },
            now,
        )
        .unwrap()
        .session;
    store
        .review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(&open, &format!("{id}-submit")),
                response: response(&open, Some(quality)),
            },
            now,
        )
        .unwrap()
        .session
}
fn next(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    store
        .review_next(&mutation(session, id), None, 200)
        .unwrap()
        .session
}
fn studied(
    store: &mut ProfileStore,
    name: &str,
    count: usize,
) -> (ReviewSession, Vec<ReviewAdmission>) {
    let items: Vec<_> = (0..count)
        .map(|i| admission(store, &format!("{name} {i}")))
        .collect();
    (start(store, name, &items, practice(&items)), items)
}
fn session(store: &ProfileStore, id: &ReviewSessionId) -> Option<ReviewSession> {
    store.review_session(id).ok()
}
fn count(dir: &TempDir, name: &str, query: &str) -> i64 {
    Connection::open(dir.path().join(name))
        .unwrap()
        .query_row(query, [], |r| r.get(0))
        .unwrap()
}

fn content(phrase: &str, meaning: &str) -> MaterialContent {
    MaterialContent {
        package_id: "package".into(),
        target_id: None,
        package_revision: None,
        sense: None,
        phrase: phrase.into(),
        reading: "".into(),
        meaning: meaning.into(),
        context: "".into(),
        notes: "".into(),
        examples: vec![],
        source: None,
        attachments: vec![],
    }
}
/// An Anki note, imported as the runtime imports it.
fn import(
    store: &mut ProfileStore,
    origin: &str,
    phrase: &str,
    meaning: &str,
    modified: i64,
) -> Result<(ExchangeOutcome, MaterialId), StorageError> {
    store
        .import_exchange_record(
            &ExchangeRecord {
                origin: origin.into(),
                format: ExchangeFormat::Anki,
                material_id: None,
                content: content(phrase, meaning),
                text: ExchangeText {
                    phrase: phrase.into(),
                    meaning: Some(meaning.into()),
                    ..ExchangeText::default()
                },
                media_imports: vec![],
                payload: json!({}),
                peer_modified: Some(modified),
                linked: vec![],
                reviews: vec![],
                membership: None,
                now_ms: 2000,
            },
            &[],
        )
        .map(|(outcome, id, _)| (outcome, id))
}
fn word(target: &str, origin: &str, known: bool, at: i64) -> KnowledgeImport {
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
        at_ms: Some(at),
        seen: None,
        capability: "meaning".into(),
        targets: vec![target.into()],
        payload: json!({"claim": known}),
    }
}
fn word_claim(store: &ProfileStore, target: &str) -> Option<bool> {
    store
        .knowledge(&[KnowledgeKey {
            target_id: target.into(),
            ..key("meaning")
        }])
        .unwrap()[0]
        .claim
}

// ---------------------------------------------------------------- delivery and routes

/// The relay drops the blobs of the first days (its 14-day lifetime); later blobs arrive; then the
/// devices sync directly. Nobody answered anything on B.
#[test]
fn s01_answers_after_an_expired_relay_blob_arrive_by_the_next_direct_sync() {
    let (_dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let expired = take(&a, &peer, true, true);
    assert!(!expired.is_empty());
    let s = next(&mut a, &s, "next-1");
    let s = answer(&mut a, &s, "two", 202, AttemptQuality::Fluent);
    let later = take(&a, &peer, true, true);
    give(&mut b, &peer, &later);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s), "A's answers never reached B");
}

/// The same, with only one blob of the middle missing.
#[test]
fn s01b_a_hole_in_the_middle_of_a_session_is_filled_by_the_next_direct_sync() {
    let (_dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let first = take(&a, &peer, true, true);
    give(&mut b, &peer, &first);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let _expired = take(&a, &peer, true, true);
    let s = next(&mut a, &s, "next-1");
    let s = answer(&mut a, &s, "two", 202, AttemptQuality::Fluent);
    let later = take(&a, &peer, true, true);
    give(&mut b, &peer, &later);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s), "A's answers never reached B");
}

#[test]
fn s02_relay_and_direct_mixed_with_redelivery_apply_once() {
    let (dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let blobs = take(&a, &peer, true, true);
    let s = next(&mut a, &s, "next-1");
    let s = answer(&mut a, &s, "two", 202, AttemptQuality::Fluent);
    send(&a, &mut b, &peer);
    give(&mut b, &peer, &blobs);
    give(&mut b, &peer, &blobs);
    let rest = take(&a, &peer, true, true);
    give(&mut b, &peer, &rest);
    assert_eq!(session(&b, &s.id), Some(s));
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM review_attempts"), 2);
    assert!(b.device_conflicts().unwrap().is_empty());
}

/// Items, removals and claims delivered one by one, backwards and twice, end the same everywhere.
#[test]
fn s03_reordered_items_removals_and_claims_converge_on_three_devices() {
    let dir = tempfile::tempdir().unwrap();
    let mut stores = [open(&dir, "a"), open(&dir, "b"), open(&dir, "c")];
    let shared = material_id(&admission(&mut stores[0], "shared"));
    let gone = material_id(&admission(&mut stores[0], "gone"));
    let peers = [
        pair(&stores[0], &stores[1], 1),
        pair(&stores[1], &stores[2], 2),
        pair(&stores[2], &stores[0], 3),
    ];
    let [a, b, c] = &mut stores;
    both(a, b, &peers[0]);
    both(b, c, &peers[1]);
    for (name, store) in [("a", &mut *a), ("b", &mut *b), ("c", &mut *c)] {
        edit(store, &shared, &format!("{name}-edit"), |v| {
            v.notes = name.into()
        });
        claim(store, "word", &format!("{name}-claim"), Some(name != "b"));
    }
    remove(b, &gone, "b-remove");
    edit(c, &gone, "c-edit-gone", |v| v.notes = "late".into());
    let mut backwards = |from: &ProfileStore, to: &mut ProfileStore, peer: &str| {
        let mut entries: Vec<Value> = take(from, peer, false, true)
            .iter()
            .flat_map(|m| serde_json::from_slice::<Vec<Value>>(m).unwrap())
            .collect();
        entries.reverse();
        entries.extend(entries.clone());
        for entry in entries {
            receive(to, peer, &serde_json::to_vec(&[entry]).unwrap()).unwrap();
        }
    };
    for _ in 0..3 {
        backwards(a, b, &peers[0]);
        backwards(b, c, &peers[1]);
        backwards(c, a, &peers[2]);
        backwards(b, a, &peers[0]);
        backwards(c, b, &peers[1]);
        backwards(a, c, &peers[2]);
    }
    let notes = |s: &ProfileStore| s.material(&shared).unwrap().content.notes;
    assert_eq!((notes(a), known(a, "word")), (notes(b), known(b, "word")));
    assert_eq!((notes(b), known(b, "word")), (notes(c), known(c, "word")));
    assert!([&*a, &*b, &*c].iter().all(|s| s.material(&gone).is_err()));
}

// ---------------------------------------------------------------- clocks

/// The busy device marks the word first; the other device marks it afterwards.
#[test]
fn s04_the_later_tap_wins_whatever_each_device_did_before() {
    let (_dir, mut a, mut b, peer) = two();
    for i in 0..10 {
        claim(&mut a, &format!("other {i}"), &format!("a-{i}"), Some(true));
    }
    claim(&mut a, "word", "a-known", Some(true)); // Monday
    claim(&mut b, "word", "b-unknown", Some(false)); // Tuesday
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (known(&a, "word"), known(&b, "word")),
        (Some(false), Some(false)),
        "the earlier tap won"
    );
}

/// A paired device whose journal carries the largest clock must not end sync for this one.
#[test]
fn s05_changes_still_leave_after_a_peer_used_the_last_clock() {
    let (_dir, mut a, mut b, peer) = two();
    let last = JournalEntry {
        kind: EntryKind::Claim,
        command_id: "far".into(),
        payload: serde_json::to_value(ClaimChange {
            key: key("far"),
            command_id: "far".into(),
            claim: Some(true),
        })
        .unwrap(),
        clock: 9_007_199_254_740_991,
    };
    admit(&mut a, &peer, &last).unwrap();
    let id = material_id(&admission(&mut a, "made afterwards"));
    both(&mut a, &mut b, &peer);
    assert!(
        b.material(&id).is_ok(),
        "nothing made on A after that clock can ever reach B"
    );
}

/// Two devices answer one card apart; both must show the later answer as the current one.
#[test]
fn s06_the_later_answer_counts_on_both_devices() {
    let (_dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sa = start(&mut a, "a", one, practice(one));
    let sb = start(&mut b, "b", one, practice(one));
    answer(&mut a, &sa, "a", 1_000, AttemptQuality::Fluent);
    answer(&mut b, &sb, "b", 900_000, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(false), Some(false)),
        "(A, B)"
    );
}

/// Answered on both devices in the same second, the date is still the same on both.
#[test]
fn both_devices_agree_when_a_card_answered_at_the_same_time_is_due() {
    let (_dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sa = start(&mut a, "a", one, ReviewMode::Finite { limit: 1 });
    let sb = start(&mut b, "b", one, ReviewMode::Finite { limit: 1 });
    answer(&mut a, &sa, "a", 1_000, AttemptQuality::Fluent);
    answer(&mut b, &sb, "b", 1_000, AttemptQuality::Struggled);
    both(&mut a, &mut b, &peer);
    assert_eq!(schedule(&a, &item), schedule(&b, &item));
}

/// The same card in scheduled Review: both devices must agree when it is due.
#[test]
fn s07_both_devices_agree_when_a_card_is_due() {
    let (_dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sa = start(&mut a, "a", one, ReviewMode::Finite { limit: 1 });
    let sb = start(&mut b, "b", one, ReviewMode::Finite { limit: 1 });
    answer(&mut a, &sa, "a", 1_000, AttemptQuality::Fluent);
    answer(&mut b, &sb, "b", 5_000, AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    let due = |s: &ProfileStore| schedule(s, &item).map(|v| (v.due_at, v.interval_seconds));
    assert_eq!(due(&a), due(&b), "(due, interval)");
}

// ---------------------------------------------------------------- three devices

/// A and B answer one session apart. C, which answered nothing, hears A first and then B.
#[test]
fn s08_a_third_device_keeps_following_the_branch_it_already_has() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, mut c) = (open(&dir, "a"), open(&dir, "b"), open(&dir, "c"));
    let (ab, bc, ca) = (pair(&a, &b, 1), pair(&b, &c, 2), pair(&c, &a, 3));
    let (s, _) = studied(&mut a, "session", 3);
    both(&mut a, &mut b, &ab);
    let sa = answer(&mut a, &s, "a", 102, AttemptQuality::Fluent);
    answer(&mut b, &s, "b", 103, AttemptQuality::Missed);
    both(&mut a, &mut c, &ca);
    assert_eq!(session(&c, &s.id), Some(sa.clone()));
    both(&mut b, &mut c, &bc);
    assert_eq!(
        session(&c, &s.id),
        Some(sa.clone()),
        "B's branch changed A's"
    );
    let sa = next(&mut a, &sa, "a-next");
    let sa = answer(&mut a, &sa, "a2", 202, AttemptQuality::Fluent);
    both(&mut a, &mut c, &ca);
    assert_eq!(
        session(&c, &s.id),
        Some(sa),
        "A's later answers never reach C"
    );
}

#[test]
fn s09_a_chain_carries_answers_undo_and_items_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, mut c) = (open(&dir, "a"), open(&dir, "b"), open(&dir, "c"));
    let (ab, bc) = (pair(&a, &b, 1), pair(&b, &c, 2));
    let (s, items) = studied(&mut a, "session", 2);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    both(&mut a, &mut b, &ab);
    both(&mut b, &mut c, &bc);
    let s = c
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&s, "c-undo"),
            },
            103,
        )
        .unwrap()
        .session;
    edit(&mut c, &material_id(&items[0]), "c-edit", |v| {
        v.notes = "from c".into()
    });
    both(&mut b, &mut c, &bc);
    both(&mut a, &mut b, &ab);
    assert_eq!(session(&a, &s.id), Some(s));
    assert_eq!(
        a.material(&material_id(&items[0])).unwrap().content.notes,
        "from c"
    );
}

// ---------------------------------------------------------------- imports on both devices

/// The same deck, edited in Anki between the two imports; the devices sync afterwards.
#[test]
fn s10_one_note_imported_on_both_devices_ends_the_same() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "old meaning", 100).unwrap();
    let (_, other) = import(&mut b, "anki:note:1", "river", "corrected in Anki", 200).unwrap();
    assert_eq!(id, other);
    both(&mut a, &mut b, &peer);
    let meaning = |s: &ProfileStore| s.material(&id).unwrap().content.meaning;
    assert_eq!(meaning(&a), meaning(&b), "the devices disagree for good");
}

/// A imported a deck and synced it. The note is then corrected in Anki and the deck imported on B.
#[test]
fn s11_an_edited_deck_imports_on_the_device_that_received_the_items_by_sync() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "old meaning", 100).unwrap();
    both(&mut a, &mut b, &peer);
    let outcome = import(&mut b, "anki:note:1", "river", "corrected in Anki", 200);
    assert!(
        outcome.is_ok(),
        "the note is refused: {}",
        outcome.unwrap_err()
    );
    assert_eq!(
        b.material(&id).unwrap().content.meaning,
        "corrected in Anki"
    );
}

/// The same with the unchanged deck, after the learner edited the item on B.
#[test]
fn s11b_the_same_deck_imports_on_b_after_the_learner_edited_the_item_there() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "meaning", 100).unwrap();
    both(&mut a, &mut b, &peer);
    edit(&mut b, &id, "b-edit", |v| v.meaning = "mine".into());
    let outcome = import(&mut b, "anki:note:1", "river", "meaning", 100);
    assert!(
        outcome.is_ok(),
        "the note is refused: {}",
        outcome.unwrap_err()
    );
}

/// One device imported two files that disagree about a word. The other device only syncs.
#[test]
fn s12_an_imported_word_is_the_same_on_the_device_that_only_syncs() {
    let (_dir, mut a, mut b, peer) = two();
    a.import_knowledge(&word("river", "file-1:river", true, 100), 10)
        .unwrap();
    a.import_knowledge(&word("river", "file-2:river", false, 200), 20)
        .unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(word_claim(&a, "river"), word_claim(&b, "river"), "(A, B)");
}

#[test]
fn s13_an_item_removed_here_and_imported_again_stays_removed_everywhere() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "meaning", 100).unwrap();
    both(&mut a, &mut b, &peer);
    remove(&mut b, &id, "b-remove");
    // As on the device that imported it: removing an item is the learner's decision.
    let (outcome, _) = import(&mut b, "anki:note:1", "river", "meaning", 100).unwrap();
    assert_eq!(outcome, ExchangeOutcome::Reused);
    both(&mut a, &mut b, &peer);
    for store in [&mut a, &mut b] {
        import(store, "anki:note:1", "river", "meaning", 100).unwrap();
        assert!(store.material(&id).is_err());
    }
}

// ---------------------------------------------------------------- size limits

/// The longest practice the app allows, over long passages. A word marked behind it must arrive.
#[test]
fn s14_the_largest_practice_does_not_stop_the_changes_behind_it() {
    let (_dir, mut a, mut b, peer) = two();
    let mut admissions = Vec::new();
    for i in 0..128 {
        let mut item = admission(&mut a, &format!("item {i}"));
        let SourceAnchor { text, .. } = item.source.as_mut().unwrap();
        *text = "a long passage ".repeat(2180);
        for probe in 0..4 {
            let mut one = item.clone();
            one.work_id = ReviewWorkId(format!("work {i} {probe}"));
            one.probe.id = format!("probe {probe}");
            admissions.push(one);
        }
    }
    let items: Vec<_> = admissions.iter().step_by(4).cloned().collect();
    let s = start(&mut a, "large", &admissions, practice(&items));
    claim(&mut a, "after", "after", Some(true));
    let mut refused: Vec<String> = Vec::new();
    loop {
        // As the runtime does it: a refused message ends this sync, and nothing is acknowledged.
        let (end, batch) = a.device_batch(&peer, false, true).unwrap();
        if batch.is_empty() {
            break;
        }
        let outcome = device_messages(&batch)
            .unwrap()
            .iter()
            .try_for_each(|m| receive(&mut b, &peer, m));
        if let Err(error) = outcome {
            refused.push(error.to_string());
            if refused.len() == 3 {
                break;
            }
            continue;
        }
        a.acknowledge_device(&peer, end, false).unwrap();
    }
    assert!(refused.is_empty(), "every sync ends here: {refused:?}");
    assert_eq!(known(&b, "after"), Some(true));
    assert!(session(&b, &s.id).is_some());
}

/// Entries around the message limit, sent to a device that still runs the previous application.
#[test]
fn s15_no_piece_is_ever_sent_to_the_previous_application() {
    let (dir, a, _b, peer) = two();
    let db = Connection::open(dir.path().join("a")).unwrap();
    let base = json!({"start": "", "admissions": [], "now": 1})
        .to_string()
        .len();
    let limit = 240 * 1024;
    let mut wrong = Vec::new();
    for size in (limit - 400..limit + 40).step_by(20) {
        db.execute("DELETE FROM device_journal", []).unwrap();
        db.execute("DELETE FROM device_withheld", []).unwrap();
        db.execute("UPDATE device_peers SET sent=0", []).unwrap();
        let payload =
            json!({"start": "x".repeat(size - base), "admissions": [], "now": 1}).to_string();
        assert_eq!(payload.len(), size);
        db.execute(
            "INSERT INTO device_journal(kind,command_id,payload,clock) VALUES('review_start',?1,?2,1)",
            rusqlite::params!["c".repeat(36), payload],
        )
        .unwrap();
        for message in take(&a, &peer, false, false) {
            if serde_json::from_slice::<Vec<JournalEntry>>(&message).is_err() {
                wrong.push(size);
                break;
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "payload sizes sent in pieces to the previous application: {wrong:?}"
    );
}

#[test]
fn s16_an_interrupted_large_entry_is_joined_after_a_restart_once() {
    let (dir, mut a, mut b, peer) = two();
    let items: Vec<_> = (0..128)
        .map(|i| {
            let mut item = admission(&mut a, &format!("言葉 {i}"));
            item.source.as_mut().unwrap().text = "\\\"長い\\\" ".repeat(400);
            item
        })
        .collect();
    let s = start(&mut a, "large", &items, practice(&items));
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let messages = take(&a, &peer, false, true);
    let cut = messages.len() - 2;
    for message in &messages[..cut] {
        receive(&mut b, &peer, message).unwrap();
    }
    drop(b);
    let mut b = open(&dir, "b");
    let mut again = messages.clone();
    again.reverse();
    // Backwards inside the large entry, then everything in order.
    give(&mut b, &peer, &messages);
    give(&mut b, &peer, &again);
    assert_eq!(session(&b, &s.id), Some(s));
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM review_attempts"), 1);
}

// ---------------------------------------------------------------- kept changes

fn picture() -> AuthoredMedia {
    AuthoredMedia {
        id: AuthoredMediaId("picture".into()),
        kind: MaterialMediaKind::Image,
        name: "lantern.png".into(),
        mime_type: "image/png".into(),
        byte_length: 68,
    }
}
fn illustrate(store: &mut ProfileStore, id: &MaterialId, command: &str, on: bool) {
    edit(store, id, command, |v| {
        v.attachments = if on {
            vec![MaterialAttachment {
                media_id: picture().id,
                segment: None,
                audio_binding: None,
            }]
        } else {
            vec![]
        };
        v.notes = command.into();
    });
}

#[test]
fn s17_an_item_edited_or_removed_while_its_picture_is_missing_ends_as_the_learner_left_it() {
    let (_dir, mut a, mut b, peer) = two();
    a.register_authored_media(&picture()).unwrap();
    let edited = material_id(&admission(&mut a, "edited"));
    let removed = material_id(&admission(&mut a, "removed"));
    let waiting = material_id(&admission(&mut a, "waiting"));
    both(&mut a, &mut b, &peer);
    for (id, name) in [(&edited, "e"), (&removed, "r"), (&waiting, "w")] {
        illustrate(&mut a, id, &format!("{name}-on"), true);
    }
    both(&mut a, &mut b, &peer);
    illustrate(&mut a, &edited, "e-off", false);
    remove(&mut a, &removed, "r-gone");
    edit(&mut b, &waiting, "b-older", |v| {
        v.meaning = "b's own".into()
    });
    both(&mut a, &mut b, &peer);
    b.register_authored_media(&picture()).unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        b.material(&edited).unwrap().content,
        a.material(&edited).unwrap().content
    );
    assert!(b.material(&removed).is_err());
    assert_eq!(
        b.material(&waiting).unwrap().content,
        a.material(&waiting).unwrap().content
    );
}

/// A real transfer between two updated devices: the first turn does not yet know the other version.
#[test]
fn s18_the_first_cautious_turn_between_updated_devices_loses_nothing() {
    let (_dir, mut a, mut b, peer) = two();
    a.register_authored_media(&picture()).unwrap();
    b.register_authored_media(&picture()).unwrap();
    let (s, items) = studied(&mut a, "session", 2);
    let id = material_id(&items[1]);
    illustrate(&mut a, &id, "on", true);
    edit(&mut a, &id, "after", |v| v.attachments.clear());
    illustrate(&mut a, &id, "on again", true);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let cautious = take(&a, &peer, false, false);
    give(&mut b, &peer, &cautious);
    send(&a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s));
    assert_eq!(
        a.material(&id).unwrap().content,
        b.material(&id).unwrap().content
    );
    assert!(
        b.device_conflicts()
            .unwrap()
            .iter()
            .all(|c| c.reason == DeviceConflictReason::Superseded)
    );
}

#[test]
fn s19_unpairing_and_pairing_again_doubles_and_loses_nothing() {
    let (dir, mut a, mut b, peer) = two();
    let (s, items) = studied(&mut a, "session", 2);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let messages = take(&a, &peer, false, true);
    receive(&mut b, &peer, &messages[0]).unwrap();
    a.unpair_device(&peer).unwrap();
    b.unpair_device(&peer).unwrap();
    edit(&mut b, &material_id(&items[0]), "b-edit", |v| {
        v.notes = "b".into()
    });
    let s = next(&mut a, &s, "next");
    let s = answer(&mut a, &s, "two", 202, AttemptQuality::Fluent);
    let peer = pair(&a, &b, 9);
    both(&mut a, &mut b, &peer);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s));
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM review_attempts"), 2);
    assert_eq!(
        a.material(&material_id(&items[0])).unwrap().content.notes,
        "b"
    );
}

#[test]
fn s20_every_mode_that_needs_no_catalog_arrives_with_undo_correction_and_pause() {
    let (dir, mut a, mut b, peer) = two();
    let items: Vec<_> = (0..3)
        .map(|i| admission(&mut a, &format!("card {i}")))
        .collect();
    let mut finished = Vec::new();
    for (name, mode, work) in [
        ("finite", ReviewMode::Finite { limit: 3 }, 3),
        ("practice", practice(&items), 3),
        ("continuous", ReviewMode::Continuous, 1),
    ] {
        let mut work: Vec<_> = items[..work].to_vec();
        for item in &mut work {
            item.probe.id = format!("{name}-probe");
        }
        let s = start(&mut a, name, &work, mode);
        let s = answer(&mut a, &s, name, 102, AttemptQuality::Struggled);
        let s = a
            .review_apply(
                &ReviewCommand::Undo {
                    mutation: mutation(&s, &format!("{name}-undo")),
                },
                103,
            )
            .unwrap()
            .session;
        let fixed = response(&s, Some(AttemptQuality::Fluent));
        let s = a
            .review_apply(
                &ReviewCommand::Correct {
                    mutation: mutation(&s, &format!("{name}-fix")),
                    response: fixed,
                },
                104,
            )
            .unwrap()
            .session;
        let s = if name == "continuous" {
            let mut more = items[1].clone();
            more.probe.id = "continuous-more".into();
            a.review_next(&mutation(&s, "continuous-next"), Some(&more), 200)
                .unwrap()
                .session
        } else {
            next(&mut a, &s, &format!("{name}-next"))
        };
        let s = a
            .review_apply(
                &ReviewCommand::Pause {
                    mutation: mutation(&s, &format!("{name}-pause")),
                },
                300,
            )
            .unwrap()
            .session;
        finished.push(s);
    }
    both(&mut a, &mut b, &peer);
    for s in &finished {
        assert_eq!(session(&b, &s.id).as_ref(), Some(s));
        // The other device goes on.
        let s = b
            .review_apply(
                &ReviewCommand::Resume {
                    mutation: mutation(s, &format!("{}-resume", s.id.0)),
                },
                400,
            )
            .unwrap()
            .session;
        answer(
            &mut b,
            &s,
            &format!("b-{}", s.id.0),
            401,
            AttemptQuality::Fluent,
        );
    }
    both(&mut a, &mut b, &peer);
    for s in &finished {
        assert_eq!(session(&b, &s.id), session(&a, &s.id));
    }
    assert_eq!(count(&dir, "a", "SELECT count(*) FROM review_attempts"), 6);
    for item in &items {
        assert_eq!(schedule(&a, item), schedule(&b, item));
    }
}

/// Both devices answer one session apart, then the learner goes on with it on one of them only.
#[test]
fn s21_undo_after_a_split_never_touches_the_other_answer_on_either_side() {
    let (_dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 2);
    both(&mut a, &mut b, &peer);
    let sa = answer(&mut a, &s, "a", 102, AttemptQuality::Fluent);
    let sb = answer(&mut b, &s, "b", 103, AttemptQuality::Missed);
    let sa = a
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&sa, "a-undo"),
            },
            104,
        )
        .unwrap()
        .session;
    both(&mut a, &mut b, &peer);
    let sb = b
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&sb, "b-undo"),
            },
            105,
        )
        .unwrap()
        .session;
    both(&mut a, &mut b, &peer);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&a, &s.id), Some(sa));
    assert_eq!(session(&b, &s.id), Some(sb));
}

// ---------------------------------------------------------------- hostile entries

/// No entry of a paired but broken device may stop sync, crash this one, or keep its profile closed.
#[test]
fn s22_no_received_entry_stops_sync_or_closes_the_profile() {
    let (dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    next(&mut a, &s, "next");
    let entries: Vec<Value> = take(&a, &peer, false, true)
        .iter()
        .flat_map(|m| serde_json::from_slice::<Vec<Value>>(m).unwrap())
        .collect();
    let odd = [
        json!(null),
        json!(""),
        json!(-1),
        json!(i64::MAX),
        json!(i64::MIN),
        json!(u64::MAX),
        json!(1e308),
        json!([]),
        json!({}),
        json!("x\u{0}y"),
        json!("x".repeat(600)),
        json!(true),
        json!(4294967296_i64),
    ];
    fn paths(value: &Value, at: String, all: &mut Vec<String>) {
        all.push(at.clone());
        match value {
            Value::Object(map) => map
                .iter()
                .for_each(|(k, v)| paths(v, format!("{at}/{k}"), all)),
            Value::Array(list) => list
                .iter()
                .take(1)
                .for_each(|v| paths(v, format!("{at}/0"), all)),
            _ => {}
        }
    }
    let (mut tried, mut bad) = (0, Vec::new());
    for (index, entry) in entries.iter().enumerate() {
        let mut all = Vec::new();
        paths(entry, String::new(), &mut all);
        for path in all.iter().filter(|p| !p.is_empty()) {
            for value in &odd {
                let mut changed = entry.clone();
                *changed.pointer_mut(path).unwrap() = value.clone();
                let Ok(changed) = serde_json::from_value::<JournalEntry>(changed) else {
                    continue;
                };
                tried += 1;
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    if changed.kind == EntryKind::Claim {
                        Ok(())
                    } else {
                        b.receive_entry(&peer, &changed)
                    }
                }));
                match outcome {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => bad.push(format!("{index}{path}={value}: {error}")),
                    Err(_) => bad.push(format!("{index}{path}={value}: PANIC")),
                }
            }
        }
    }
    drop(b);
    let reopened = ProfileStore::open(&dir.path().join("b"));
    println!("{tried} changed entries, {} stopped sync", bad.len());
    assert!(
        reopened.is_ok(),
        "the profile no longer opens: {}",
        reopened.err().unwrap()
    );
    assert!(bad.is_empty(), "{:#?}", &bad[..bad.len().min(12)]);
}

// ---------------------------------------------------------------- backups and the previous application

#[test]
fn s23_an_old_backup_restored_then_synced_gets_everything_back() {
    let (dir, mut a, mut b, peer) = two();
    let kept = material_id(&admission(&mut a, "kept"));
    let removed = material_id(&admission(&mut a, "removed"));
    let (s, _) = studied(&mut a, "session", 2);
    let copy = dir.path().join("backup");
    a.copy_to(&copy).unwrap();
    remove(&mut a, &removed, "remove");
    edit(&mut a, &kept, "edit", |v| v.notes = "newer".into());
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    claim(&mut a, "word", "word", Some(true));
    both(&mut a, &mut b, &peer);
    a.replace_from(&copy, "copy").unwrap();
    assert!(a.device_peers().unwrap().is_empty());
    let peer = pair(&a, &b, 8);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&a, &s.id), Some(s));
    assert_eq!(a.material(&kept).unwrap().content.notes, "newer");
    assert!(a.material(&removed).is_err());
    assert_eq!(known(&a, "word"), Some(true));
}

/// Learner updates, goes back to the previous application, imports a deck there, and updates again.
/// The previous application's import writes no journal row (exchange.rs `import` at b2e39c50), which
/// deleting that row reproduces; s24_previous proves that application really behaves so.
#[test]
fn s24_items_imported_while_back_on_the_previous_application_still_sync() {
    let (dir, mut a, mut b, peer) = two();
    both(&mut a, &mut b, &peer);
    let (_, id) = import(&mut a, "anki:note:1", "river", "meaning", 100).unwrap();
    drop(a);
    Connection::open(dir.path().join("a"))
        .unwrap()
        .execute(
            "DELETE FROM device_journal WHERE target='material:'||?1",
            [&id.0],
        )
        .unwrap();
    let mut a = open(&dir, "a");
    both(&mut a, &mut b, &peer);
    assert!(
        b.material(&id).is_ok(),
        "the imported item never reaches the other device"
    );
}

/// Time to open a profile and sync while many illustrated items wait for their pictures.
#[test]
fn s25_many_waiting_items_do_not_make_the_profile_slow_to_open() {
    let (dir, _a, mut b, peer) = two();
    for i in 0..5000 {
        let mut value = content(&format!("item {i}"), "meaning");
        value.attachments = vec![MaterialAttachment {
            media_id: AuthoredMediaId(format!("m{i}")),
            segment: None,
            audio_binding: None,
        }];
        let entry = JournalEntry {
            kind: EntryKind::MaterialPut,
            command_id: format!("c{i}"),
            payload: json!({"id": format!("i{i}"), "content": value, "excluded": false}),
            clock: i + 1,
        };
        b.receive_entry(&peer, &entry).unwrap();
    }
    drop(b);
    let begin = std::time::Instant::now();
    drop(open(&dir, "b"));
    println!("opening with 5000 waiting items took {:?}", begin.elapsed());
    assert!(begin.elapsed().as_secs() < 5);
}

const NOW: i64 = 1_735_689_600;
fn begin(
    store: &mut ProfileStore,
    id: &str,
    items: &[ReviewAdmission],
    mode: ReviewMode,
    now: i64,
) -> ReviewSession {
    store
        .review_start(
            &ReviewStart {
                command_id: format!("start-{id}"),
                session_id: ReviewSessionId(id.into()),
                mode,
            },
            items,
            now,
        )
        .unwrap()
        .session
}
fn undo(store: &mut ProfileStore, s: &ReviewSession, id: &str) -> ReviewSession {
    store
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(s, id),
            },
            5000,
        )
        .unwrap()
        .session
}
fn correct(
    store: &mut ProfileStore,
    s: &ReviewSession,
    id: &str,
    q: AttemptQuality,
) -> ReviewSession {
    store
        .review_apply(
            &ReviewCommand::Correct {
                mutation: mutation(s, id),
                response: response(s, Some(q)),
            },
            5001,
        )
        .unwrap()
        .session
}
fn compact(store: &mut ProfileStore) {
    for _ in 0..50 {
        if store
            .compact_history("compact", true, NOW)
            .unwrap()
            .finished
        {
            return;
        }
    }
    panic!("never finished");
}
fn meaning(store: &ProfileStore, id: &MaterialId) -> Option<String> {
    store.material(id).ok().map(|m| m.content.meaning)
}
fn exclude(store: &mut ProfileStore, id: &MaterialId, command: &str) {
    let m = store.material(id).unwrap();
    store
        .update_material(&MaterialEdit {
            command_id: command.into(),
            id: id.clone(),
            expected_revision: m.revision,
            content: m.content,
            excluded: true,
            media_imports: vec![],
        })
        .unwrap();
}
fn sql(dir: &TempDir, name: &str, text: &str) {
    Connection::open(dir.path().join(name))
        .unwrap()
        .execute_batch(text)
        .unwrap();
}

// ------------------------------------------------------------ imports on both devices
#[test]
fn t01_one_deck_imported_on_both_devices_with_an_edit_in_between_ends_the_same() {
    let (_d, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "from Anki", 100).unwrap();
    edit(&mut a, &id, "a-edit", |v| v.meaning = "mine".into());
    import(&mut b, "anki:note:1", "river", "from Anki", 100).unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (meaning(&a, &id), meaning(&b, &id)),
        (Some("mine".into()), Some("mine".into())),
        "(A, B)"
    );
}
#[test]
fn t01b_the_same_with_a_newer_deck() {
    let (_d, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "old", 100).unwrap();
    both(&mut a, &mut b, &peer);
    import(&mut a, "anki:note:1", "river", "new", 200).unwrap();
    edit(&mut a, &id, "a-edit", |v| v.meaning = "mine".into());
    import(&mut b, "anki:note:1", "river", "new", 200).unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (meaning(&a, &id), meaning(&b, &id)),
        (Some("mine".into()), Some("mine".into())),
        "(A, B)"
    );
}
#[test]
fn t01c_the_same_with_an_item_the_learner_excluded() {
    let (_d, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    exclude(&mut a, &id, "a-exclude");
    import(&mut b, "anki:note:1", "river", "x", 100).unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (
            a.material(&id).unwrap().excluded,
            b.material(&id).unwrap().excluded
        ),
        (true, true),
        "(A, B)"
    );
}
#[test]
fn t02_a_learner_edit_that_won_is_not_overwritten_by_the_next_deck() {
    let (_d, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "one", 100).unwrap();
    both(&mut a, &mut b, &peer);
    import(&mut a, "anki:note:1", "river", "two", 200).unwrap();
    edit(&mut b, &id, "b-edit", |v| v.meaning = "mine".into());
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (meaning(&a, &id), meaning(&b, &id)),
        (Some("mine".into()), Some("mine".into())),
        "before the next deck"
    );
    let outcome = import(&mut b, "anki:note:1", "river", "three", 300)
        .unwrap()
        .0;
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (meaning(&a, &id), meaning(&b, &id)),
        (Some("mine".into()), Some("mine".into())),
        "{outcome:?}"
    );
}
#[test]
fn t03_a_removed_item_with_two_notes_stays_removed_when_the_deck_is_imported_on_the_other_device() {
    let (dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    assert_eq!(
        import(&mut a, "anki:note:2", "river", "x", 100).unwrap().1,
        id
    );
    both(&mut a, &mut b, &peer);
    remove(&mut a, &id, "gone");
    both(&mut a, &mut b, &peer);
    for note in ["anki:note:1", "anki:note:2"] {
        import(&mut a, note, "river", "x", 100).unwrap();
    }
    assert_eq!(
        count(&dir, "a", "SELECT count(*) FROM materials"),
        0,
        "on the first device"
    );
    for note in ["anki:note:1", "anki:note:2"] {
        import(&mut b, note, "river", "x", 100).unwrap();
    }
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (
            count(&dir, "a", "SELECT count(*) FROM materials"),
            count(&dir, "b", "SELECT count(*) FROM materials")
        ),
        (0, 0),
        "(A, B)"
    );
}
#[test]
fn t03b_the_second_note_of_one_item_updates_it_on_the_other_device_too() {
    let (dir, mut a, mut b, peer) = two();
    import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    import(&mut a, "anki:note:2", "river", "x", 100).unwrap();
    both(&mut a, &mut b, &peer);
    import(&mut b, "anki:note:2", "river", "corrected", 200).unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (
            count(&dir, "a", "SELECT count(*) FROM materials"),
            count(&dir, "b", "SELECT count(*) FROM materials")
        ),
        (1, 1),
        "(A, B)"
    );
}
#[test]
fn t03c_an_item_removed_on_both_devices_and_imported_on_a_third_stays_away() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, mut c) = (open(&dir, "a"), open(&dir, "b"), open(&dir, "c"));
    let (ab, bc) = (pair(&a, &b, 1), pair(&b, &c, 2));
    let (_, id) = import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    both(&mut a, &mut b, &ab);
    remove(&mut b, &id, "gone");
    both(&mut b, &mut c, &bc);
    import(&mut c, "anki:note:1", "river", "x", 100).unwrap();
    both(&mut b, &mut c, &bc);
    both(&mut a, &mut b, &ab);
    for one in ["a", "b", "c"] {
        assert_eq!(
            count(&dir, one, "SELECT count(*) FROM materials"),
            0,
            "{one}"
        );
    }
}

// ------------------------------------------------------------ compacted history
#[test]
fn t04_tidying_old_history_keeps_the_later_answer() {
    let (_d, mut a, _b, _p) = two();
    let (first, _) = studied(&mut a, "left open", 2);
    answer(&mut a, &first, "missed", 102, AttemptQuality::Missed);
    let (second, _) = studied(&mut a, "finished", 1);
    answer(&mut a, &second, "fluent", 500, AttemptQuality::Fluent);
    assert_eq!(assessed(&a, "meaning"), Some(true));
    compact(&mut a);
    assert_eq!(
        assessed(&a, "meaning"),
        Some(true),
        "the older answer counts again"
    );
}
#[test]
fn t04b_two_devices_agree_after_each_tidied_its_history() {
    let (_d, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let (sa, sb) = (
        start(&mut a, "a", one, practice(one)),
        start(&mut b, "b", one, practice(one)),
    );
    answer(&mut a, &sa, "a", 1000, AttemptQuality::Fluent);
    answer(&mut b, &sb, "b", 2000, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(false), Some(false)),
        "before"
    );
    compact(&mut a);
    compact(&mut b);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(false), Some(false)),
        "after"
    );
}
#[test]
fn t04c_an_older_answer_that_arrives_after_tidying_does_not_win() {
    let (_d, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sb = start(&mut b, "b", one, practice(one));
    answer(&mut b, &sb, "b", 1000, AttemptQuality::Missed);
    let sa = start(&mut a, "a", one, practice(one));
    answer(&mut a, &sa, "a", 2000, AttemptQuality::Fluent);
    compact(&mut a);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(true), Some(true)),
        "(A, B)"
    );
}
#[test]
fn t04d_a_device_paired_after_tidying_gets_every_answer() {
    let (dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "s", 3);
    let s = answer(&mut a, &s, "1", 102, AttemptQuality::Fluent);
    let s = next(&mut a, &s, "n1");
    let s = answer(&mut a, &s, "2", 202, AttemptQuality::Fluent);
    let s = next(&mut a, &s, "n2");
    answer(&mut a, &s, "3", 202, AttemptQuality::Missed);
    compact(&mut a);
    assert_eq!(count(&dir, "a", "SELECT count(*) FROM review_attempts"), 0);
    both(&mut a, &mut b, &peer);
    both(&mut a, &mut b, &peer);
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM review_attempts"), 3);
    assert_eq!(
        count(&dir, "a", "SELECT count(*) FROM review_attempts"),
        0,
        "answers doubled on A"
    );
    assert_eq!(assessed(&a, "meaning"), assessed(&b, "meaning"));
}

// ------------------------------------------------------------ clocks
#[test]
fn t05_changes_still_leave_after_a_peer_used_the_last_accepted_clock() {
    let (_d, mut a, mut b, peer) = two();
    let last = JournalEntry {
        kind: EntryKind::Claim,
        command_id: "far".into(),
        clock: 8_000_000_000_000_000,
        payload: serde_json::to_value(ClaimChange {
            key: key("far"),
            command_id: "far".into(),
            claim: Some(true),
        })
        .unwrap(),
    };
    admit(&mut a, &peer, &last).unwrap();
    let id = material_id(&admission(&mut a, "made afterwards"));
    both(&mut a, &mut b, &peer);
    assert!(
        b.material(&id).is_ok(),
        "nothing made on A can reach B any more"
    );
}
/// A's clock ran four years ahead for one tap; both devices then synced and the clock was corrected.
#[test]
fn t06_after_one_tap_with_a_wrong_clock_the_later_tap_still_wins() {
    let (dir, mut a, mut b, peer) = two();
    claim(&mut a, "first", "ahead", Some(true));
    sql(
        &dir,
        "a",
        "UPDATE device_journal SET clock=clock+126144000000000",
    );
    both(&mut a, &mut b, &peer);
    for i in 0..10 {
        claim(&mut a, &format!("other {i}"), &format!("a-{i}"), Some(true));
    }
    claim(&mut a, "word", "a-known", Some(true));
    claim(&mut b, "word", "b-unknown", Some(false));
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (known(&a, "word"), known(&b, "word")),
        (Some(false), Some(false)),
        "(A, B): the earlier tap won"
    );
}
#[test]
fn t07_a_clock_set_back_reorders_nothing_already_known() {
    let (dir, mut a, mut b, peer) = two();
    claim(&mut a, "word", "one", Some(true));
    sql(
        &dir,
        "a",
        "UPDATE device_journal SET clock=clock+31536000000000",
    );
    both(&mut a, &mut b, &peer);
    claim(&mut a, "word", "two", Some(false));
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (known(&a, "word"), known(&b, "word")),
        (Some(false), Some(false))
    );
    claim(&mut b, "word", "three", Some(true));
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (known(&a, "word"), known(&b, "word")),
        (Some(true), Some(true))
    );
}

// ------------------------------------------------------------ Review
/// B turned a card over and was put away. A answers the same card in its own session.
#[test]
fn t08_an_answer_counts_the_same_on_a_device_where_the_card_was_left_turned_over() {
    let (_d, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sb = start(&mut b, "b", one, practice(one));
    reveal(&mut b, &sb, "b-reveal");
    let sa = start(&mut a, "a", one, practice(one));
    answer(&mut a, &sa, "a", 1000, AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(true), Some(true)),
        "(A, B)"
    );
}
fn crossed() -> (
    TempDir,
    ProfileStore,
    ProfileStore,
    String,
    ReviewAdmission,
    ReviewSession,
) {
    let (d, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let sa = begin(&mut a, "a", one, ReviewMode::Finite { limit: 1 }, 100);
    let sb = begin(&mut b, "b", one, ReviewMode::Finite { limit: 1 }, 100);
    answer(&mut a, &sa, "a", 1000, AttemptQuality::Fluent);
    let sb = answer(&mut b, &sb, "b", 5000, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    assert_eq!(schedule(&a, &item), schedule(&b, &item));
    (d, a, b, peer, item, sb)
}
#[test]
fn t09_after_undoing_the_later_answer_both_devices_agree_on_the_date() {
    let (_d, mut a, mut b, peer, item, sb) = crossed();
    undo(&mut b, &sb, "undo");
    both(&mut a, &mut b, &peer);
    assert_eq!(schedule(&a, &item), schedule(&b, &item), "(A, B)");
}
#[test]
fn t09b_after_correcting_the_later_answer_both_devices_agree_on_the_date() {
    let (_d, mut a, mut b, peer, item, sb) = crossed();
    let s = undo(&mut b, &sb, "undo");
    correct(&mut b, &s, "fix", AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    assert_eq!(schedule(&a, &item), schedule(&b, &item), "(A, B)");
}
#[test]
fn t10_one_card_of_a_shared_session_answered_on_both_ends_with_the_later_answer_on_both() {
    let (_d, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "shared", 3);
    both(&mut a, &mut b, &peer);
    answer(&mut a, &s, "a", 1000, AttemptQuality::Fluent);
    answer(&mut b, &s, "b", 2000, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(false), Some(false)),
        "(A, B)"
    );
}
#[test]
fn t11_four_devices_each_keep_the_branch_they_follow() {
    let dir = tempfile::tempdir().unwrap();
    let mut s: Vec<_> = ["a", "b", "c", "d"].iter().map(|n| open(&dir, n)).collect();
    let (ab, bd, ac, cd) = (
        pair(&s[0], &s[1], 1),
        pair(&s[1], &s[3], 2),
        pair(&s[0], &s[2], 3),
        pair(&s[2], &s[3], 4),
    );
    let [a, b, c, d] = &mut s[..] else {
        unreachable!()
    };
    let (root, _) = studied(a, "s", 3);
    both(a, b, &ab);
    both(a, c, &ac);
    both(b, d, &bd);
    let sa = answer(a, &root, "a1", 1000, AttemptQuality::Fluent);
    let sb = answer(b, &root, "b1", 1001, AttemptQuality::Missed);
    both(a, c, &ac);
    both(b, d, &bd);
    both(c, d, &cd);
    both(a, b, &ab);
    let sa = undo(a, &sa, "a-undo");
    let sa = correct(a, &sa, "a-fix", AttemptQuality::Struggled);
    let sb = next(b, &sb, "b-next");
    let sb = b
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&sb, "b-pause"),
            },
            1,
        )
        .unwrap()
        .session;
    let sb = b
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&sb, "b-resume"),
            },
            1,
        )
        .unwrap()
        .session;
    let sb = answer(b, &sb, "b2", 1100, AttemptQuality::Fluent);
    for _ in 0..3 {
        both(c, d, &cd);
        both(a, c, &ac);
        both(b, d, &bd);
        both(a, b, &ab);
    }
    assert_eq!(
        (session(a, &root.id), session(c, &root.id)),
        (Some(sa.clone()), Some(sa))
    );
    assert_eq!(
        (session(b, &root.id), session(d, &root.id)),
        (Some(sb.clone()), Some(sb))
    );
}

// ------------------------------------------------------------ the other modes, on both devices
fn target_mode() -> (ReviewMode, Vec<ReviewAdmission>) {
    let item = |i: u32| TargetPracticeItem {
        package_id: col::PACKAGE.into(),
        package_revision: col::REVISION.into(),
        target_id: format!("entry-{i:03}"),
        capabilities: vec![col::capability("meaning")],
        source: None,
    };
    let items = vec![item(0), item(1)];
    let admissions = items.iter().flat_map(col::admissions).collect();
    (
        ReviewMode::TargetPractice {
            items,
            assistance: None,
        },
        admissions,
    )
}
/// Splits a session of any mode between two devices, goes on and undoes on both, and syncs.
fn split(a: &mut ProfileStore, b: &mut ProfileStore, peer: &str, s: &ReviewSession, undoing: bool) {
    let sa = answer(a, s, "a1", 1000, AttemptQuality::Fluent);
    let sb = answer(b, s, "b1", 1001, AttemptQuality::Missed);
    both(a, b, peer);
    assert_eq!(
        (session(a, &s.id), session(b, &s.id)),
        (Some(sa.clone()), Some(sb.clone()))
    );
    let (sa, sb) = if undoing {
        let sa = undo(a, &sa, "a-undo");
        let sa = correct(a, &sa, "a-fix", AttemptQuality::Missed);
        let sb = undo(b, &sb, "b-undo");
        (sa, correct(b, &sb, "b-fix", AttemptQuality::Fluent))
    } else {
        (sa, sb)
    };
    both(a, b, peer);
    assert_eq!((session(a, &s.id), session(b, &s.id)), (Some(sa), Some(sb)));
}
#[test]
fn t12_target_practice_answered_on_both_devices() {
    let (dir, mut a, mut b, peer) = two();
    let (mode, work) = target_mode();
    let s = begin(&mut a, "shared", &work, mode.clone(), 100);
    both(&mut a, &mut b, &peer);
    split(&mut a, &mut b, &peer, &s, true);
    let own = begin(&mut b, "own", &work, mode, 100);
    let done = answer(&mut b, &own, "own", 3000, AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&a, &own.id), Some(done));
    assert_eq!(
        count(
            &dir,
            "a",
            "SELECT count(*) FROM review_attempts WHERE session_id='own'"
        ),
        1
    );
}
#[test]
fn t12b_authored_practice_answered_on_both_devices() {
    let (_d, mut a, mut b, peer) = two();
    let mut item = admission(&mut a, "authored");
    item.source = None;
    both(&mut a, &mut b, &peer);
    let mode = ReviewMode::AuthoredPractice {
        material_id: material_id(&item),
        material_revision: 1,
        package_revision: item.package_revision.clone(),
        fingerprint: authored_probe_fingerprint(&[item.probe.clone()]).unwrap(),
    };
    let s = begin(&mut a, "authored", std::slice::from_ref(&item), mode, 100);
    both(&mut a, &mut b, &peer);
    split(&mut a, &mut b, &peer, &s, true);
}
#[test]
fn t12c_calibration_answered_on_both_devices() {
    let (_d, mut a, mut b, peer) = two();
    col::catalog(&mut a, 6);
    col::catalog(&mut b, 6);
    let query = CalibrationQuery {
        package_id: col::PACKAGE.into(),
        capability: col::capability("meaning"),
        filter: CollectionFilter::All { filters: vec![] },
        limit: 4,
    };
    let items = a.calibration_candidates(&query).unwrap();
    let work: Vec<_> = items.iter().flat_map(col::admissions).collect();
    let mode = ReviewMode::Calibration { query, items };
    let own = begin(&mut b, "own", &work, mode.clone(), 100);
    let own = answer(&mut b, &own, "own", 900, AttemptQuality::Fluent);
    let s = begin(&mut a, "cal", &work, mode, 100);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&a, &own.id), Some(own));
    split(&mut a, &mut b, &peer, &s, true);
}
#[test]
fn t12d_collection_practice_ends_on_both_devices() {
    let (_d, mut a, mut b, peer) = two();
    col::catalog(&mut a, 2);
    col::catalog(&mut b, 2);
    let chosen = col::all(&mut a, "chosen");
    let caps = vec![col::capability("meaning")];
    let first = a.review_collection_first(&chosen.id, &caps).unwrap();
    let s = a
        .review_start(
            &col::start_command(&chosen, &caps),
            &col::admissions(&first),
            100,
        )
        .unwrap()
        .session;
    let s = answer(&mut a, &s, "1", 1000, AttemptQuality::Fluent);
    let more = a.review_collection_candidate(&s.id).unwrap().unwrap();
    let s = a
        .review_collection_next(&mutation(&s, "n1"), &col::admissions(&more), 1001)
        .unwrap()
        .session;
    let s = answer(&mut a, &s, "2", 1002, AttemptQuality::Fluent);
    let s = a
        .review_collection_next(&mutation(&s, "n2"), &[], 1003)
        .unwrap()
        .session;
    assert_eq!(s.state, ReviewSessionState::Complete);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s), "B");
}
#[test]
fn t12e_collection_practice_split_and_stopped() {
    let (_d, mut a, mut b, peer) = two();
    col::catalog(&mut a, 3);
    col::catalog(&mut b, 3);
    let chosen = col::all(&mut a, "chosen");
    let caps = vec![col::capability("meaning")];
    let first = a.review_collection_first(&chosen.id, &caps).unwrap();
    let s = a
        .review_start(
            &col::start_command(&chosen, &caps),
            &col::admissions(&first),
            100,
        )
        .unwrap()
        .session;
    both(&mut a, &mut b, &peer);
    split(&mut a, &mut b, &peer, &s, true);
    let sb = session(&b, &s.id).unwrap();
    let sb = b
        .review_apply(
            &ReviewCommand::Stop {
                mutation: mutation(&sb, "stop"),
            },
            2000,
        )
        .unwrap()
        .session;
    let sa = session(&a, &s.id);
    both(&mut a, &mut b, &peer);
    assert_eq!((session(&a, &s.id), session(&b, &s.id)), (sa, Some(sb)));
}
fn assessment(store: &mut ProfileStore, id: &str, now: i64) -> ReviewSession {
    let query = asm::query("fixed", false);
    let sections = store.prepare_assessment(&query).unwrap();
    begin(
        store,
        id,
        &asm::admissions(&sections),
        ReviewMode::Assessment {
            query,
            sections: sections.clone(),
        },
        now,
    )
}
#[test]
fn t13_the_same_assessment_taken_on_both_devices_keeps_both_results() {
    let (_d, mut a, mut b, peer) = two();
    asm::catalog(&mut a);
    asm::catalog(&mut b);
    let mut ends = Vec::new();
    for (store, id, q) in [
        (&mut a, "run-a", AttemptQuality::Fluent),
        (&mut b, "run-b", AttemptQuality::Missed),
    ] {
        let mut s = assessment(store, id, 100);
        for i in 0..3 {
            s = answer(store, &s, &format!("{id}-{i}"), 110 + i, q);
            if i < 2 {
                s = next(store, &s, &format!("{id}-n{i}"));
            }
        }
        ends.push(s.id);
    }
    both(&mut a, &mut b, &peer);
    for id in &ends {
        assert_eq!(
            a.assessment_result(id, 900).unwrap(),
            b.assessment_result(id, 900).unwrap(),
            "{id:?}"
        );
    }
}
#[test]
fn t13b_an_assessment_waits_for_the_language_and_then_keeps_its_result() {
    let (_d, mut a, mut b, peer) = two();
    asm::catalog(&mut a);
    let s = assessment(&mut a, "run", 100);
    let s = answer(&mut a, &s, "1", 110, AttemptQuality::Fluent);
    let s = next(&mut a, &s, "n1");
    let s = a
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&s, "pause"),
            },
            120,
        )
        .unwrap()
        .session;
    claim(&mut a, "after", "after", Some(true));
    both(&mut a, &mut b, &peer);
    assert_eq!(known(&b, "after"), Some(true));
    asm::catalog(&mut b);
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s.clone()), "never applied");
    let s = b
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&s, "resume"),
            },
            200,
        )
        .unwrap()
        .session;
    answer(&mut b, &s, "2", 210, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    assert_eq!(
        a.assessment_result(&s.id, 900).unwrap(),
        b.assessment_result(&s.id, 900).unwrap()
    );
}
#[test]
fn t13c_an_assessment_answered_on_both_devices() {
    let (_d, mut a, mut b, peer) = two();
    asm::catalog(&mut a);
    asm::catalog(&mut b);
    let s = assessment(&mut a, "run", 100);
    both(&mut a, &mut b, &peer);
    split(&mut a, &mut b, &peer, &s, false);
}

// ------------------------------------------------------------ random use of three devices
struct Random(u64);
impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}
#[test]
fn t14_random_use_of_three_devices_ends_the_same_everywhere() {
    let mut wrong = Vec::new();
    for seed in 1..=60_u64 {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let dir = tempfile::tempdir().unwrap();
        let mut s = [open(&dir, "a"), open(&dir, "b"), open(&dir, "c")];
        let items: Vec<_> = (0..4)
            .map(|i| admission_for(&mut s[0], &format!("card {i}"), &format!("target {i}")))
            .collect();
        let pairs = [
            (0, 1, pair(&s[0], &s[1], 1)),
            (1, 2, pair(&s[1], &s[2], 2)),
            (0, 2, pair(&s[0], &s[2], 3)),
        ];
        let sync = |s: &mut [ProfileStore; 3], p: &(usize, usize, String)| {
            let (l, h) = s.split_at_mut(p.1);
            both(&mut l[p.0], &mut h[0], &p.2);
        };
        for _ in 0..2 {
            for p in &pairs {
                sync(&mut s, p);
            }
        }
        let mut log = Vec::new();
        for step in 0..40 {
            let (d, i, op) = (r.below(3) as usize, r.below(4) as usize, r.below(8));
            let (id, tag) = (material_id(&items[i]), format!("{seed}-{step}"));
            log.push((d, i, op));
            match op {
                0 => claim(
                    &mut s[d],
                    &format!("w{i}"),
                    &tag,
                    [None, Some(true), Some(false)][r.below(3) as usize],
                ),
                1 if s[d].material(&id).is_ok() => {
                    edit(&mut s[d], &id, &tag, |v| v.notes = tag.clone())
                }
                2 if r.below(6) == 0 && s[d].material(&id).is_ok() => remove(&mut s[d], &id, &tag),
                3 => {
                    let file = r.below(5);
                    s[d].import_knowledge(
                        &word(
                            &format!("t{i}"),
                            &format!("file{file}:{i}"),
                            file % 2 == 0,
                            [7, 7, 9, 3, 5][file as usize],
                        ),
                        10,
                    )
                    .ok();
                }
                4 | 5 if s[d].material(&id).is_ok() => {
                    let mut one = items[i].clone();
                    if let ReviewSubject::Material {
                        material_revision, ..
                    } = &mut one.subject
                    {
                        *material_revision = s[d].material(&id).unwrap().revision;
                    }
                    one.source = None;
                    let mode = ReviewMode::Practice {
                        items: vec![PracticeItem {
                            material_id: id.clone(),
                            source: None,
                        }],
                    };
                    let start = ReviewStart {
                        command_id: format!("s{tag}"),
                        session_id: ReviewSessionId(tag.clone()),
                        mode,
                    };
                    if let Ok(done) = s[d].review_start(&start, &[one], 100 + step) {
                        let q =
                            [AttemptQuality::Fluent, AttemptQuality::Missed][r.below(2) as usize];
                        let done = answer(&mut s[d], &done.session, &tag, 1000 + step, q);
                        if r.below(3) == 0 {
                            let u = undo(&mut s[d], &done, &format!("u{tag}"));
                            correct(&mut s[d], &u, &format!("c{tag}"), AttemptQuality::Missed);
                        }
                    }
                }
                _ => sync(&mut s, &pairs[r.below(3) as usize]),
            }
        }
        for _ in 0..4 {
            for p in &pairs {
                sync(&mut s, p);
            }
        }
        let state = |s: &ProfileStore| {
            (0..4)
                .map(|i| {
                    let target = |c: &str| KnowledgeKey {
                        target_id: format!("target {i}"),
                        ..key(c)
                    };
                    (
                        s.material(&material_id(&items[i]))
                            .ok()
                            .map(|m| m.content.notes),
                        known(s, &format!("w{i}")),
                        word_claim(s, &format!("t{i}")),
                        s.knowledge(&[target("meaning")]).unwrap()[0].assessed,
                    )
                })
                .collect::<Vec<_>>()
        };
        let all = [state(&s[0]), state(&s[1]), state(&s[2])];
        if all[0] != all[1] || all[1] != all[2] {
            wrong.push((seed, all));
        }
        let attempts = |n: &str| count(&dir, n, "SELECT count(*) FROM review_attempts");
        if attempts("a") != attempts("b") || attempts("b") != attempts("c") {
            wrong.push((seed + 1000, Default::default()));
        }
    }
    for w in wrong.iter().take(4) {
        println!("{w:#?}");
    }
    assert!(
        wrong.is_empty(),
        "{} of 60 runs disagree: {:?}",
        wrong.len(),
        wrong.iter().map(|w| w.0).collect::<Vec<_>>()
    );
}

// ------------------------------------------------------------ profiles written by the real b2e39c50
// p1: this version, p2: b2e39c50, p3: this version again. All share the folder in R2.
/// A reply is being written while the learner restores a backup from before that conversation turn.
#[test]
fn t15_a_reply_that_ends_after_a_restore_changes_nothing() {
    let (dir, mut store, thread) = chat::fixture();
    let copy = dir.path().join("copy");
    store.copy_to(&copy).unwrap();
    let turn = chat::send(&mut store, &thread, "turn");
    store.replace_from(&copy, "1").unwrap();
    let late = catch_unwind(AssertUnwindSafe(|| chat::finish(&mut store, &turn)));
    println!(
        "the late reply: {}",
        if late.is_ok() { "accepted" } else { "refused" }
    );
    let again = chat::send(&mut store, &thread, "again");
    chat::finish(&mut store, &again);
    let sound: String = Connection::open(dir.path().join("profile.sqlite"))
        .unwrap()
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sound, "ok");
    assert!(
        late.is_err(),
        "a reply of the replaced profile entered the restored one"
    );
}

/// Both devices hold both answers; they arrived in a different order.
#[test]
fn t04e_history_can_still_be_tidied_after_an_older_answer_arrived_late() {
    let (_d, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let (sa, sb) = (
        start(&mut a, "a", one, practice(one)),
        start(&mut b, "b", one, practice(one)),
    );
    answer(&mut a, &sa, "a", 1000, AttemptQuality::Fluent);
    answer(&mut b, &sb, "b", 2000, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    let tidy = |s: &mut ProfileStore| {
        s.compact_history("tidy", true, NOW)
            .map(|m| m.intervals)
            .map_err(|e| e.to_string())
    };
    let (ra, rb) = (tidy(&mut a), tidy(&mut b));
    let again = b
        .compact_history("another day", true, NOW + 86400)
        .map(|m| m.intervals)
        .map_err(|e| e.to_string());
    assert!(
        ra.is_ok() && rb.is_ok(),
        "A {ra:?}, B {rb:?}, B another day {again:?}"
    );
}
/// Two exports of one old profile, months apart, each imported on one device. A word keeps its origin.
#[test]
fn t16_one_word_from_two_exports_ends_the_same_on_both_devices() {
    let (_d, mut a, mut b, peer) = two();
    a.import_knowledge(&word("river", "mlearn-v2:word:en:river", false, 100), 10)
        .unwrap();
    b.import_knowledge(&word("river", "mlearn-v2:word:en:river", true, 200), 20)
        .unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (word_claim(&a, "river"), word_claim(&b, "river")),
        (Some(true), Some(true)),
        "(A, B)"
    );
}
#[test]
fn t17_a_lost_message_in_the_middle_of_a_session_is_filled_by_the_direct_sync() {
    let (_d, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    let s = next(&mut a, &s, "next-1");
    let s = answer(&mut a, &s, "two", 202, AttemptQuality::Fluent);
    let values: Vec<Value> = take(&a, &peer, true, true)
        .iter()
        .flat_map(|m| serde_json::from_slice::<Vec<Value>>(m).unwrap())
        .collect();
    for v in values
        .into_iter()
        .filter(|v| !v["commandId"].as_str().unwrap().starts_with("one-"))
    {
        receive(&mut b, &peer, &serde_json::to_vec(&[v]).unwrap()).ok();
    }
    both(&mut a, &mut b, &peer);
    assert_eq!(session(&b, &s.id), Some(s));
}

/// Answers the previous version recorded name neither their time nor what they followed.
#[test]
fn answers_and_a_session_from_the_previous_version_agree_after_the_first_sync() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "card");
    both(&mut a, &mut b, &peer);
    let one = std::slice::from_ref(&item);
    let (sa, sb) = (
        start(&mut a, "a", one, practice(one)),
        start(&mut b, "b", one, practice(one)),
    );
    answer(&mut b, &sb, "b", 2000, AttemptQuality::Missed);
    answer(&mut a, &sa, "a", 1000, AttemptQuality::Fluent);
    drop((a, b));
    for name in ["a", "b"] {
        sql(&dir, name, "UPDATE device_journal SET clock=sequence,
                payload=json_remove(payload,'$.after','$.answer','$.conditions','$.schedule') WHERE kind='review';
            DELETE FROM review_answers; DELETE FROM review_answers_seen;");
    }
    let (mut a, mut b) = (open(&dir, "a"), open(&dir, "b"));
    both(&mut a, &mut b, &peer);
    assert_eq!(
        (assessed(&a, "meaning"), assessed(&b, "meaning")),
        (Some(false), Some(false)),
        "(A, B)"
    );
}
