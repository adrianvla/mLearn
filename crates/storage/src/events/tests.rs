//! The quick way, a rebuild and the plain rules over every event must agree, on every device.
use super::{Clock, Names, create, insert, open, record, views};
use mlearn_core::{
    Environment,
    history::{
        Answer, Change, Correction, Edit, Event, EventId, Got, ItemQuestion, Judge, KnowledgeState,
        Lineage, LinkEnd, Need, Origin, Part, Record, Releases, Said, Say, Shown, Stamp, Standing,
        statements,
    },
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DAY: i64 = 86_400_000;
const START: i64 = 1_700_000_000_000;

/// SplitMix64: the same seed always gives the same history.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("below a usize")
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

struct Device {
    db: Connection,
    names: Names,
    /// How far its clock is off.
    off: i64,
}

fn link(name: &str) -> LinkEnd {
    LinkEnd::parse(name).expect("a link")
}

fn names() -> Names {
    Names {
        links: Lineage::new([(link("x:old>e"), link("x:new>e"))]),
        dots: Lineage::default(),
    }
}

fn device(off: i64) -> Device {
    let db = Connection::open_in_memory().expect("a database");
    create(&db).expect("tables");
    db.execute_batch(include_str!("../schema.sql"))
        .expect("the other tables");
    Device {
        db,
        names: names(),
        off,
    }
}

fn releases() -> Releases {
    BTreeMap::from([("x".to_owned(), "1".to_owned())])
}

fn needs(dice: &mut Dice) -> Need {
    let need = match dice.below(6) {
        0 => json!({"all": ["x:a>e", "x:b>e"]}),
        1 => json!({"any": ["x:b>e", {"all": ["x:a>e", "x:old>e"]}]}),
        _ => json!(dice.pick(&["x:a>e", "x:b>e", "x:old>e", "x:new>e"])),
    };
    serde_json::from_value(need).expect("a need")
}

fn got(dice: &mut Dice) -> Got {
    dice.pick(&[
        Got::Right,
        Got::Right,
        Got::Wrong,
        Got::Wrong,
        Got::Shaky,
        Got::Unjudged,
    ])
}

fn answer(dice: &mut Dice, stamp: Stamp) -> Event {
    let parts = (0..=dice.below(2)).map(|_| Part {
        need: needs(dice),
        got: got(dice),
        judge: dice.pick(&[Judge::Check, Judge::Learner]),
        how: None,
        free: false,
        ms: None,
        resp: None,
        raw: None,
    });
    let parts = parts.collect();
    let scaffolds = match dice.below(4) {
        0 => {
            json!([{"ms": 0, "scaffold": {"kind": {"package": "hint"}, "gives": {"x:a>e": "part"}}}])
        }
        1 => {
            json!([{"ms": 0, "scaffold": {"kind": {"package": "hint"}, "gives": {"x:new>e": "all"}}}])
        }
        _ => json!([]),
    };
    Event::Answer(Answer {
        origin: Origin::Device(stamp),
        environment: Environment::Review.into(),
        rel: releases(),
        task: Some("q".into()),
        session: None,
        cue: vec![Shown {
            ch: "text".into(),
            v: "a".into(),
            span: None,
            writing: None,
        }],
        scaffolds: Some(serde_json::from_value(scaffolds).expect("help")),
        cut_short: false,
        resp: None,
        ms: None,
        away: None,
        parts,
        item: Some(ItemQuestion {
            item: dice.pick(&["card", "other"]).into(),
            question: "q".into(),
        }),
        pick: None,
        about: None,
    })
}

fn say(dice: &mut Dice, stamp: Stamp) -> Event {
    let on = link(dice.pick(&["x:a>e", "x:b>e", "x:old>e", "x:new>e"]));
    let said = match dice.below(6) {
        0 | 1 => Said::Known(on),
        2 | 3 => Said::Unknown(on),
        4 => Said::Withdraw(on),
        _ => Said::Wrong(on),
    };
    Event::Say(Say {
        stamp,
        environment: Environment::Reader.into(),
        rel: releases(),
        cue: vec![],
        scaffolds: vec![],
        said,
    })
}

fn ids(device: &Device) -> Vec<(EventId, Event)> {
    all(&device.db)
        .into_iter()
        .map(|record| (record.id, record.event))
        .collect()
}

fn all(db: &Connection) -> Vec<Record> {
    let mut statement = db
        .prepare("SELECT id,body FROM event ORDER BY id")
        .expect("events");
    let rows = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .expect("events");
    rows.map(|row| {
        let (id, body) = row.expect("an event");
        Record {
            id: EventId::parse(&id).expect("an id"),
            event: Event::parse(&body).expect("a readable event"),
        }
    })
    .collect()
}

fn change(dice: &mut Dice, target: &Event) -> Change {
    let parts = match target {
        Event::Answer(answer) => answer.parts.len(),
        _ => 0,
    };
    match dice.below(5) {
        0 => Change::Erase,
        1 | 2 if parts > 0 => Change::Replace {
            rel: releases(),
            parts: vec![Correction {
                was: dice.below(parts + 1),
                need: needs(dice),
                got: got(dice),
                judge: Judge::Learner,
                how: None,
                free: false,
                raw: None,
            }],
        },
        _ => Change::Undo,
    }
}

fn act(dice: &mut Dice, device: &Device, id: &EventId, now: i64) {
    let at = Clock {
        t: now + device.off,
        z: 0,
    };
    let targets: Vec<_> = ids(device)
        .into_iter()
        .filter(|(_, event)| matches!(event, Event::Answer(_) | Event::Say(_)))
        .collect();
    let roll = dice.below(10);
    let saved = if roll < 4 || targets.is_empty() {
        record(&device.db, &device.names, id, at, |stamp| {
            answer(dice, stamp)
        })
    } else if roll < 6 {
        record(&device.db, &device.names, id, at, |stamp| say(dice, stamp))
    } else {
        let (of, target) = targets[dice.below(targets.len())].clone();
        let change = change(dice, &target);
        record(&device.db, &device.names, id, at, |stamp| {
            Event::Edit(Edit { stamp, of, change })
        })
    };
    assert!(saved.expect("saved"));
    if let Some(Event::Say(say)) = super::read(&device.db, id).expect("read") {
        let said = match &say.said {
            Said::Known(on) => Some((on, KnowledgeState::Known)),
            Said::Unknown(on) => Some((on, KnowledgeState::Unknown)),
            _ => None,
        };
        if let Some((on, state)) = said {
            let shown = views::standing(&device.db, &device.names, on).expect("a state");
            assert_eq!(
                shown.state(),
                state,
                "what is said now counts last on this device"
            );
        }
    }
}

fn texts(db: &Connection) -> Vec<(String, String)> {
    let mut statement = db
        .prepare("SELECT id,body FROM event ORDER BY id")
        .expect("events");
    let rows = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .expect("events");
    rows.collect::<Result<_, _>>().expect("events")
}

/// Sends everything in a random order; receiving something twice changes nothing.
fn send(dice: &mut Dice, from: &Device, to: &Device) {
    let mut events = texts(&from.db);
    while !events.is_empty() {
        let (id, body) = events.swap_remove(dice.below(events.len()));
        let id = EventId::parse(&id).expect("an id");
        insert(&to.db, &to.names, &id, &body, None).expect("received");
        assert!(!insert(&to.db, &to.names, &id, &body, None).expect("received again"));
    }
}

fn dump(db: &Connection, sql: &str) -> Vec<String> {
    let mut statement = db.prepare(sql).expect("a view");
    let rows = statement.query_map([], |r| r.get(0)).expect("a view");
    rows.collect::<Result<_, _>>().expect("a view")
}

const STATE: &str =
    "SELECT json_array(link,said,said_at,answer,answer_at,last_at,stale) FROM state ORDER BY link";
const ABOUT: &str =
    "SELECT json_array(key,(SELECT id FROM event e WHERE e.n=a.n)) FROM about a ORDER BY 1";

const ANSWERS: &str = "SELECT json_array(a.id,t,at,quality,link,got,right,proof,helped)
     FROM answered a LEFT JOIN result r ON r.id=a.id ORDER BY a.id,link";

const COPIED: &str = "SELECT json_array(item,t,id) FROM copied ORDER BY id";

fn check(device: &Device, seed: u64) -> Vec<String> {
    let mut quick = dump(&device.db, STATE);
    let copied = dump(&device.db, COPIED);
    let answers = dump(&device.db, ANSWERS);
    let index = dump(&device.db, ABOUT);
    let records = all(&device.db);
    for name in ["x:a>e", "x:b>e", "x:old>e", "x:new>e"] {
        let link = link(name);
        let told = statements(&link, &device.names.links, &records);
        let plain = Standing::of(&views::proving(told, &records));
        let shown = views::standing(&device.db, &device.names, &link).expect("a state");
        assert_eq!(
            shown, plain,
            "seed {seed}: {name} differs from the rules over all events"
        );
    }
    views::rebuild(&device.db, &device.names).expect("rebuilt");
    assert_eq!(
        quick,
        dump(&device.db, STATE),
        "seed {seed}: a rebuild gives other states"
    );
    assert_eq!(
        answers,
        dump(&device.db, ANSWERS),
        "seed {seed}: a rebuild gives other answers or dates"
    );
    assert_eq!(
        index,
        dump(&device.db, ABOUT),
        "seed {seed}: a rebuild gives another index"
    );
    assert_eq!(
        copied,
        dump(&device.db, COPIED),
        "seed {seed}: a rebuild lists other copied answers"
    );
    quick.extend(answers);
    quick.extend(copied);
    quick
}

/// Every history has databases of its own, so they can run side by side.
const THREADS: u64 = 4;

/// A review of another program. Both devices can import it, and differently.
fn import(dice: &mut Dice, device: &Device) {
    let key = dice.pick(&["one", "two", "three"]);
    let event = json!({"k": "answer/1", "environment": "outside", "rel": {"x": "1"}, "task": "card", "cue": [],
        "origin": {"key": key, "t": START + dice.pick(&[0, DAY, 9 * DAY])},
        "item": {"item": dice.pick(&["card-a", "card-b"]), "question": "front"},
        "parts": [{"need": dice.pick(&["x:a>e", "x:b>e"]), "got": dice.pick(&["right", "wrong"]),
            "judge": "outside"}]});
    let id = EventId::of("import", &[key]);
    insert(&device.db, &device.names, &id, &event.to_string(), None).expect("stored");
}

fn random_history(seed: u64) {
    let mut dice = Dice(seed);
    let offs = [0, 0, 90_000, -90_000, 3 * DAY, -3 * DAY, 400 * DAY];
    let devices = [device(dice.pick(&offs)), device(dice.pick(&offs))];
    let mut now = START;
    for step in 0..6 + dice.below(20) {
        now += dice.pick(&[0, 1, 5_000, DAY]);
        let one = dice.below(2);
        if dice.below(8) == 0 {
            send(&mut dice, &devices[one], &devices[1 - one]);
        } else if dice.below(8) == 0 {
            import(&mut dice, &devices[one]);
        } else {
            let id = EventId::of("random", &[&seed.to_string(), &step.to_string()]);
            act(&mut dice, &devices[one], &id, now);
        }
        if dice.below(4) == 0 {
            check(&devices[one], seed);
        }
    }
    // The second pass brings an erasure back to a device that was asked first.
    for (from, to) in [(0, 1), (1, 0), (0, 1)] {
        send(&mut dice, &devices[from], &devices[to]);
    }
    assert_eq!(
        texts(&devices[0].db),
        texts(&devices[1].db),
        "seed {seed}: other events"
    );
    assert_eq!(
        check(&devices[0], seed),
        check(&devices[1], seed),
        "seed {seed}: other states"
    );
}

#[test]
fn quick_updates_equal_a_full_recalculation_for_random_histories() {
    // A longer run sets HISTORIES; the seed of a failure is in its message.
    let histories = std::env::var("HISTORIES").map_or(2_000, |n| n.parse().expect("a number"));
    std::thread::scope(|scope| {
        for first in 0..THREADS {
            scope.spawn(move || {
                (first..histories)
                    .step_by(THREADS as usize)
                    .for_each(random_history)
            });
        }
    });
}

fn say_known(device: &Device, id: &str, t: i64) -> EventId {
    let id = EventId::of("test", &[id]);
    let make = |stamp| {
        let said = Said::Known(link("x:a>e"));
        Event::Say(Say {
            stamp,
            environment: Environment::Reader.into(),
            rel: releases(),
            cue: vec![],
            scaffolds: vec![],
            said,
        })
    };
    record(&device.db, &device.names, &id, Clock { t, z: 60 }, make).expect("saved");
    id
}

#[test]
fn a_repeated_command_is_saved_once() {
    let device = device(0);
    say_known(&device, "one", START);
    say_known(&device, "one", START + 5);
    assert_eq!(all(&device.db).len(), 1);
}

#[test]
fn an_event_of_a_newer_version_is_kept_and_passed_on_but_not_read() {
    let device = device(0);
    let id = EventId::of("test", &["newer"]);
    let raw = r#"{"k":"answer/2","anything":true}"#;
    assert!(insert(&device.db, &device.names, &id, raw, None).expect("stored"));
    say_known(&device, "after", START);
    assert_eq!(
        texts(&device.db)
            .into_iter()
            .filter(|(_, body)| body == raw)
            .count(),
        1
    );
    let state = views::standing(&device.db, &device.names, &link("x:a>e")).expect("a state");
    assert_eq!(state.state(), KnowledgeState::Known);
}

#[test]
fn two_texts_under_one_id_give_the_same_one_on_both_devices() {
    let id = EventId::of("import", &["anki", "9"]);
    let text = |on: &str| -> String {
        let event: Value = json!({"k": "answer/1", "origin": {"key": "anki:9", "t": START}, "environment": "outside",
            "rel": {"x": "1"}, "task": "card", "cue": [],
            "parts": [{"need": on, "got": "right", "judge": "outside"}]});
        event.to_string()
    };
    let (one, other) = (device(0), device(0));
    for (device, first, second) in [(&one, "x:a>e", "x:b>e"), (&other, "x:b>e", "x:a>e")] {
        for on in [first, second] {
            insert(&device.db, &device.names, &id, &text(on), None).expect("stored");
        }
    }
    assert_eq!(texts(&one.db), texts(&other.db));
    assert_eq!(check(&one, 0), check(&other, 0));
    assert_eq!(dump(&one.db, STATE).len(), 1);
}

#[test]
fn a_long_history_is_marked_during_the_save_and_right_when_it_is_read() {
    let device = device(0);
    let first = say_known(&device, "first", START);
    for n in 0..2_001 {
        say_known(&device, &n.to_string(), START + 1 + n);
    }
    let undo = |stamp| {
        Event::Edit(Edit {
            stamp,
            of: first,
            change: Change::Undo,
        })
    };
    let id = EventId::of("test", &["undo"]);
    record(
        &device.db,
        &device.names,
        &id,
        Clock {
            t: START + DAY,
            z: 0,
        },
        undo,
    )
    .expect("saved");
    let stale = "SELECT CAST(count(*) AS TEXT) FROM state WHERE stale=1";
    assert_eq!(dump(&device.db, stale), ["1"]);
    let state = views::standing(&device.db, &device.names, &link("x:a>e")).expect("a state");
    assert_eq!(state.state(), KnowledgeState::Known);
    assert!(views::settle_one(&device.db, &device.names).expect("settled"));
    assert!(!views::settle_one(&device.db, &device.names).expect("nothing waits"));
    assert_eq!(dump(&device.db, stale), ["0"]);
}

#[test]
fn views_made_by_other_rules_are_made_again_when_the_profile_opens() {
    let device = device(0);
    say_known(&device, "one", START);
    let right = dump(&device.db, STATE);
    device
        .db
        .execute_batch(
            "UPDATE here SET rules=0; UPDATE state SET said='unknown'; DELETE FROM about;",
        )
        .expect("damaged");
    open(&device.db).expect("opened");
    assert_eq!(dump(&device.db, STATE), right);
}

const MINUTE: i64 = 60_000;

/// An unaided answer about `x:a>e`, `at` after the start.
fn give(device: &Device, name: &str, at: i64, got: Got) -> EventId {
    let id = EventId::of("give", &[name]);
    let make = |stamp| {
        let event = json!({"k": "answer/1", "environment": "review", "rel": {"x": "1"}, "task": "q", "cue": [],
            "scaffolds": [], "origin": stamp, "parts": [{"need": "x:a>e", "got": got, "judge": "self"}]});
        Event::parse(&event.to_string()).expect("an answer")
    };
    let clock = Clock {
        t: START + at + device.off,
        z: 0,
    };
    assert!(record(&device.db, &device.names, &id, clock, make).expect("saved"));
    id
}

fn edit(device: &Device, name: &str, at: i64, of: &EventId, change: Change) {
    let id = EventId::of("edit", &[name]);
    let of = of.clone();
    let clock = Clock {
        t: START + at + device.off,
        z: 0,
    };
    let make = |stamp| Event::Edit(Edit { stamp, of, change });
    assert!(record(&device.db, &device.names, &id, clock, make).expect("saved"));
}

fn state(device: &Device) -> KnowledgeState {
    let standing = views::standing(&device.db, &device.names, &link("x:a>e"));
    standing.expect("a state").state()
}

/// The same state after a rebuild and on a device that received everything in any order.
fn everywhere(device: &Device) -> KnowledgeState {
    let found = state(device);
    let views = check(device, 0);
    for seed in 0..20 {
        let other = self::device(0);
        send(&mut Dice(seed), device, &other);
        assert_eq!(check(&other, seed), views);
    }
    found
}

#[test]
fn a_right_answer_soon_after_the_solution_was_shown_is_no_evidence_but_a_miss_is() {
    let device = device(0);
    give(&device, "missed", 0, Got::Wrong);
    give(&device, "soon", MINUTE, Got::Right);
    assert_eq!(everywhere(&device), KnowledgeState::Unknown);
    // The one a minute later showed the solution again.
    give(&device, "an hour after the miss", 60 * MINUTE, Got::Right);
    assert_eq!(everywhere(&device), KnowledgeState::Unknown);
    give(&device, "an hour after that", 120 * MINUTE, Got::Right);
    assert_eq!(everywhere(&device), KnowledgeState::Known);
    give(&device, "missed soon", 121 * MINUTE, Got::Wrong);
    assert_eq!(everywhere(&device), KnowledgeState::Unknown);
}

#[test]
fn progress_counts_the_same_answers_as_the_state() {
    const COUNTED: &str = "SELECT json_array(got,proof,helped) FROM result r JOIN answered a ON a.id=r.id ORDER BY a.at";
    let device = device(0);
    give(&device, "late", 3 * MINUTE, Got::Right);
    assert_eq!(dump(&device.db, COUNTED), [r#"["right",1,0]"#]);
    // It arrives from another device and was three minutes earlier. Its solution helped the other one.
    let other = self::device(0);
    give(&other, "early", 0, Got::Wrong);
    send(&mut Dice(1), &other, &device);
    let helped = [r#"["wrong",0,0]"#, r#"["right",null,1]"#];
    assert_eq!(dump(&device.db, COUNTED), helped);
    give(&device, "much later", 120 * MINUTE, Got::Right);
    give(&device, "missed soon", 121 * MINUTE, Got::Wrong);
    everywhere(&device);
    let rest = [r#"["right",1,0]"#, r#"["wrong",0,0]"#];
    assert_eq!(dump(&device.db, COUNTED), [helped, rest].concat());
}

#[test]
fn a_right_answer_soon_after_another_does_not_renew_known() {
    let device = device(0);
    give(&device, "right", 0, Got::Right);
    let known = dump(&device.db, "SELECT CAST(answer_at AS TEXT) FROM state");
    give(&device, "again", MINUTE, Got::Right);
    assert_eq!(everywhere(&device), KnowledgeState::Known);
    assert_eq!(
        dump(&device.db, "SELECT CAST(answer_at AS TEXT) FROM state"),
        known
    );
}

#[test]
fn a_changed_answer_changes_what_the_next_one_proves() {
    let replaced = |got| Change::Replace {
        rel: releases(),
        parts: vec![Correction {
            was: 1,
            need: serde_json::from_value(json!("x:a>e")).expect("a need"),
            got,
            judge: Judge::Learner,
            how: None,
            free: false,
            raw: None,
        }],
    };
    let after = |change| {
        let device = device(0);
        let first = give(&device, "missed", 0, Got::Wrong);
        give(&device, "soon", MINUTE, Got::Right);
        edit(&device, "change", 2 * MINUTE, &first, change);
        everywhere(&device)
    };
    assert_eq!(after(replaced(Got::Right)), KnowledgeState::Known);
    assert_eq!(after(replaced(Got::Shaky)), KnowledgeState::Untracked);
    assert_eq!(after(Change::Undo), KnowledgeState::Known);
}

#[test]
fn a_clock_that_is_behind_still_shows_how_soon_an_answer_came() {
    let (one, slow) = (device(0), device(-3 * DAY));
    give(&one, "right", 0, Got::Right);
    send(&mut Dice(1), &one, &slow);
    give(&slow, "missed", DAY, Got::Wrong);
    give(&slow, "soon", DAY + MINUTE, Got::Right);
    assert_eq!(everywhere(&slow), KnowledgeState::Unknown);
}
