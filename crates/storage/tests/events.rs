//! The learner history through a real profile file.
use mlearn_core::{
    EvidenceKind, EvidencePage, EvidenceQuery,
    history::{Change, Dot, Edit, Event, EventId, Got, Judge, KnowledgeState, LinkEnd, Stamp},
};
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
        json!({"k": "say/1", "environment": "reader", "rel": {"x": "1"}, "cue": [], "scaffolds": [], "said": {"known": LINK}}),
    )
}

fn met(stamp: Stamp) -> Event {
    event(
        stamp,
        json!({"k": "meeting/1", "environment": "reader", "from": {"id": "book", "revision": "1"}, "rel": {"x": "1"},
            "occ": [{"dots": ["x:a"], "places": [[0, 1], [4, 6]]}], "scaffolds": [],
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
    assert!(
        store
            .record_event(&id("met"), NOON, &[], met)
            .expect("saved")
    );
    assert!(
        store
            .record_event(&id("known"), NOON, &[], known)
            .expect("saved")
    );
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
    assert!(
        !store
            .record_event(&id("known"), NOON, &[], known)
            .expect("known already")
    );
    let undo = |stamp| {
        Event::Edit(Edit {
            stamp,
            of: id("known"),
            change: Change::Undo,
        })
    };
    assert!(
        store
            .record_event(&id("undo"), NOON, &[], undo)
            .expect("saved")
    );
    assert_eq!(
        store.link_states(&links).expect("states"),
        [KnowledgeState::Untracked; 2]
    );
    assert_eq!(
        texts(&path)[..2],
        before[..],
        "an undo changes nothing that was saved"
    );
}

#[test]
fn a_link_keeps_what_it_meant_and_a_refused_event_leaves_nothing_behind() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("profile.sqlite");
    let mut store = ProfileStore::open(&path).expect("a new profile");
    let meaning = json!({"k": "def/1", "pkg": "x", "rel": "1", "link": "x:a", "type": "means", "ends": {
        "e": {"dot": "x:sense", "shown": [{"ch": "text", "v": "bridge"}]},
        "f": {"dot": "x:form", "shown": [{"ch": "text", "v": "橋"}]}}});
    let meant = [Event::parse(&meaning.to_string()).expect("a meaning")];

    let unknown = |stamp| {
        Event::Edit(Edit {
            stamp,
            of: id("nothing"),
            change: Change::Undo,
        })
    };
    assert!(
        store
            .record_event(&id("undo"), NOON, &meant, unknown)
            .is_err()
    );
    assert_eq!(texts(&path), []);

    assert!(
        store
            .record_event(&id("one"), NOON, &meant, known)
            .expect("saved")
    );
    assert!(
        store
            .record_event(&id("two"), NOON, &meant, known)
            .expect("saved")
    );
    let saved = texts(&path);
    let meanings: Vec<_> = saved
        .iter()
        .filter(|(_, text)| text.contains("def/1"))
        .collect();
    assert_eq!((saved.len(), meanings.len()), (3, 1));
    assert!(meanings[0].1.contains("bridge"));
}

fn answer(stamp: Stamp, got: &str, judge: &str, shown: &[&str]) -> Event {
    let help = shown
        .iter()
        .map(|kind| json!({"ms": 0, "scaffold": {"kind": kind, "gives": {LINK: "part"}}}));
    let help: Vec<_> = help.collect();
    let body = json!({"k": "answer/1", "origin": stamp, "environment": "review", "rel": {"x": "1"},
        "task": "t", "cue": [], "scaffolds": help, "resp": {"made": [{"ch": "text", "v": "typed"}]},
        "parts": [{"need": LINK, "got": got, "judge": judge}]});
    Event::parse(&body.to_string()).expect("an answer")
}

#[test]
fn a_link_shows_what_happened_with_it_and_what_its_state_rests_on() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut store = ProfileStore::open(&folder.path().join("profile.sqlite")).expect("a profile");
    let link = LinkEnd::parse(LINK).expect("a link");
    let query = |after: Option<String>| EvidenceQuery {
        link: link.clone(),
        after,
    };
    let at = |minutes: i64| Clock {
        t: NOON.t + minutes * 60_000,
        z: 60,
    };
    let mut save = |name: &str, minutes: i64, make: &dyn Fn(Stamp) -> Event| {
        let saved = store.record_event(&id(name), at(minutes), &[], make);
        assert!(saved.expect("saved"));
        store.evidence(&query(None)).expect("a page")
    };
    let current = |page: &EvidencePage| {
        let mut now = page.items.iter().filter(|item| item.now);
        let first = now.next().map(|item| item.id.clone());
        assert!(now.next().is_none(), "one event at most carries the state");
        (page.state, first)
    };
    let name = |of: &str| Some(id(of).to_string());

    let page = save("typed", 1, &|stamp| answer(stamp, "right", "check", &[]));
    assert_eq!(
        current(&page),
        (KnowledgeState::InferredKnown, name("typed"))
    );
    let page = save("tap", 2, &known);
    assert_eq!(current(&page), (KnowledgeState::Known, name("tap")));
    // A helped miss is listed, and the state still rests on the tap.
    let page = save("helped", 3, &|stamp| {
        answer(stamp, "wrong", "check", &["source"])
    });
    assert_eq!(current(&page), (KnowledgeState::Known, name("tap")));
    assert!(matches!(
        page.items[0].what,
        EvidenceKind::Answered { helped: true, .. }
    ));
    let page = save("slip", 4, &|stamp| answer(stamp, "wrong", "self", &[]));
    assert_eq!(current(&page), (KnowledgeState::Unknown, name("slip")));

    // An undone slip stays listed as what it was and carries nothing.
    let undo = |stamp| {
        Event::Edit(Edit {
            stamp,
            of: id("slip"),
            change: Change::Undo,
        })
    };
    let page = save("undo", 5, &undo);
    assert_eq!(current(&page), (KnowledgeState::Known, name("tap")));
    assert_eq!(page.items.len(), 4, "undoing is not a fifth entry");
    let slip = &page.items[0];
    assert!(slip.undone);
    let was = EvidenceKind::Answered {
        got: Got::Wrong,
        judge: Judge::Learner,
        helped: false,
        worked: false,
        response: Some("typed".into()),
    };
    assert_eq!(slip.what, was);

    for more in 0..30 {
        save(&format!("more {more}"), 10 + more, &|stamp| {
            answer(stamp, "right", "self", &[])
        });
    }
    let (mut all, mut after) = (Vec::new(), None);
    loop {
        let page = store.evidence(&query(after)).expect("a page");
        assert!(page.items.len() <= 16);
        all.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(all.len(), 34);
    assert!(all.windows(2).all(|two| two[0].t >= two[1].t));
    assert!(store.evidence(&query(Some("0".repeat(32)))).is_err());
}

#[test]
fn a_right_answer_soon_after_a_miss_is_shown_as_helped_also_after_a_restart() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("profile.sqlite");
    let mut store = ProfileStore::open(&path).expect("a new profile");
    let query = EvidenceQuery {
        link: LinkEnd::parse(LINK).expect("a link"),
        after: None,
    };
    for (name, seconds, got) in [("missed", 0, "wrong"), ("soon", 86, "right")] {
        let at = Clock {
            t: NOON.t + seconds * 1_000,
            z: 60,
        };
        let make = |stamp| answer(stamp, got, "self", &[]);
        assert!(store.record_event(&id(name), at, &[], make).expect("saved"));
    }
    let page = store.evidence(&query).expect("a page");
    assert_eq!(page.state, KnowledgeState::Unknown);
    let [soon, missed] = page.items.as_slice() else {
        panic!("two answers")
    };
    assert!((missed.now, soon.now) == (true, false));
    assert!(matches!(
        soon.what,
        EvidenceKind::Answered { helped: true, .. }
    ));
    assert!(matches!(
        missed.what,
        EvidenceKind::Answered { helped: false, .. }
    ));
    drop(store);
    let store = ProfileStore::open(&path).expect("the same profile");
    assert_eq!(store.evidence(&query).expect("a page"), page);
}

#[test]
fn what_happened_under_an_older_name_of_a_link_counts_under_both() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("profile.sqlite");
    let (old, new) = ("x:b>e", LINK);
    let link = |name: &str| LinkEnd::parse(name).expect("a link");
    let both = [link(old), link(new)];
    let mut store = ProfileStore::open(&path).expect("a new profile");
    store
        .record_event(&id("known"), NOON, &[], known)
        .expect("saved");
    let states = |store: &ProfileStore| store.link_states(&both).expect("states");
    assert_eq!(
        states(&store),
        [KnowledgeState::Untracked, KnowledgeState::Known]
    );
    for _ in 0..2 {
        store
            .same_links(&[(link(old), link(new))])
            .expect("learned");
        assert_eq!(states(&store), [KnowledgeState::Known; 2]);
    }
    drop(store);
    let store = ProfileStore::open(&path).expect("the profile");
    assert_eq!(states(&store), [KnowledgeState::Known; 2]);
}
