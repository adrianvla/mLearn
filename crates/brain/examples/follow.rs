//! Follows one word through ten events and prints what is believed a day after each.
//!
//! `cargo run -p mlearn-brain --example follow`
use mlearn_brain::{AbilityFacts, Brain, Inference, Map};
use mlearn_core::history::{Dot, Event, EventId, Lineage, LinkEnd, Record, Standing, statements};
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;
const START: i64 = 1_700_000_000_000;
const WORD: &str = "word/read>meaning";
const PIECE: &str = "piece/read>meaning";

fn link(name: &str) -> LinkEnd {
    LinkEnd::parse(name).expect("a link")
}

/// Two things that can be read. The word can be worked out from the piece.
fn map() -> Map {
    let mut map = Map::default();
    for name in [WORD, PIECE] {
        let about = name.split('/').next().unwrap_or(name);
        let ability = AbilityFacts {
            kind: "read".into(),
            about: Dot::parse(about).expect("a dot"),
            rank: Some(0.5),
            frequency: None,
        };
        map.links.insert(link(name), ability);
    }
    map.inferences.push(Inference {
        to: link(WORD),
        from: vec![link(PIECE)],
        kind: "part".into(),
        helps: Some(0.4),
    });
    map
}

fn answer(part: &Value, scaffolds: &Value) -> Value {
    json!({"k": "answer/1", "environment": "review", "task": "read", "rel": {"made-up": "1"}, "cue": [], "scaffolds": scaffolds, "parts": [part]})
}

fn check(name: &str, got: &str) -> Value {
    answer(
        &json!({"need": name, "got": got, "judge": "check"}),
        &json!([]),
    )
}

/// What happened, the day, and the event. The slip is undone by the event after it.
fn story(slip: &EventId) -> Vec<(&'static str, i64, Value)> {
    let worked = json!({"need": WORD, "got": "right", "judge": "check", "how": {"way": "worked_out", "by": "learner"}});
    let option = |at: u32| json!({"shown": {"ch": "text", "v": at.to_string()}});
    let options: Vec<Value> = (1..=4).map(option).collect();
    let chosen = json!({"need": WORD, "got": "right", "judge": "check",
        "resp": {"chose": {"options": options, "chosen": 1}}});
    let given = json!([{"ms": 0, "scaffold": {"kind": {"package": "translation"}, "gives": {WORD: "all"}}}]);
    let met = json!({"k": "meeting/1", "environment": "watch", "from": {"id": "film", "revision": "1"},
        "rel": {"made-up": "1"}, "occ": [{"dots": ["word"], "places": [[0, 4]]}], "scaffolds": [],
        "acts": [{"hover": {"ms": 100, "entry": 0, "lasted": 700}}]});
    let undo = json!({"k": "edit/1", "of": slip, "change": "undo"});
    let right = json!({"need": WORD, "got": "right", "judge": "check"});
    vec![
        ("its piece is answered right", 0, check(PIECE, "right")),
        ("met in a film and hovered", 1, met),
        ("right, but worked out", 2, answer(&worked, &json!([]))),
        ("wrong", 3, check(WORD, "wrong")),
        ("right", 4, check(WORD, "right")),
        (
            "right, with the translation showing",
            8,
            answer(&right, &given),
        ),
        (
            "right, one of four options",
            12,
            answer(&chosen, &json!([])),
        ),
        ("wrong, a slip", 20, check(WORD, "wrong")),
        ("the slip is undone", 20, undo),
        (
            "half a year later, its piece is wrong",
            200,
            check(PIECE, "wrong"),
        ),
    ]
}

fn main() {
    let id = |at: usize| EventId::of("example", &[&at.to_string()]);
    let mut brain = Brain::new(&map());
    let mut records: Vec<Record> = Vec::new();
    let word = link(WORD);
    let show = |what: &str, day: i64, brain: &Brain, records: &[Record]| {
        let now = START + (day + 1) * DAY;
        let chance = brain.chance(&word, now);
        let state = Standing::of(&statements(&word, &Lineage::default(), records)).state();
        println!(
            "| {day} | {what} | {} | {:.0}% | {:.0} to {:.0}% | {:.0}% |",
            state.name(),
            100.0 * chance.manages,
            100.0 * chance.between.0,
            100.0 * chance.between.1,
            100.0 * chance.works_out,
        );
    };
    println!("| Day | What happened | State | Manages | Probably between | Works out |");
    println!("|---|---|---|---|---|---|");
    show("nothing yet", 0, &brain, &records);
    for (at, (what, day, mut event)) in story(&id(7)).into_iter().enumerate() {
        if at == 9 {
            show("half a year of nothing", day, &brain, &records);
        }
        let stamp = json!({"by": "device", "c": at + 1, "t": START + day * DAY + i64::from(at == 8), "z": 0});
        let field = if event["k"] == "answer/1" {
            "origin"
        } else {
            "stamp"
        };
        event[field] = stamp;
        let event = Event::parse(&event.to_string()).expect("an event the history accepts");
        let record = Record { id: id(at), event };
        brain.take(&record);
        records.push(record);
        show(what, day, &brain, &records);
    }
}
