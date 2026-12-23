//! The learner history through a real profile file.
use mlearn_core::history::{Change, Dot, Edit, Event, EventId, KnowledgeState, LinkEnd, Stamp};
use mlearn_storage::{Clock, ProfileStore};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

const LINK: &str = "x:a>e";
const NOON: Clock = Clock {
    t: 1_700_000_000_000,
    z: 60,
};

fn id(name: &str) -> EventId {
    EventId::of("test", &[name])
}

fn event(stamp: Stamp, mut body: Value) -> Event {
    body["stamp"] = serde_json::to_value(stamp).expect("a stamp");
    Event::parse(&body.to_string()).expect("an event")
}

fn known(stamp: Stamp) -> Event {
    event(
        stamp,
        json!({"k": "say/1", "at": "inspector", "rel": {"x": "1"}, "cue": [], "aid": [], "said": {"known": LINK}}),
    )
}

fn met(stamp: Stamp) -> Event {
    event(
        stamp,
        json!({"k": "met/1", "at": "reader", "from": {"id": "book", "revision": "1"}, "rel": {"x": "1"},
            "occ": [{"dots": ["x:a"], "places": [[0, 1], [4, 6]]}], "aid": [],
            "acts": [{"open": {"ms": 900, "entry": 0}}]}),
    )
}

fn texts(path: &Path) -> Vec<(String, String)> {
    let db = Connection::open(path).expect("the file");
    let mut statement = db
        .prepare("SELECT id,body FROM event ORDER BY n")
        .expect("events");
    let rows = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .expect("events");
    rows.collect::<Result<_, _>>().expect("events")
}

#[test]
fn everything_that_happened_is_the_same_after_the_profile_is_closed_and_opened() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("profile.sqlite");
    let links = [LINK, "x:b>e"].map(|link| LinkEnd::parse(link).expect("a link"));
    let dot = Dot::parse("x:a").expect("a dot");

    let mut store = ProfileStore::open(&path).expect("a new profile");
    assert!(store.record_event(&id("met"), NOON, met).expect("saved"));
    assert!(store.record_event(&id("known"), NOON, known).expect("saved"));
    let states = store.link_states(&links).expect("states");
    assert_eq!(states, [KnowledgeState::Known, KnowledgeState::Untracked]);
    let meetings = store.dot_meetings(&dot).expect("meetings");
    assert_eq!((meetings.met, meetings.opened), (1, 1));
    drop(store);
    let before = texts(&path);
    assert_eq!(before.len(), 2);

    let mut store = ProfileStore::open(&path).expect("the same profile");
    assert_eq!(texts(&path), before);
    assert_eq!(store.link_states(&links).expect("states"), states);
    assert_eq!(store.dot_meetings(&dot).expect("meetings"), meetings);

    // A command that is tried again after the restart is still the same event.
    assert!(!store.record_event(&id("known"), NOON, known).expect("known already"));
    let undo = |stamp| {
        Event::Edit(Edit {
            stamp,
            of: id("known"),
            change: Change::Undo,
        })
    };
    assert!(store.record_event(&id("undo"), NOON, undo).expect("saved"));
    assert_eq!(
        store.link_states(&links).expect("states"),
        [KnowledgeState::Untracked; 2]
    );
    assert_eq!(texts(&path)[..2], before[..], "an undo changes nothing that was saved");
}
