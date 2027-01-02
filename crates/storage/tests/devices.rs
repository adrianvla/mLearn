//! Paired devices: what one learner does on several of them ends the same everywhere.
#[path = "support/conversation.rs"]
pub mod chat;
#[path = "support/review.rs"]
pub mod support;
use mlearn_core::history::{
    Answer, Change, Correction, Edit, Event, EventId, Got, Import, Judge, KnowledgeState, LinkEnd,
    LinkUse, Need, Origin, Part, Releases, Said, Say, Stamp, Understood, Way,
};
use mlearn_core::*;
use mlearn_storage::*;
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::panic::{catch_unwind, AssertUnwindSafe};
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

fn receive(to: &mut ProfileStore, peer: &str, message: &[u8]) -> Result<(), StorageError> {
    for value in serde_json::from_slice::<Vec<Value>>(message)? {
        if value["kind"] == "piece" {
            if let Some((id, entry)) = to.receive_piece(peer, &value)? {
                to.receive_entry(peer, &serde_json::from_value(entry)?)?;
                to.forget_pieces(peer, &id)?;
            }
        } else {
            to.receive_entry(peer, &serde_json::from_value(value)?)?;
        }
    }
    Ok(())
}
/// The messages one route would send now, acknowledged as sent.
fn take(from: &ProfileStore, peer: &str, relay: bool) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    loop {
        let (end, batch) = from.device_batch(peer, relay).unwrap();
        if batch.is_empty() {
            return all;
        }
        let messages = device_messages(&batch).unwrap();
        assert!(messages.iter().all(|message| message.len() + 16 <= 262_144));
        all.extend(messages);
        if relay {
            from.relay_number(peer).unwrap();
            from.relay_posted(peer, end).unwrap();
        } else {
            from.acknowledge_device(peer, end).unwrap();
        }
    }
}
/// Every entry of some messages, each as a message of its own.
fn single(messages: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let values = messages.iter();
    let values = values.flat_map(|m| serde_json::from_slice::<Vec<Value>>(m).unwrap());
    values.map(|v| serde_json::to_vec(&[v]).unwrap()).collect()
}

fn give(to: &mut ProfileStore, peer: &str, messages: &[Vec<u8>]) {
    for message in messages {
        receive(to, peer, message).unwrap();
    }
    to.device_synced(peer).unwrap();
}

fn send(from: &ProfileStore, to: &mut ProfileStore, peer: &str) {
    let messages = take(from, peer, false);
    give(to, peer, &messages);
}

fn both(a: &mut ProfileStore, b: &mut ProfileStore, peer: &str) {
    send(a, b, peer);
    send(b, a, peer);
    send(a, b, peer);
}

const MINUTE: i64 = 60_000;
const YEAR: i64 = 365 * 24 * 60 * MINUTE;
fn link(entry: &str) -> LinkEnd {
    tested(entry, "meaning")
}
/// Which package release the links come from.
fn releases() -> Releases {
    [("x".to_owned(), "1".to_owned())].into()
}
/// The learner's own word about an entry.
fn tap(store: &mut ProfileStore, entry: &str, id: &str, t: i64, said: fn(LinkEnd) -> Said) {
    let id = EventId::of("command", &[id]);
    let on = link(entry);
    let make = |stamp| {
        Event::Say(Say {
            stamp,
            environment: Environment::Reader.into(),
            rel: releases(),
            cue: vec![],
            scaffolds: vec![],
            said: said(on),
        })
    };
    assert!(store
        .record_event(&id, Clock { t, z: 0 }, &[], make)
        .unwrap());
}
fn change(store: &mut ProfileStore, id: &str, of: &EventId, t: i64, change: Change) {
    let id = EventId::of("command", &[id]);
    let of = of.clone();
    let make = |stamp| Event::Edit(Edit { stamp, of, change });
    assert!(store
        .record_event(&id, Clock { t, z: 0 }, &[], make)
        .unwrap());
}
/// Every part of a card answered again.
fn replaced(entry: &str, got: Got) -> Change {
    let parts = ["meaning", "reading"].into_iter().zip(1..);
    let parts = parts.map(|(ability, was)| Correction {
        was,
        need: Need::Link(LinkUse {
            of: tested(entry, ability),
            number: None,
        }),
        got,
        judge: Judge::Learner,
        how: None,
        free: false,
        raw: None,
    });
    Change::Replace {
        rel: releases(),
        parts: parts.collect(),
    }
}
fn state(store: &ProfileStore, entry: &str) -> KnowledgeState {
    store.link_states(&[link(entry)]).unwrap()[0]
}
fn rows(dir: &TempDir, name: &str, query: &str) -> Vec<String> {
    let db = Connection::open(dir.path().join(name)).unwrap();
    let mut statement = db.prepare(query).unwrap();
    let rows = statement.query_map([], |r| r.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}
/// The whole history, and everything worked out from it.
fn history(dir: &TempDir, name: &str) -> Vec<String> {
    [
        "SELECT id||body FROM event ORDER BY id",
        "SELECT json_array(link,now,tested,last_at) FROM state ORDER BY link",
        "SELECT json_array(id,t,at,item,question,quality) FROM answered ORDER BY id",
        "SELECT json_array(item,t,id) FROM copied ORDER BY id",
        "SELECT json_array(id,link,got,right,proof,helped) FROM result ORDER BY id,link",
    ]
    .into_iter()
    .flat_map(|query| rows(dir, name, query))
    .collect()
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
                drawn: Vec::new(),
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

fn count(dir: &TempDir, name: &str, query: &str) -> i64 {
    Connection::open(dir.path().join(name))
        .unwrap()
        .query_row(query, [], |r| r.get(0))
        .unwrap()
}

fn content(phrase: &str, meaning: &str) -> MaterialContent {
    MaterialContent {
        package_id: "package".into(),
        item_id: None,
        package_revision: None,
        sense: None,
        phrase: phrase.into(),
        sound: "".into(),
        meaning: meaning.into(),
        context: "".into(),
        notes: "".into(),
        examples: vec![],
        source: None,
        attachments: vec![],
    }
}

/// An Anki note, imported as the runtime imports it.
fn import_for(
    store: &mut ProfileStore,
    origin: &str,
    material_id: Option<MaterialId>,
    phrase: &str,
    meaning: &str,
    modified: i64,
) -> Result<(ExchangeOutcome, MaterialId), StorageError> {
    store.import_exchange_record(
        &ExchangeRecord {
            origin: origin.into(),
            format: ExchangeFormat::Anki,
            material_id,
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
            membership: None,
            read_by: String::new(),
            excluded: false,
            now_ms: 2000,
        },
        &[],
    )
}
fn import(
    store: &mut ProfileStore,
    origin: &str,
    phrase: &str,
    meaning: &str,
    modified: i64,
) -> Result<(ExchangeOutcome, MaterialId), StorageError> {
    import_for(store, origin, None, phrase, meaning, modified)
}

fn begin(
    store: &mut ProfileStore,
    id: &str,
    items: &[ReviewAdmission],
    mode: SessionMode,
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

const NOW: i64 = 1_735_689_600;

/// One card reviewed in a session of its own.
fn review(
    store: &mut ProfileStore,
    item: &ReviewAdmission,
    id: &str,
    now: i64,
    quality: AttemptQuality,
) -> (ReviewSession, EventId) {
    let mode = practice(std::slice::from_ref(item));
    let session = begin(store, id, std::slice::from_ref(item), mode, now);
    let link = item.question.parts[0].link.clone();
    let done = answer(store, &session, id, now, quality);
    let newest = store
        .evidence(&EvidenceQuery { link, after: None })
        .unwrap();
    (done, EventId::parse(&newest.items[0].id).unwrap())
}

// ------------------------------------------------------------ the history

#[test]
fn relay_and_direct_sync_mixed_out_of_order_and_twice_add_every_event_once() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    let (done, _) = review(&mut a, &item, "one", NOW, AttemptQuality::Fluent);
    let undone = undo(&mut a, &done, "undo");
    correct(&mut a, &undone, "correct", AttemptQuality::Missed);
    tap(&mut a, "word", "tap", NOW * 1000, Said::Known);
    let mut messages = single(&take(&a, &peer, true));
    messages.extend(single(&take(&a, &peer, false)));
    // The changes arrive before the answer they change.
    messages.reverse();
    give(&mut b, &peer, &messages);
    give(&mut b, &peer, &messages);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    // The answer, what its solution showed, the correction and the tap.
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM event"), 4);
    assert_eq!(state(&b, "stable"), KnowledgeState::Unknown);
}

#[test]
fn what_the_relay_lost_comes_with_the_next_direct_sync() {
    let (dir, mut a, mut b, peer) = two();
    for (n, entry) in ["one", "two", "three"].into_iter().enumerate() {
        let t = NOW * 1000 + n as i64 * MINUTE;
        tap(&mut a, entry, entry, t, Said::Known);
    }
    let mut messages = single(&take(&a, &peer, true));
    messages.remove(1);
    give(&mut b, &peer, &messages);
    assert_eq!(state(&b, "two"), KnowledgeState::Untracked);
    send(&a, &mut b, &peer);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

#[test]
fn the_later_tap_wins_on_both_devices() {
    let (_dir, mut a, mut b, peer) = two();
    for n in 0..10 {
        let t = NOW * 1000 + n * MINUTE;
        tap(
            &mut a,
            &format!("other {n}"),
            &format!("a-{n}"),
            t,
            Said::Known,
        );
    }
    tap(&mut a, "word", "a", (NOW + 86_400) * 1000, Said::Known);
    tap(
        &mut b,
        "word",
        "b",
        (NOW + 2 * 86_400) * 1000,
        Said::Unknown,
    );
    both(&mut a, &mut b, &peer);
    assert_eq!(
        [state(&a, "word"), state(&b, "word")],
        [KnowledgeState::Unknown; 2]
    );
}

#[test]
fn a_tap_after_a_wrong_clock_was_put_right_still_wins() {
    let (dir, mut a, mut b, peer) = two();
    tap(&mut a, "word", "ahead", NOW * 1000 + 4 * YEAR, Said::Known);
    both(&mut a, &mut b, &peer);
    // The clock is right again on A, and B never had a wrong one.
    tap(&mut a, "word", "a", NOW * 1000, Said::Unknown);
    both(&mut a, &mut b, &peer);
    assert_eq!(state(&b, "word"), KnowledgeState::Unknown);
    tap(&mut b, "word", "b", NOW * 1000 + MINUTE, Said::Known);
    both(&mut a, &mut b, &peer);
    assert_eq!(state(&a, "word"), KnowledgeState::Known);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

/// Repair finding 6.
#[test]
fn an_answer_with_a_clock_far_ahead_does_not_hide_the_answers_after_it() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    both(&mut a, &mut b, &peer);
    let ahead = NOW + 4 * YEAR / 1000;
    review(&mut a, &item, "ahead", ahead, AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    for (n, quality) in [(1, AttemptQuality::Fluent), (2, AttemptQuality::Missed)] {
        let at = NOW + n * 60;
        practise(&mut b, &item, &format!("b-{n}"), at, quality);
        both(&mut a, &mut b, &peer);
    }
    assert_eq!(
        [state(&a, "stable"), state(&b, "stable")],
        [KnowledgeState::Unknown; 2]
    );
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

/// Repair finding 5.
#[test]
fn an_answer_that_arrives_after_its_item_was_removed_still_counts() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    both(&mut a, &mut b, &peer);
    remove(&mut b, &material_id(&item), "gone");
    review(&mut a, &item, "late", NOW, AttemptQuality::Fluent);
    both(&mut a, &mut b, &peer);
    assert_eq!(state(&b, "stable"), KnowledgeState::Known);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

/// Repair finding 4.
#[test]
fn a_third_device_and_a_restored_one_get_every_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, mut c) = (open(&dir, "a"), open(&dir, "b"), open(&dir, "c"));
    let (ab, bc) = (pair(&a, &b, 1), pair(&b, &c, 2));
    let item = admission(&mut a, "river");
    let copy = dir.path().join("copy");
    a.copy_to(&copy).unwrap();
    let (_, of) = review(&mut a, &item, "a", NOW, AttemptQuality::Missed);
    both(&mut a, &mut b, &ab);
    practise(&mut b, &item, "b", NOW + 60, AttemptQuality::Fluent);
    change(&mut b, "b-undo", &of, (NOW + 120) * 1000, Change::Undo);
    both(&mut b, &mut c, &bc);
    assert_eq!(history(&dir, "b"), history(&dir, "c"));

    // A goes back to before its own answer, and gets it back from the others.
    both(&mut a, &mut b, &ab);
    a.replace_from(&copy, "copy").unwrap();
    assert!(a.device_peers().unwrap().is_empty());
    assert_eq!(state(&a, "stable"), KnowledgeState::Untracked);
    let ac = pair(&a, &c, 3);
    practise(&mut a, &item, "again", NOW + 180, AttemptQuality::Missed);
    both(&mut a, &mut c, &ac);
    both(&mut b, &mut c, &bc);
    assert_eq!(history(&dir, "a"), history(&dir, "c"));
    assert_eq!(history(&dir, "b"), history(&dir, "c"));
    assert_eq!(state(&b, "stable"), KnowledgeState::Unknown);
    // Three answers, each with its solution, and one taken back.
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM event"), 7);
}

/// Repair finding 7: the later decision about one answer wins, wherever it was made.
#[test]
fn one_answer_changed_on_both_devices_ends_with_the_later_change() {
    let missed = || replaced("stable", Got::Wrong);
    let right = || replaced("stable", Got::Right);
    let cases = [
        ([missed(), right()], KnowledgeState::Known),
        ([right(), missed()], KnowledgeState::Unknown),
        ([Change::Undo, missed()], KnowledgeState::Unknown),
        ([missed(), Change::Undo], KnowledgeState::Untracked),
    ];
    for ([first, second], expected) in cases {
        for a_first in [true, false] {
            let (dir, mut a, mut b, peer) = two();
            let item = admission(&mut a, "river");
            let (_, of) = review(&mut a, &item, "one", NOW, AttemptQuality::Struggled);
            both(&mut a, &mut b, &peer);
            let (one, other) = if a_first {
                (&mut a, &mut b)
            } else {
                (&mut b, &mut a)
            };
            change(one, "first", &of, (NOW + 60) * 1000, first.clone());
            change(other, "second", &of, (NOW + 120) * 1000, second.clone());
            both(&mut a, &mut b, &peer);
            assert_eq!([state(&a, "stable"), state(&b, "stable")], [expected; 2]);
            assert_eq!(history(&dir, "a"), history(&dir, "b"));
        }
    }
}

#[test]
fn both_devices_agree_about_a_card_answered_on_both() {
    for (first, second) in [(NOW, NOW + 300), (NOW + 300, NOW), (NOW, NOW)] {
        let (dir, mut a, mut b, peer) = two();
        let item = admission(&mut a, "river");
        both(&mut a, &mut b, &peer);
        review(&mut a, &item, "a", first, AttemptQuality::Fluent);
        let (done, _) = review(&mut b, &item, "b", second, AttemptQuality::Missed);
        both(&mut a, &mut b, &peer);
        assert_eq!(history(&dir, "a"), history(&dir, "b"));
        take_back(&mut b, &done, "undo");
        both(&mut a, &mut b, &peer);
        assert_eq!(history(&dir, "a"), history(&dir, "b"));
    }
}

#[test]
fn an_event_of_a_later_version_is_passed_on_unread() {
    let dir = tempfile::tempdir().unwrap();
    let (a, mut b, mut c) = (open(&dir, "a"), open(&dir, "b"), open(&dir, "c"));
    let (ab, bc) = (pair(&a, &b, 1), pair(&b, &c, 2));
    let entry = JournalEntry {
        kind: EntryKind::Event,
        command_id: EventId::of("later", &["1"]).to_string(),
        payload: Value::String(r#"{"k":"later/9","deep":[1,"二"]}"#.into()),
        clock: 1,
    };
    b.receive_entry(&ab, &entry).unwrap();
    both(&mut b, &mut c, &bc);
    assert_eq!(history(&dir, "c"), history(&dir, "b"));
    assert_eq!(count(&dir, "c", "SELECT count(*) FROM event"), 1);
    assert!(take(&b, &ab, false).is_empty(), "it is not sent back");
}

#[test]
fn a_large_answer_is_joined_after_a_restart_once() {
    let (dir, mut a, mut b, peer) = two();
    let mut item = admission(&mut a, "river");
    item.question.cue = "\"長い\" ".repeat(1200);
    for n in 0..20 {
        practise(
            &mut a,
            &item,
            &format!("{n}"),
            NOW + n,
            AttemptQuality::Fluent,
        );
    }
    let messages = take(&a, &peer, false);
    let cut = messages.len() - 2;
    for message in &messages[..cut] {
        receive(&mut b, &peer, message).unwrap();
    }
    drop(b);
    let mut b = open(&dir, "b");
    let mut again = messages.clone();
    again.reverse();
    give(&mut b, &peer, &messages);
    give(&mut b, &peer, &again);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

fn practise(
    store: &mut ProfileStore,
    item: &ReviewAdmission,
    id: &str,
    now: i64,
    quality: AttemptQuality,
) -> ReviewSession {
    let mut item = item.clone();
    if let ReviewSubject::Material {
        material_id,
        material_revision,
    } = &mut item.subject
    {
        *material_revision = store.material(material_id).unwrap().revision;
    }
    let items = [item];
    let session = begin(store, id, &items, practice(&items), now);
    answer(store, &session, id, now, quality)
}

// ------------------------------------------------------------ items

/// Items, removals and claims delivered one by one, backwards and twice, end the same everywhere.
#[test]
fn items_and_removals_out_of_order_end_the_same_on_three_devices() {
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
    }
    remove(b, &gone, "b-remove");
    edit(c, &gone, "c-edit-gone", |v| v.notes = "late".into());
    let backwards = |from: &ProfileStore, to: &mut ProfileStore, peer: &str| {
        let mut entries = single(&take(from, peer, false));
        entries.reverse();
        entries.extend(entries.clone());
        give(to, peer, &entries);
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
    assert_eq!(notes(a), notes(b));
    assert_eq!(notes(b), notes(c));
    assert!([&*a, &*b, &*c].iter().all(|s| s.material(&gone).is_err()));
}

/// A paired device whose journal carries the largest clock must not end sync for this one.
#[test]
fn changes_still_leave_after_a_peer_used_the_last_clock() {
    let (_dir, mut a, mut b, peer) = two();
    let last = JournalEntry {
        kind: EntryKind::MaterialRemove,
        command_id: "far".into(),
        payload: json!({"id": "far"}),
        clock: 9_007_199_254_740_991,
    };
    a.receive_entry(&peer, &last).unwrap();
    let id = material_id(&admission(&mut a, "made afterwards"));
    both(&mut a, &mut b, &peer);
    assert!(
        b.material(&id).is_ok(),
        "nothing made on A after that clock can ever reach B"
    );
}

#[test]
fn changes_still_leave_after_a_peer_used_the_last_accepted_clock() {
    let (_d, mut a, mut b, peer) = two();
    let last = JournalEntry {
        kind: EntryKind::MaterialRemove,
        command_id: "far".into(),
        clock: 8_000_000_000_000_000,
        payload: json!({"id": "far"}),
    };
    a.receive_entry(&peer, &last).unwrap();
    let id = material_id(&admission(&mut a, "made afterwards"));
    both(&mut a, &mut b, &peer);
    assert!(
        b.material(&id).is_ok(),
        "nothing made on A can reach B any more"
    );
}

/// The same deck, edited in Anki between the two imports; the devices sync afterwards.
#[test]
fn one_note_imported_on_both_devices_ends_the_same() {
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
fn an_edited_deck_imports_on_the_device_that_received_the_items_by_sync() {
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
fn the_same_deck_imports_on_b_after_the_learner_edited_the_item_there() {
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

#[test]
fn an_item_removed_here_and_imported_again_stays_removed_everywhere() {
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
fn an_item_edited_or_removed_while_its_picture_is_missing_ends_as_the_learner_left_it() {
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

/// Time to open a profile and sync while many illustrated items wait for their pictures.
#[test]
fn many_waiting_items_do_not_make_the_profile_slow_to_open() {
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

#[test]
fn one_deck_imported_on_both_devices_with_an_edit_in_between_ends_the_same() {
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
fn the_same_with_a_newer_deck() {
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
fn the_same_with_an_item_the_learner_excluded() {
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
fn a_learner_edit_that_won_is_not_overwritten_by_the_next_deck() {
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
fn two_removed_notes_that_say_the_same_stay_removed_when_the_deck_is_imported_on_the_other_device()
{
    let (dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    let (_, other) = import(&mut a, "anki:note:2", "river", "x", 100).unwrap();
    assert_ne!(
        id, other,
        "another setup can find another word in each note"
    );
    both(&mut a, &mut b, &peer);
    remove(&mut a, &id, "gone");
    remove(&mut a, &other, "gone too");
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
fn a_correction_of_one_of_two_equal_notes_reaches_the_other_device() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, first) = import(&mut a, "anki:note:1", "river", "x", 100).unwrap();
    let (_, second) = import(&mut a, "anki:note:2", "river", "x", 100).unwrap();
    both(&mut a, &mut b, &peer);
    import(&mut b, "anki:note:2", "river", "corrected", 200).unwrap();
    both(&mut a, &mut b, &peer);
    for store in [&a, &b] {
        assert_eq!(meaning(store, &first).as_deref(), Some("x"));
        assert_eq!(meaning(store, &second).as_deref(), Some("corrected"));
    }
}

#[test]
fn an_item_removed_on_both_devices_and_imported_on_a_third_stays_away() {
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

/// A reply is being written while the learner restores a backup from before that conversation turn.
#[test]
fn a_reply_that_ends_after_a_restore_changes_nothing() {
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

/// Repair finding 1.
#[test]
fn an_item_sent_to_anki_is_not_doubled_when_the_other_device_pulls_the_deck() {
    let (dir, mut a, mut b, peer) = two();
    let id = material_id(&admission(&mut a, "river"));
    both(&mut a, &mut b, &peer);
    import_for(
        &mut a,
        "anki:note:7",
        Some(id.clone()),
        "river",
        "answer",
        100,
    )
    .unwrap();
    both(&mut a, &mut b, &peer);
    for store in [&mut b, &mut a] {
        let pulled = import(store, "anki:note:7", "river", "answer", 100).unwrap();
        assert_eq!(pulled.1, id);
    }
    both(&mut a, &mut b, &peer);
    for name in ["a", "b"] {
        assert_eq!(count(&dir, name, "SELECT count(*) FROM materials"), 1);
    }
}

/// Repair finding 2.
#[test]
fn an_older_deck_never_replaces_a_newer_one() {
    let (_dir, mut a, mut b, peer) = two();
    let (_, id) = import(&mut a, "anki:note:1", "river", "newest", 900).unwrap();
    for n in 1..=5 {
        let text = format!("old {n}");
        import(&mut b, "anki:note:1", "river", &text, 100 * n).unwrap();
    }
    both(&mut a, &mut b, &peer);
    let newest = Some("newest".to_owned());
    assert_eq!(
        [meaning(&a, &id), meaning(&b, &id)],
        [newest.clone(), newest]
    );
}

#[test]
fn offline_removal_beats_concurrent_edit_and_never_resurrects() {
    let (_dir, mut a, mut b, peer) = two();
    let removed = material_id(&admission(&mut a, "removed"));
    let shared = material_id(&admission(&mut a, "shared"));
    send(&a, &mut b, &peer);

    // Offline: A edits what B removes; both edit the shared item.
    edit(&mut a, &removed, "a-edit-removed", |v| {
        v.notes = "kept?".into()
    });
    let revision = b.material(&removed).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove".into(),
        id: removed.clone(),
        expected_revision: revision,
    })
    .unwrap();
    edit(&mut a, &shared, "a-edit", |v| v.notes = "from a".into());
    edit(&mut b, &shared, "b-edit", |v| v.notes = "from b".into());
    send(&a, &mut b, &peer);
    send(&b, &mut a, &peer);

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
    send(&b, &mut a, &peer);
    assert_ne!(recreated, removed);
    assert!(a.material(&recreated).is_ok());
    assert!(a.material(&removed).is_err());
}

#[test]
fn edit_lost_to_offline_removal_is_listed_on_both_devices() {
    let (_dir, mut a, mut b, peer) = two();
    let id = material_id(&admission(&mut a, "river"));
    send(&a, &mut b, &peer);

    edit(&mut a, &id, "a-edit", |v| v.notes = "offline notes".into());
    let revision = b.material(&id).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove".into(),
        id: id.clone(),
        expected_revision: revision,
    })
    .unwrap();
    send(&b, &mut a, &peer);
    send(&a, &mut b, &peer);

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
    edit(&mut a, &seen, "a-edit-seen", |v| v.notes = "seen".into());
    send(&a, &mut b, &peer);
    let revision = b.material(&seen).unwrap().revision;
    b.remove_material(&MaterialRemove {
        command_id: "b-remove-seen".into(),
        id: seen,
        expected_revision: revision,
    })
    .unwrap();
    send(&b, &mut a, &peer);
    assert_eq!(a.device_conflicts().unwrap().len(), 1);
    assert_eq!(b.device_conflicts().unwrap().len(), 1);
}

#[test]
fn an_item_with_a_picture_appears_at_once_and_names_the_file_that_is_missing() {
    let (dir, mut a, mut b, peer) = two();
    a.register_authored_media(&picture()).unwrap();
    let id = material_id(&admission(&mut a, "lantern"));
    illustrate(&mut a, &id, "illustrated", true);
    tap(&mut a, "after", "after", NOW * 1000, Said::Known);
    send(&a, &mut b, &peer);

    assert_eq!(state(&b, "after"), KnowledgeState::Known);
    assert!(b.device_conflicts().unwrap().is_empty());
    let here = b.material(&id).unwrap();
    assert_eq!(here.content, a.material(&id).unwrap().content);
    assert_eq!(here.awaited, [picture().id]);
    assert_eq!(here.media, [picture()]);
    assert_eq!(b.awaited_media().unwrap(), [picture()]);
    // A backup lists only files that are here.
    assert!(b.all_authored_media().unwrap().is_empty());

    // It can be edited before its file is here, and passed on to a third device.
    edit(&mut b, &id, "b-edit", |v| v.notes = "mine".into());
    let mut c = open(&dir, "c");
    let other = pair(&b, &c, 4);
    send(&b, &mut c, &other);
    assert_eq!(c.material(&id).unwrap().awaited, [picture().id]);

    let questions = b.candidate_mark().unwrap();
    b.register_authored_media(&picture()).unwrap();
    assert!(b.material(&id).unwrap().awaited.is_empty());
    assert!(b.awaited_media().unwrap().is_empty());
    // Review can ask more about it now.
    assert_ne!(b.candidate_mark().unwrap(), questions);
}

#[test]
fn a_record_of_an_unknown_kind_is_kept_whole_and_listed() {
    let (dir, _a, b, peer) = two();
    let later = json!({"kind": "later", "commandId": "later-1", "payload": {"deep": [1, "二"]}, "clock": 4});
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
fn a_change_made_here_is_later_than_one_that_still_waits() {
    let (dir, _a, mut b, peer) = two();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    // The clock of the other device is ahead, and what it sent cannot be read here yet.
    let ahead = i64::try_from(now.as_micros()).unwrap() + 3_600_000_000;
    let entry = JournalEntry {
        kind: EntryKind::MaterialPut,
        command_id: "unreadable".into(),
        payload: json!({}),
        clock: ahead,
    };
    b.receive_entry(&peer, &entry).unwrap();
    admission(&mut b, "mine");
    let db = rusqlite::Connection::open(dir.path().join("b")).unwrap();
    let mine: i64 = db
        .query_row("SELECT clock FROM device_journal", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mine, ahead + 1);
}

#[test]
fn a_waiting_change_is_named_by_what_it_is() {
    for (kind, named) in [
        (EntryKind::Event, DeviceConflictKind::Knowledge),
        (EntryKind::AnkiLayout, DeviceConflictKind::Material),
        (EntryKind::MaterialPut, DeviceConflictKind::Material),
    ] {
        let (_dir, _a, mut b, peer) = two();
        let entry = JournalEntry {
            kind,
            command_id: "unreadable".into(),
            payload: json!({}),
            clock: 1,
        };
        b.receive_entry(&peer, &entry).unwrap();
        let waiting = b.device_conflicts().unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].kind, named, "{kind:?}");
    }
}

#[test]
fn where_an_import_came_from_goes_to_other_devices_and_not_back() {
    let (dir, mut a, mut b, peer) = two();
    import(&mut a, "anki:note:1", "river", "meaning", 100).unwrap();
    send(&a, &mut b, &peer);
    let origins = |store: &ProfileStore, peer: &str| {
        let entries = single(&take(store, peer, false)).into_iter();
        let entries = entries.map(|m| serde_json::from_slice::<Vec<Value>>(&m).unwrap());
        entries.filter(|m| m[0]["kind"] == "exchange_origin").count()
    };
    assert_eq!(origins(&b, &peer), 0, "sent back to where it came from");
    let c = open(&dir, "c");
    assert_eq!(origins(&b, &pair(&b, &c, 4)), 1);
}

#[test]
fn a_removal_that_was_taken_back_is_undone_on_every_device_in_any_order() {
    let (dir, mut a, mut b, peer) = two();
    a.register_authored_media(&picture()).unwrap();
    let id = material_id(&admission(&mut a, "lantern"));
    illustrate(&mut a, &id, "illustrated", true);
    both(&mut a, &mut b, &peer);
    let whole = a.material(&id).unwrap().content;

    remove(&mut a, &id, "gone");
    a.restore_material("back", &id).unwrap();
    let mut entries = single(&take(&a, &peer, false));
    entries.reverse();
    entries.extend(entries.clone());
    give(&mut b, &peer, &entries);
    for store in [&a, &b] {
        assert_eq!(store.material(&id).unwrap().content, whole);
        assert!(store.device_conflicts().unwrap().is_empty());
    }

    // Removed again, on the other device, and an edit made here meanwhile does not bring it back.
    remove(&mut b, &id, "gone again");
    edit(&mut a, &id, "late", |v| v.notes = "late".into());
    both(&mut a, &mut b, &peer);
    assert!(a.material(&id).is_err() && b.material(&id).is_err());
    // A device that never had it learns everything backwards.
    let mut c = open(&dir, "c");
    let other = pair(&a, &c, 4);
    let mut entries = single(&take(&a, &other, false));
    entries.reverse();
    give(&mut c, &other, &entries);
    assert!(c.material(&id).is_err());
    a.restore_material("back again", &id).unwrap();
    send(&a, &mut c, &other);
    send(&a, &mut b, &peer);
    for store in [&a, &b, &c] {
        assert_eq!(store.material(&id).unwrap().content.notes, "late");
    }
}

#[test]
fn unpairing_and_pairing_again_doubles_and_loses_nothing() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    review(&mut a, &item, "one", NOW, AttemptQuality::Fluent);
    let messages = take(&a, &peer, false);
    receive(&mut b, &peer, &messages[0]).unwrap();
    a.unpair_device(&peer).unwrap();
    b.unpair_device(&peer).unwrap();
    edit(&mut b, &material_id(&item), "b-edit", |v| {
        v.notes = "b".into()
    });
    practise(&mut a, &item, "two", NOW + 60, AttemptQuality::Fluent);
    let peer = pair(&a, &b, 9);
    both(&mut a, &mut b, &peer);
    both(&mut a, &mut b, &peer);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    // Two answers, each with its solution.
    assert_eq!(count(&dir, "b", "SELECT count(*) FROM event"), 4);
    assert_eq!(a.material(&material_id(&item)).unwrap().content.notes, "b");
}

#[test]
fn an_old_backup_restored_then_synced_gets_everything_back() {
    let (dir, mut a, mut b, peer) = two();
    let kept = material_id(&admission(&mut a, "kept"));
    let removed = material_id(&admission(&mut a, "removed"));
    let copy = dir.path().join("backup");
    // What the relay still holds belongs to the pairing, which no backup has.
    take(&a, &peer, true);
    a.copy_to(&copy).unwrap();
    check_copy(&copy).unwrap();
    assert_eq!(count(&dir, "backup", "SELECT count(*) FROM device_unconfirmed"), 0);
    remove(&mut a, &removed, "remove");
    edit(&mut a, &kept, "edit", |v| v.notes = "newer".into());
    tap(&mut a, "word", "word", NOW * 1000, Said::Known);
    both(&mut a, &mut b, &peer);
    a.replace_from(&copy, "copy").unwrap();
    // It is another device now, so what it does next is never mistaken for what it did before.
    tap(&mut a, "other", "after", NOW * 1000, Said::Unknown);
    let peer = pair(&a, &b, 8);
    both(&mut a, &mut b, &peer);
    assert_eq!(a.material(&kept).unwrap().content.notes, "newer");
    assert!(a.material(&removed).is_err());
    assert_eq!(state(&a, "word"), KnowledgeState::Known);
    assert_eq!(state(&b, "other"), KnowledgeState::Unknown);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
}

/// No entry of a paired but broken device may stop sync, crash this one, or keep its profile closed.
#[test]
fn no_received_entry_stops_sync_or_closes_the_profile() {
    let (dir, mut a, mut b, peer) = two();
    let (s, _) = studied(&mut a, "session", 3);
    let s = answer(&mut a, &s, "one", 102, AttemptQuality::Fluent);
    take_back(&mut a, &s, "undo");
    tap(&mut a, "word", "tap", NOW * 1000, Said::Known);
    let entries: Vec<Value> = take(&a, &peer, false)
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
                .for_each(|(k, v)| paths(v, format!("{at}/{}", k.replace('/', "~1")), all)),
            Value::Array(list) => list
                .iter()
                .take(1)
                .for_each(|v| paths(v, format!("{at}/0"), all)),
            _ => {}
        }
    }
    let (mut tried, mut bad) = (0, Vec::new());
    for (index, entry) in entries.iter().enumerate() {
        // The text of an event is changed from the inside as well.
        let inside = entry["payload"]
            .as_str()
            .map(|text| serde_json::from_str::<Value>(text).unwrap());
        let mut all = Vec::new();
        paths(inside.as_ref().unwrap_or(entry), String::new(), &mut all);
        for path in all.iter().filter(|p| !p.is_empty()) {
            for value in &odd {
                let mut changed = inside.as_ref().unwrap_or(entry).clone();
                *changed.pointer_mut(path).unwrap() = value.clone();
                if inside.is_some() {
                    let text = changed.to_string();
                    changed = entry.clone();
                    changed["payload"] = text.into();
                    changed["commandId"] =
                        EventId::of("odd", &[&tried.to_string()]).to_string().into();
                }
                let Ok(changed) = serde_json::from_value::<JournalEntry>(changed) else {
                    continue;
                };
                tried += 1;
                let outcome = catch_unwind(AssertUnwindSafe(|| b.receive_entry(&peer, &changed)));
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
fn random_use_of_three_devices_ends_the_same_everywhere() {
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
        for p in pairs.iter().chain(&pairs) {
            sync(&mut s, p);
        }
        // One clock is an hour behind, another two years ahead.
        let off = [0, -3600, 2 * YEAR / 1000];
        let mut answers: Vec<(EventId, usize)> = Vec::new();
        for step in 0..40 {
            let (d, i, op) = (r.below(3) as usize, r.below(4) as usize, r.below(9));
            let (id, tag) = (material_id(&items[i]), format!("{seed}-{step}"));
            let (target, now) = (format!("target {i}"), NOW + 60 * step + off[d]);
            let here = s[d].material(&id).is_ok();
            match op {
                0 => {
                    let said = [Said::Known, Said::Unknown, Said::Withdraw, Said::Wrong];
                    let said = said[r.below(4) as usize];
                    tap(&mut s[d], &target, &tag, now * 1000, said);
                }
                1 if here => edit(&mut s[d], &id, &tag, |v| v.notes = tag.clone()),
                2 if here && r.below(3) == 0 => remove(&mut s[d], &id, &tag),
                // Refused where the item never was.
                2 if !here => {
                    let _ = s[d].restore_material(&tag, &id);
                }
                3 => {
                    let modified = r.below(5) as i64;
                    let (note, text) = (format!("anki:note:{i}"), format!("text {modified}"));
                    import(&mut s[d], &note, &note, &text, modified).unwrap();
                }
                4 | 5 if here => {
                    let quality = [
                        AttemptQuality::Fluent,
                        AttemptQuality::Missed,
                        AttemptQuality::Struggled,
                    ][r.below(3) as usize];
                    let done = if r.below(2) == 0 {
                        practise(&mut s[d], &items[i], &tag, now, quality)
                    } else {
                        let mut item = items[i].clone();
                        let mode = practice(std::slice::from_ref(&item));
                        let revision = s[d].material(&id).unwrap().revision;
                        item.subject = ReviewSubject::Material {
                            material_id: id.clone(),
                            material_revision: revision,
                        };
                        let start = ReviewStart {
                            command_id: format!("start-{tag}"),
                            session_id: ReviewSessionId(tag.clone()),
                            mode,
                        };
                        let Ok(started) = s[d].review_start(&start, &[item], now) else {
                            continue;
                        };
                        answer(&mut s[d], &started.session, &tag, now, quality)
                    };
                    let given = rows(
                        &dir,
                        ["a", "b", "c"][d],
                        "SELECT id FROM event WHERE json_extract(body,'$.k') LIKE 'answer/%' ORDER BY n DESC LIMIT 1",
                    );
                    answers.push((EventId::parse(&given[0]).unwrap(), i));
                    if r.below(3) == 0 {
                        let undone = undo(&mut s[d], &done, &format!("u{tag}"));
                        let quality = AttemptQuality::Missed;
                        correct(&mut s[d], &undone, &format!("c{tag}"), quality);
                    }
                }
                6 if !answers.is_empty() => {
                    let (of, i) = answers[r.below(answers.len() as u64) as usize].clone();
                    let what = [
                        Change::Undo,
                        replaced(&format!("target {i}"), Got::Wrong),
                        replaced(&format!("target {i}"), Got::Right),
                        Change::Erase,
                    ][r.below(4) as usize]
                        .clone();
                    let command = EventId::of("command", &[&tag]);
                    let make = |stamp| {
                        Event::Edit(Edit {
                            stamp,
                            of,
                            change: what,
                        })
                    };
                    let clock = Clock {
                        t: now * 1000,
                        z: 0,
                    };
                    // Refused where the answer has not arrived yet.
                    let _ = s[d].record_event(&command, clock, &[], make);
                }
                _ => sync(&mut s, &pairs[r.below(3) as usize]),
            }
        }
        for _ in 0..4 {
            for p in &pairs {
                sync(&mut s, p);
            }
        }
        let texts = "SELECT id||content||excluded FROM materials ORDER BY id";
        for other in ["b", "c"] {
            assert_eq!(history(&dir, "a"), history(&dir, other), "seed {seed}");
            assert_eq!(
                rows(&dir, "a", texts),
                rows(&dir, other, texts),
                "seed {seed}"
            );
        }
    }
}

/// A restored device goes on with the session that was open in the backup.
#[test]
fn the_same_card_answered_before_and_after_a_restore_gives_two_answers() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    both(&mut a, &mut b, &peer);
    // Both hold the same open card, as a device and what it was before its restore do.
    let (_, before) = review(&mut a, &item, "open", NOW, AttemptQuality::Fluent);
    let (_, after) = review(&mut b, &item, "open", NOW + 60, AttemptQuality::Missed);
    assert_ne!(before, after);
    both(&mut a, &mut b, &peer);
    let link = item.question.parts[0].link.clone();
    for store in [&a, &b] {
        let query = EvidenceQuery {
            link: link.clone(),
            after: None,
        };
        assert_eq!(store.evidence(&query).unwrap().items.len(), 2);
    }
    drop(dir);
}

/// An exported deck gets the date of today, also where nothing in it changed.
#[test]
fn a_newer_deck_with_the_same_card_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir, "a");
    let (_, id) = import(&mut store, "anki:note:1", "river", "stream", 100).unwrap();
    let before = store.material(&id).unwrap();
    let (outcome, _) = import(&mut store, "anki:note:1", "river", "stream", 200).unwrap();
    assert_eq!(outcome, ExchangeOutcome::Reused);
    assert_eq!(store.material(&id).unwrap(), before);
    // The date is known now, so a deck from in between is still an older one.
    let (outcome, _) = import(&mut store, "anki:note:1", "river", "older", 150).unwrap();
    assert_eq!(outcome, ExchangeOutcome::Reused);
    assert_eq!(meaning(&store, &id).as_deref(), Some("stream"));
}

/// The item was here first and Anki only learned of it, so nothing says it came from there.
#[test]
fn an_edit_of_an_item_that_was_sent_to_anki_outlives_the_next_change_there() {
    let (_dir, mut a, mut b, peer) = two();
    let id = material_id(&admission(&mut a, "river"));
    both(&mut a, &mut b, &peer);
    edit(&mut a, &id, "mine", |value| {
        value.meaning = "my own words".into()
    });
    let mut pull = |modified| {
        let sent = Some(id.clone());
        import_for(&mut a, "anki:note:7", sent, "river", "answer", modified)
    };
    assert_eq!(pull(100).unwrap().0, ExchangeOutcome::Reused);
    assert_eq!(pull(200).unwrap().0, ExchangeOutcome::Conflict);
    both(&mut a, &mut b, &peer);
    let mine = Some("my own words".to_owned());
    assert_eq!([meaning(&a, &id), meaning(&b, &id)], [mine.clone(), mine]);
}

/// A newer version may know more environments than this one.
#[test]
fn an_answer_from_an_unknown_environment_counts_and_is_passed_on_unchanged() {
    let (dir, mut a, mut b, peer) = two();
    let asked = link("ferry");
    let make = |stamp| {
        let answer = json!({"k": "answer/1", "origin": stamp, "environment": "ferry",
            "rel": releases(), "task": "q", "cue": [], "scaffolds": [],
            "parts": [{"need": asked, "got": "right", "judge": "check"}]});
        Event::parse(&answer.to_string()).unwrap()
    };
    let id = EventId::of("test", &["ferry"]);
    assert!(a
        .record_event(&id, Clock { t: YEAR, z: 0 }, &[], make)
        .unwrap());
    both(&mut a, &mut b, &peer);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    for store in [&a, &b] {
        let states = store.link_states(std::slice::from_ref(&asked)).unwrap();
        assert_eq!(states, [KnowledgeState::InferredKnown]);
        let query = EvidenceQuery {
            link: asked.clone(),
            after: None,
        };
        assert_eq!(store.evidence(&query).unwrap().items[0].environment, None);
    }
}

/// A newer version may send a grade in words this one does not know. What the answer counts as is
/// said beside it, so nothing is lost where the learner goes back to it.
#[test]
fn an_answer_corrected_by_a_newer_version_is_named_by_what_it_counts_as() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission(&mut a, "river");
    both(&mut a, &mut b, &peer);
    let (done, answer) = review(&mut a, &item, "a", NOW, AttemptQuality::Missed);
    both(&mut a, &mut b, &peer);
    let parts = item.question.parts.iter().zip(1_u32..).map(|(part, was)| {
        json!({"was": was, "need": part.link, "got": "shaky", "judge": "self",
            "how": {"way": "worked_out", "by": "learner"}, "raw": {"about": part.id, "sureness": 0.4}})
    });
    let corrected = json!({"replace": {"rel": {"x": "9"}, "parts": parts.collect::<Vec<_>>()}});
    let corrected = serde_json::from_value(corrected).unwrap();
    change(&mut b, "newer", &answer, (NOW + 60) * 1_000, corrected);
    both(&mut a, &mut b, &peer);
    let saved = history(&dir, "b");
    assert!(saved.iter().any(|row| row.contains(r#""sureness":0.4"#)));
    assert_eq!(history(&dir, "a"), saved);

    let undo = ReviewCommand::Undo {
        mutation: mutation(&done, "back"),
    };
    let back = a.review_apply(&undo, NOW + 120).unwrap().session;
    let kept = back.encounter.unwrap().kept.unwrap();
    let expected = item.question.parts.iter().map(|part| ReviewGrade {
        part_id: part.id.clone(),
        quality: Some(AttemptQuality::Struggled),
        way: Way::WorkedOut,
        easy: false,
    });
    assert_eq!(kept, expected.collect::<Vec<_>>());
    assert_eq!(history(&dir, "a"), saved, "looking at it changes nothing");
}

#[test]
fn a_typed_text_reaches_the_other_device_also_after_its_word_was_taken_back() {
    let (dir, mut a, mut b, peer) = two();
    let item = admission_for(&mut a, "card", "card");
    let review = || SessionMode::Continuous { package_id: None };
    miss(&mut a, &item, "one", review());
    let (session, _) = miss(&mut a, &item, "two", review());
    let guess = MixUpGuess {
        link: link("taken"),
        shown: "taken".into(),
        sound: None,
        meaning: None,
    };
    let typed = TypedGuess::Taken { text: "taken".into(), guess };
    let question = MixUpQuestion { typed: Some(typed), ..session.mix_up.clone().unwrap() };
    let say = |session: &ReviewSession, id: &str, answer| ReviewCommand::MixUp {
        mutation: mutation(session, id),
        answer,
    };
    let text = say(&session, "text", MixUpAnswer::Text { text: "taken".into() });
    let shown = a.review_typed(&text, question, 103).unwrap().session;
    a.review_apply(&say(&shown, "back", MixUpAnswer::AsWritten), 104).unwrap();
    both(&mut a, &mut b, &peer);
    let there = history(&dir, "b");
    assert_eq!(history(&dir, "a"), there);
    let has = |text: &str| there.iter().any(|row| row.contains(text));
    assert!(has(r#""text":"taken""#) && has(r#""undo""#));
}

/// A newer version may show help that this one has no name for. What it gave away stands beside it.
#[test]
fn help_of_an_unknown_kind_counts_as_help_and_is_passed_on_unchanged() {
    let (dir, mut a, mut b, peer) = two();
    let [said, asked, helped] = ["said", "asked", "helped"].map(link);
    let picture = |of: &LinkEnd| {
        json!([{"ms": 0, "scaffold": {"kind": "picture", "gives": {of.to_string(): "part"}}}])
    };
    let answer = |of: &LinkEnd, given: &LinkEnd| {
        json!({"k": "answer/1", "environment": "review", "rel": releases(), "task": "q", "cue": [],
            "scaffolds": picture(given), "parts": [{"need": of, "got": "right", "judge": "check"}]})
    };
    let known = json!({"k": "say/1", "environment": "watch", "rel": releases(), "cue": [],
        "scaffolds": picture(&said), "said": {"known": said}});
    let events = [
        ("known", "stamp", known),
        ("asked", "origin", answer(&asked, &said)),
        ("helped", "origin", answer(&helped, &helped)),
    ];
    for (name, by, mut body) in events {
        let make = |stamp: Stamp| {
            body[by] = serde_json::to_value(stamp).unwrap();
            Event::parse(&body.to_string()).unwrap()
        };
        let id = EventId::of("test", &[name]);
        assert!(a
            .record_event(&id, Clock { t: YEAR, z: 0 }, &[], make)
            .unwrap());
    }
    both(&mut a, &mut b, &peer);
    let sent = history(&dir, "a");
    assert_eq!(sent, history(&dir, "b"));
    let kind = r#""kind":"picture""#;
    assert_eq!(sent.iter().filter(|row| row.contains(kind)).count(), 3);
    for store in [&a, &b] {
        let states = store.link_states(&[said.clone(), asked.clone(), helped.clone()]);
        assert_eq!(
            states.unwrap(),
            [
                KnowledgeState::Known,
                KnowledgeState::InferredKnown,
                KnowledgeState::Untracked
            ]
        );
        let was_helped = |link: &LinkEnd| {
            let query = EvidenceQuery {
                link: link.clone(),
                after: None,
            };
            let page = store.evidence(&query).unwrap();
            matches!(page.items[0].what, EvidenceKind::Answered { helped: true, .. })
        };
        assert_eq!([was_helped(&asked), was_helped(&helped)], [false, true]);
    }
}

/// Answers copied from another program, as the `n`th reading named `by` understands them.
fn copied(n: u32, by: &str, entry: &str, got: Got) -> Vec<Answer> {
    let answer = |at: i64| Answer {
        origin: Origin::Import(Import {
            key: format!("anki:review:{at}"),
            t: at * YEAR,
            read: Some(Understood { n, by: by.into() }),
        }),
        environment: Environment::Outside.into(),
        rel: releases(),
        task: Some("meaning".into()),
        session: None,
        cue: vec![],
        scaffolds: Some(vec![]),
        cut_short: false,
        resp: None,
        ms: None,
        away: None,
        parts: vec![Part {
            need: Need::Link(LinkUse {
                of: link(entry),
                number: None,
            }),
            got,
            judge: Judge::Outside,
            how: None,
            free: false,
            raw: Some(json!({"rating": 3})),
            ms: None,
            resp: None,
        }],
        item: None,
        pick: None,
about: None,
};
    (1..=3).map(answer).collect()
}

/// Both devices read the reviews of one note anew before they meet. One of the readings counts, on
/// both, for every review alike, and an older one that arrives later changes nothing.
#[test]
fn copied_answers_read_anew_on_two_devices_end_as_one_reading() {
    let (dir, mut a, mut b, peer) = two();
    let first = copied(1, "first", "x:wrong", Got::Right);
    assert_eq!(a.import_answers(first.clone(), &[]).unwrap(), 3);
    let old = take(&a, &peer, true);
    both(&mut a, &mut b, &peer);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    let on_a = copied(2, "one", "x:left", Got::Right);
    let on_b = copied(2, "two", "x:right", Got::Right);
    assert_eq!(a.import_answers(on_a, &[]).unwrap(), 0, "no answer is new");
    b.import_answers(on_b, &[]).unwrap();
    both(&mut a, &mut b, &peer);
    give(&mut b, &peer, &old);
    a.import_answers(first, &[]).unwrap();
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    assert_eq!(count(&dir, "a", "SELECT count(*) FROM event"), 3);
    for store in [&a, &b] {
        assert_eq!(state(store, "x:right"), KnowledgeState::InferredKnown);
        assert_eq!(state(store, "x:wrong"), KnowledgeState::Untracked);
        assert_eq!(state(store, "x:left"), KnowledgeState::Untracked);
    }
}

/// What the learner undid or corrected stays that way when the review behind it is read anew.
#[test]
fn an_undone_copied_answer_stays_undone_after_a_new_reading() {
    let (dir, mut a, mut b, peer) = two();
    a.import_answers(copied(1, "first", "x:word", Got::Right), &[])
        .unwrap();
    for at in 1..=3 {
        let id = EventId::of("import", &[&format!("anki:review:{at}")]);
        change(&mut a, &format!("undo {at}"), &id, 9 * YEAR, Change::Undo);
    }
    assert_eq!(state(&a, "x:word"), KnowledgeState::Untracked);
    a.import_answers(copied(2, "second", "x:word", Got::Right), &[])
        .unwrap();
    both(&mut a, &mut b, &peer);
    assert_eq!(history(&dir, "a"), history(&dir, "b"));
    assert_eq!(state(&b, "x:word"), KnowledgeState::Untracked);
}
