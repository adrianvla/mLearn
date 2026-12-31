//! Every worked example of the knowledge plan, and the rules that decide between events.
use mlearn_core::history::{
    Dot, Event, EventId, Got, Judge, KnowledgeState, Lineage, LinkEnd, MAX_EVENT_BYTES, Outcome,
    Record, Refused, Said, Share, Standing, Statement, Finding, Way, WritingTag, meetings, statements,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Case {
    id: String,
    events: Vec<CaseEvent>,
    links: BTreeMap<LinkEnd, Expected>,
    dots: BTreeMap<Dot, ExpectedMeetings>,
}

#[derive(Deserialize)]
struct CaseEvent {
    id: EventId,
    event: Value,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Expected {
    state: KnowledgeState,
    #[serde(default)]
    said: Option<String>,
    #[serde(default)]
    got: Option<String>,
    #[serde(default)]
    good: usize,
    #[serde(default)]
    bad: usize,
    #[serde(default)]
    joint: Vec<String>,
    #[serde(default)]
    given: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMeetings {
    met: usize,
    opened: Option<usize>,
    replayed: Option<usize>,
}

fn cases() -> Vec<Case> {
    serde_json::from_str(include_str!("history_cases.json")).expect("the fixture is valid")
}

/// Goes through the text form, as storage does.
fn record(id: &EventId, event: &Value) -> Record {
    let event = Event::parse(&event.to_string()).unwrap_or_else(|error| panic!("{error}: {event}"));
    let stored = event.to_text().expect("a checked event can be stored");
    assert_eq!(Event::parse(&stored).as_ref(), Ok(&event));
    Record {
        id: id.clone(),
        event,
    }
}

fn word(outcome: &Outcome) -> String {
    let judge = match outcome.judge {
        Judge::Check => "check",
        Judge::Learner => "self",
        Judge::Outside => "outside",
    };
    let got = match outcome.got {
        Got::Wrong => "wrong",
        Got::Part => "part",
        Got::Shaky => "shaky",
        Got::Right => "right",
        Got::Skip | Got::Unjudged => panic!("nothing was judged"),
    };
    let way = match outcome.way {
        Some(Way::WorkedOut) => ":worked",
        Some(Way::Lucky) => ":lucky",
        Some(Way::Remembered) | None => "",
    };
    let help = match outcome.help {
        None => "",
        Some(Some(Share::Part)) => "+helped",
        Some(Some(Share::All)) => panic!("a link that was given away has no result"),
        Some(None) => "+help?",
    };
    format!(
        "{judge}:{got}{way}{}{help}",
        if outcome.free { ":free" } else { "" }
    )
}

fn summary(found: &[Statement]) -> Expected {
    let mut out = Expected {
        state: Standing::of(found).state(),
        said: None,
        got: None,
        good: 0,
        bad: 0,
        joint: Vec::new(),
        given: 0,
    };
    for statement in found {
        match &statement.finding {
            Finding::Said(Said::Known(_)) => out.said = Some("known".into()),
            Finding::Said(Said::Unknown(_)) => out.said = Some("unknown".into()),
            Finding::Said(Said::Withdraw(_)) => out.said = None,
            Finding::Said(_) => {}
            Finding::Result { outcomes, .. } => {
                let shown = &outcomes[0];
                let worked = matches!(shown.way, Some(Way::WorkedOut | Way::Lucky));
                out.good += usize::from(shown.got == Got::Right && shown.help.is_none() && !worked);
                out.bad += usize::from(shown.got == Got::Wrong);
                out.got = Some(word(shown));
            }
            Finding::Joint(outcome) => out.joint.push(word(outcome)),
            Finding::Given => out.given += 1,
        }
    }
    out
}

fn run(id: &str) {
    let case = cases()
        .into_iter()
        .find(|case| case.id == id)
        .expect("a listed case");
    let records: Vec<_> = case
        .events
        .iter()
        .map(|e| record(&e.id, &e.event))
        .collect();
    for (link, expected) in &case.links {
        let found = summary(&statements(link, &Lineage::default(), &records));
        assert_eq!(&found, expected, "{id}: {link}");
    }
    for (dot, expected) in &case.dots {
        let found = meetings(dot, &Lineage::default(), &records);
        assert_eq!(found.met, expected.met, "{id}: {dot} met");
        assert_eq!(
            found.opened,
            expected.opened.unwrap_or(found.opened),
            "{id}: {dot} opened"
        );
        assert_eq!(
            found.replayed,
            expected.replayed.unwrap_or(found.replayed),
            "{id}: {dot} replayed"
        );
    }
}

macro_rules! cases {
    ($($id:ident)*) => {
        #[allow(non_snake_case)]
        mod case { $(#[test] fn $id() { super::run(stringify!($id)); })* }

        #[test]
        fn every_case_of_the_fixture_is_run_once() {
            let run = BTreeSet::from([$(stringify!($id).to_owned()),*]);
            let all: Vec<_> = cases().into_iter().map(|case| case.id).collect();
            assert_eq!(all.len(), run.len());
            assert_eq!(all.into_iter().collect::<BTreeSet<_>>(), run);
        }
    };
}

cases! {
    C01 C02 C03 C04 C05 C06 C07 C08 C09 E01 E02 E03 E04 E05 E06
    G01 G02 G03 G04 G05 G06 G07 G08 G09 G10 G11 G12 G13 H01 H02 H03 H04
    I01 I02 I03 I04 I05 I06 I07 K01 K02 K03 K04 K05 K06 K07 K08
    L01 L02 L03 L04 L05 L06 L07
    M01 M02 M03 M04 M05 M06 M07 M08 M09 M10 M11 M12 M13 M14 M15 M16 M17 M18
    N01 N02 N03 O01 O02 O03 O04 O05 O06 O07 O08 O09 O10 O11 O12
    P01 P02 P03 P04 P05 P06 P07 P08 Q01 T01 T02 T03 T04 U01 U02 U03 U04
    W01 W02 W03 W04 W05 W06 W07 W08 W09 W10 W11 W12
    X01 X02 X03 X04 X05 X06 X07 X08 X09 X10 X11 X12 X13 X14 X15 X16 X17 X18 X19 X20 X21 X22
}

const LINK: &str = "x:a>e";
const DAY: i64 = 86_400_000;

fn stamp(by: &str, c: u64, t: i64) -> Value {
    json!({"by": by, "c": c, "t": t, "z": 0})
}

fn part(need: &str, got: &str, judge: &str) -> Value {
    json!({"need": need, "got": got, "judge": judge})
}

fn answer(stamp: &Value, scaffolds: &Value, parts: &Value) -> Value {
    json!({"k": "answer/1", "origin": stamp, "environment": "review", "rel": {"x": "1"}, "task": "q",
           "cue": [{"ch": "text", "v": "a"}], "scaffolds": scaffolds, "parts": parts})
}

fn say(stamp: &Value, said: &Value) -> Value {
    json!({"k": "say/1", "stamp": stamp, "environment": "reader", "rel": {"x": "1"}, "cue": [], "scaffolds": [], "said": said})
}

fn edit(stamp: &Value, of: &str, change: &Value) -> Value {
    json!({"k": "edit/1", "stamp": stamp, "of": id(of), "change": change})
}

fn corrected(was: usize, need: &str, got: &str) -> Value {
    json!({"replace": {"rel": {"x": "1"}, "parts": [{"was": was, "need": need, "got": got, "judge": "self"}]}})
}

fn id(name: &str) -> EventId {
    EventId::of("test", &[name])
}

fn state_with(names: &Lineage<LinkEnd>, link: &str, events: &[(&str, Value)]) -> KnowledgeState {
    let mut records: Vec<_> = events
        .iter()
        .map(|(name, event)| record(&id(name), event))
        .collect();
    let link = LinkEnd::parse(link).expect("a link");
    let state = Standing::of(&statements(&link, names, &records)).state();
    records.reverse();
    let reversed = Standing::of(&statements(&link, names, &records)).state();
    assert_eq!(state, reversed, "the order of arrival never matters");
    state
}

fn state(events: &[(&str, Value)]) -> KnowledgeState {
    state_with(&Lineage::default(), LINK, events)
}

#[test]
fn a_later_unaided_miss_replaces_an_old_known_only_for_the_missed_link() {
    let events = [
        ("known a", say(&stamp("A", 1, 0), &json!({"known": LINK}))),
        (
            "known b",
            say(&stamp("A", 2, 1), &json!({"known": "x:b>e"})),
        ),
        (
            "miss",
            answer(
                &stamp("A", 3, 180 * DAY),
                &json!([]),
                &json!([part(LINK, "wrong", "check")]),
            ),
        ),
    ];
    assert_eq!(state(&events), KnowledgeState::InferredUnknown);
    assert_eq!(
        state_with(&Lineage::default(), "x:b>e", &events),
        KnowledgeState::Known
    );
}

#[test]
fn time_alone_never_changes_a_state() {
    let known = [("known", say(&stamp("A", 1, 0), &json!({"known": LINK})))];
    let much_later = (
        "other",
        say(&stamp("A", 2, 9000 * DAY), &json!({"known": "x:b>e"})),
    );
    assert_eq!(
        state(&[known[0].clone(), much_later]),
        KnowledgeState::Known
    );
}

#[test]
fn help_and_near_misses_never_set_a_state() {
    let helped = json!([{"ms": 0, "scaffold": {"kind": {"package": "sentence"}, "gives": {LINK: "part"}}}]);
    let known = ("known", say(&stamp("A", 1, 0), &json!({"known": LINK})));
    for (scaffolds, got) in [
        (&helped, "right"),
        (&helped, "wrong"),
        (&json!([]), "part"),
        (&json!([]), "shaky"),
    ] {
        let later = answer(&stamp("A", 2, DAY), scaffolds, &json!([part(LINK, got, "check")]));
        assert_eq!(
            state(&[("later", later.clone())]),
            KnowledgeState::Untracked,
            "{got}"
        );
        assert_eq!(
            state(&[known.clone(), ("later", later)]),
            KnowledgeState::Known,
            "{got}"
        );
    }
}

/// Another program did not say whether there was help. Then neither a right answer nor a miss is clear.
#[test]
fn an_answer_whose_help_is_unknown_sets_no_state() {
    for got in ["right", "wrong"] {
        let mut copied = answer(
            &stamp("A", 1, 0),
            &json!([]),
            &json!([part(LINK, got, "outside")]),
        );
        copied["origin"] = json!({"key": "note/1", "t": DAY});
        assert_ne!(
            state(&[("copied", copied.clone())]),
            KnowledgeState::Untracked
        );
        copied.as_object_mut().unwrap().remove("scaffolds");
        assert_eq!(
            state(&[("copied", copied)]),
            KnowledgeState::Untracked,
            "{got}"
        );
    }
}

#[test]
fn help_after_the_answer_was_given_does_not_count() {
    let inspected = json!([{"ms": 5000, "scaffold": {"kind": "inspector", "gives": {LINK: "all"}}}]);
    let mut event = answer(
        &stamp("A", 1, 0),
        &inspected,
        &json!([part(LINK, "right", "check")]),
    );
    event["ms"] = json!({"answered": 2000});
    assert_eq!(state(&[("answer", event)]), KnowledgeState::InferredKnown);
}

#[test]
fn a_corrected_slip_never_counts_and_keeps_its_place_in_the_order() {
    let events = [
        (
            "slip",
            answer(
                &stamp("A", 1, 0),
                &json!([]),
                &json!([part(LINK, "wrong", "self")]),
            ),
        ),
        (
            "later",
            answer(
                &stamp("A", 2, DAY),
                &json!([]),
                &json!([part(LINK, "wrong", "self")]),
            ),
        ),
        (
            "fix",
            edit(
                &stamp("A", 3, 2 * DAY),
                "slip",
                &corrected(1, LINK, "right"),
            ),
        ),
    ];
    assert_eq!(state(&events[..1]), KnowledgeState::Unknown);
    assert_eq!(
        state(&[events[0].clone(), events[2].clone()]),
        KnowledgeState::Known
    );
    assert_eq!(
        state(&events),
        KnowledgeState::Unknown,
        "the newer answer still counts"
    );
}

#[test]
fn the_later_change_wins_when_two_devices_changed_one_answer_while_apart() {
    let slip = (
        "slip",
        answer(
            &stamp("A", 1, 0),
            &json!([]),
            &json!([part(LINK, "wrong", "self")]),
        ),
    );
    let right = |by, t| {
        (
            "right",
            edit(&stamp(by, 2, t), "slip", &corrected(1, LINK, "right")),
        )
    };
    let undo = |by, t| ("undo", edit(&stamp(by, 1, t), "slip", &json!("undo")));
    assert_eq!(
        state(&[slip.clone(), right("A", 10), undo("B", 20)]),
        KnowledgeState::Untracked
    );
    assert_eq!(
        state(&[slip, right("A", 20), undo("B", 10)]),
        KnowledgeState::Known
    );
}

#[test]
fn a_word_said_after_a_wrong_clock_still_counts_last() {
    let mut now = stamp("A", 2, 0);
    now["w"] = json!({LINK: DAY + 1});
    let events = [
        ("ahead", say(&stamp("A", 1, DAY), &json!({"known": LINK}))),
        ("now", say(&now, &json!({"unknown": LINK}))),
    ];
    assert_eq!(state(&events), KnowledgeState::Unknown);
}

#[test]
fn taking_a_word_back_leaves_the_answers_and_rejecting_a_state_leaves_nothing() {
    let answered = (
        "answer",
        answer(
            &stamp("A", 1, 0),
            &json!([]),
            &json!([part(LINK, "right", "check")]),
        ),
    );
    let unknown = ("unknown", say(&stamp("A", 2, 1), &json!({"unknown": LINK})));
    let back = ("back", say(&stamp("A", 3, 2), &json!({"withdraw": LINK})));
    let wrong = ("wrong", say(&stamp("A", 3, 2), &json!({"wrong": LINK})));
    assert_eq!(
        state(&[answered.clone(), unknown.clone(), back]),
        KnowledgeState::InferredKnown
    );
    assert_eq!(
        state(&[answered, unknown, wrong]),
        KnowledgeState::Untracked
    );
}

#[test]
fn an_erased_event_never_counts_again() {
    let events = [
        ("known", say(&stamp("A", 1, 0), &json!({"known": LINK}))),
        ("erase", edit(&stamp("A", 2, 1), "known", &json!("erase"))),
        ("undo", edit(&stamp("B", 1, 2), "known", &json!("undo"))),
    ];
    assert_eq!(state(&events), KnowledgeState::Untracked);
}

#[test]
fn a_renamed_link_keeps_its_history_and_a_split_one_starts_untracked() {
    let known = [("known", say(&stamp("A", 1, 0), &json!({"known": LINK})))];
    let link = |text| LinkEnd::parse(text).expect("a link");
    let renamed = Lineage::new([
        (link("x:new>e"), link(LINK)),
        (link("x:newer>e"), link("x:new>e")),
    ]);
    assert_eq!(
        state_with(&renamed, "x:newer>e", &known),
        KnowledgeState::Known
    );
    assert_eq!(
        state_with(&renamed, "x:half>e", &known),
        KnowledgeState::Untracked
    );
}

fn nested(depth: usize) -> Value {
    (0..depth).fold(json!(LINK), |inner, _| json!({"all": [inner]}))
}

#[test]
fn malformed_events_are_refused_with_a_reason() {
    let good = answer(
        &stamp("A", 1, 0),
        &json!([]),
        &json!([part(LINK, "right", "check")]),
    );
    let meeting = |occ: Value| {
        json!({"k": "meeting/1", "stamp": stamp("A", 1, 0), "environment": "reader",
        "from": {"id": "book", "revision": "1"}, "rel": {"x": "1"}, "occ": occ, "scaffolds": [], "acts": []})
    };
    let with = |field: &str, value: Value| {
        let mut event = good.clone();
        event[field] = value;
        event
    };
    let needs = |need: Value| {
        with(
            "parts",
            json!([{"need": need, "got": "right", "judge": "check"}]),
        )
    };
    assert!(Event::parse(&good.to_string()).is_ok());
    assert!(Event::parse(&needs(nested(32)).to_string()).is_ok());

    assert_eq!(
        Event::parse(&with("session", Value::Null).to_string()),
        Err(Refused::Null)
    );
    assert_eq!(
        Event::parse(&needs(nested(33)).to_string()),
        Err(Refused::TooDeep)
    );
    let large = with("session", json!("x".repeat(MAX_EVENT_BYTES)));
    assert_eq!(Event::parse(&large.to_string()), Err(Refused::TooLarge));

    let rule = |event: Value| {
        let refused = Event::parse(&event.to_string());
        assert!(
            matches!(refused, Err(Refused::Rule(_))),
            "{refused:?}: {event}"
        );
    };
    rule(with(
        "cue",
        json!([{"ch": "audio", "v": "clip", "span": [9, 3]}]),
    ));
    rule(with("ms", json!({"answered": 9, "submitted": 3})));
    rule(needs(json!({"all": [LINK, LINK]})));
    rule(needs(json!({"all": [LINK, "x:a>e#2"]})));
    rule(needs(json!({"any": []})));
    let entry = |of: Value| json!({"dots": ["x:a"], "places": [[0, 1]], "of": of});
    rule(meeting(json!([entry(json!([1])), entry(json!([0]))])));
    rule(meeting(json!([entry(json!([7]))])));
    let mut early = stamp("A", 1, 100);
    early["w"] = json!({LINK: 50});
    rule(with("origin", early));

    let malformed = |raw: &str| {
        let refused = Event::parse(raw);
        assert!(
            matches!(refused, Err(Refused::Malformed(_))),
            "{refused:?}: {:.80}",
            raw
        );
    };
    malformed("");
    malformed("[]");
    malformed(r#"{"k":"answer/2"}"#);
    malformed(&with("surprise", json!(1)).to_string());
    malformed(&needs(nested(65)).to_string());
    for name in ["a", "x:a>", ">e", "@a>e", "x:a>e>f", "x:a>e#0", "x:a>e#1#2"] {
        malformed(&needs(json!(name)).to_string());
    }
}

#[test]
fn an_event_that_could_not_be_read_again_is_not_written() {
    let right = part(LINK, "right", "check");
    let answer = answer(&stamp("A", 1, 0), &json!([]), &json!([right]));
    let mut event = Event::parse(&answer.to_string()).unwrap();
    assert!(Event::parse(&event.to_text().unwrap()).is_ok());
    let Event::Answer(answer) = &mut event else {
        panic!("an answer")
    };
    answer.parts[0].raw = Some(json!({"quality": null}));
    assert_eq!(event.to_text(), Err(Refused::Null));
}

#[test]
fn a_writing_is_a_well_formed_tag_with_one_spelling() {
    for good in ["ja", "zh-Hans", "zh-Hant-HK", "sr-Cyrl", "es-419", "de-1996", "x-tide", "zh-Latn-x-old"] {
        assert_eq!(WritingTag::parse(good).unwrap().as_str(), good);
    }
    let long = format!("zh-{}", ["abcdefgh"; 4].join("-"));
    for bad in ["", "-", "j", "x", "JA", "zh-hans", "zh-HANS", "zh_Hans", "zh-Hans-", "zh--Hans", "zh-x",
        "es-abcdefghi", "日本", "ja>x", " ja", long.as_str()] {
        assert!(WritingTag::parse(bad).is_err(), "{bad}");
    }
}
