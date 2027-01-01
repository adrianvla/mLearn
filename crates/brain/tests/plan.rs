//! The examples of the knowledge plan that are about knowing, forgetting, choosing and failing.
//! The names are made up; the library must work for any of them.
use mlearn_brain::{
    AbilityFacts, Ask, Brain, Confusion, Goal, Inference, LeechReason, Map, Moment, NOTHING, Probe,
    Trait,
};
use mlearn_core::{
    Environment,
    history::{
        Dot, Event, EventId, KnowledgeState, Lineage, LinkEnd, Need, Record, Scaffold,
        ScaffoldKind, Share, Standing, statements,
    },
};
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;
const START: i64 = 1_700_000_000_000;

fn link(name: &str) -> LinkEnd {
    LinkEnd::parse(name).expect("a link with its end")
}

/// Words 0 to 59, each with a heard, a read and a found meaning. Reading can go through
/// the parts of the next word.
fn map() -> Map {
    let mut map = Map::default();
    for word in 0..60 {
        for kind in ["heard", "read", "found"] {
            let ability = AbilityFacts {
                kind: kind.into(),
                about: Dot::parse(&format!("w{word}")).expect("a dot"),
                rank: Some(f64::from(word) / 60.0),
                frequency: None,
            };
            map.links
                .insert(link(&format!("w{word}/{kind}>m")), ability);
        }
        map.inferences.push(Inference {
            to: link(&format!("w{word}/read>m")),
            from: vec![link(&format!("w{}/read>m", (word + 1) % 60))],
            kind: "part".into(),
            helps: Some(0.4),
        });
    }
    map
}

/// Events of one device, in the order they are made.
#[derive(Default)]
struct Device {
    count: u64,
    records: Vec<Record>,
}

impl Device {
    fn save(&mut self, at: i64, mut event: Value) -> EventId {
        self.count += 1;
        let stamp = json!({"by": "device", "c": self.count, "t": at, "z": 0});
        let field = if event["k"] == "answer/1" {
            "origin"
        } else {
            "stamp"
        };
        event[field] = stamp;
        let event = Event::parse(&event.to_string()).unwrap_or_else(|error| panic!("{error}"));
        let id = EventId::of("test", &[&self.count.to_string()]);
        let record = Record {
            id: id.clone(),
            event,
        };
        self.records.push(record);
        id
    }

    fn answer(&mut self, at: i64, need: &Value, got: &str) -> EventId {
        self.part(
            at,
            json!({"need": need, "got": got, "judge": "check", "free": false}),
        )
    }

    fn part(&mut self, at: i64, part: Value) -> EventId {
        self.full(at, json!([part]), json!([]), None)
    }

    fn full(&mut self, at: i64, parts: Value, scaffolds: Value, resp: Option<Value>) -> EventId {
        let mut event = json!({"k": "answer/1", "environment": "review", "rel": {"p": "1"}, "task": "q",
            "cue": [{"ch": "t", "v": "cue"}], "scaffolds": scaffolds, "parts": parts});
        for part in event["parts"].as_array_mut().expect("parts") {
            if part["free"] == false {
                part.as_object_mut().expect("a part").remove("free");
            }
        }
        if let Some(resp) = resp {
            event["resp"] = resp;
        }
        self.save(at, event)
    }

    fn say(&mut self, at: i64, said: Value) -> EventId {
        self.save(
            at,
            json!({"k": "say/1", "environment": "reader", "rel": {"p": "1"}, "cue": [{"ch": "t", "v": "cue"}], "scaffolds": [], "said": said}),
        )
    }

    fn met(&mut self, at: i64, dots: &[&str]) -> EventId {
        let entry = |dot: &&str| json!({"dots": [dot], "places": [[0, 3]]});
        let occ: Vec<Value> = dots.iter().map(entry).collect();
        self.save(
            at,
            json!({"k": "meeting/1", "environment": "watch", "from": {"id": "film", "revision": "1"},
                "rel": {"p": "1"}, "occ": occ, "scaffolds": [], "acts": []}),
        )
    }

    fn change(&mut self, at: i64, of: &EventId, change: Value) -> EventId {
        self.save(at, json!({"k": "edit/1", "of": of, "change": change}))
    }

    fn brain(&self) -> Brain {
        let mut brain = Brain::new(&map());
        brain.take_all(&self.records);
        brain
    }
}

fn ask(need: &str) -> Ask {
    Ask {
        need: serde_json::from_value(json!(need)).expect("a need"),
        scaffolds: Vec::new(),
        options: 0,
        lures: Vec::new(),
    }
}

fn probe(need: &str, about: &str) -> Probe {
    Probe {
        task: "q".into(),
        about: Dot::parse(about).expect("a dot"),
        ask: ask(need),
        shows: Vec::new(),
        minutes: 0.2,
    }
}

fn giving(name: &str, share: Share) -> Scaffold {
    Scaffold {
        kind: ScaffoldKind::Inspector,
        gives: [(link(name), share)].into(),
    }
}

fn review() -> Moment {
    Moment {
        environment: Environment::Review,
        interruption: 0.0,
    }
}

fn studied(days: i64) -> Device {
    let mut device = Device::default();
    for word in 0..20 {
        for (turn, day) in [0, 3, 12].into_iter().enumerate() {
            if day <= days {
                let got = if word % 5 == 0 && turn == 1 {
                    "wrong"
                } else {
                    "right"
                };
                let need = json!(format!("w{word}/read>m"));
                device.answer(START + day * DAY + word * 60_000, &need, got);
            }
        }
    }
    device
}

/// Every answer shows the solution, and for an hour the app says so.
fn is_just_asked(device: &Device, need: &str, now: i64) -> bool {
    device.records.iter().any(|record| match &record.event {
        Event::Answer(answer) => {
            let uses = answer.parts.iter().flat_map(|part| part.need.uses());
            let mut links = uses.map(|link| link.of.to_string());
            now - record.event.moment(|_| true) < 60 * MINUTE && links.any(|link| link == need)
        }
        _ => false,
    })
}

/// What Review asks: the words of a class, each shown a moment ago if it was asked in this sitting.
fn sitting(device: &Device, words: &[&str], now: i64) -> Option<String> {
    let brain = device.brain();
    let probes: Vec<Probe> = words
        .iter()
        .map(|word| {
            let need = format!("{word}/read>m");
            let mut probe = probe(&need, word);
            if is_just_asked(device, &need, now) {
                let mut shown = giving(&need, Share::All);
                shown.kind = ScaffoldKind::SolutionBefore;
                probe.ask.scaffolds.push(shown);
            }
            probe
        })
        .collect();
    let choice = brain.next(&probes, &[], &review(), now, 0);
    choice.ask.first().map(|&at| words[at].to_owned())
}

/// An answer in this sitting, with the solution that was shown before a second try.
fn tried(device: &mut Device, at: i64, word: &str, got: &str) {
    let need = format!("{word}/read>m");
    let before = is_just_asked(device, &need, at);
    let shown =
        json!([{"ms": 0, "scaffold": {"kind": "solution_before", "gives": {&need: "all"}}}]);
    let shown = if before { shown } else { json!([]) };
    device.full(
        at,
        json!([{"need": need, "got": got, "judge": "check"}]),
        shown,
        None,
    );
}

#[test]
fn a_missed_word_comes_back_last_with_others_between_until_it_is_answered_well() {
    let words = ["w1", "w2", "w3", "w4"];
    let mut device = Device::default();
    let mut asked = Vec::new();
    for turn in 0..12 {
        let now = START + turn * MINUTE;
        let Some(word) = sitting(&device, &words, now) else {
            break;
        };
        // One word comes with the second try, one with the third.
        let tries = asked.iter().filter(|one| **one == word).count();
        let got = match (word.as_str(), tries) {
            ("w1" | "w2", 0) | ("w1", 1) => "wrong",
            _ => "right",
        };
        tried(&mut device, now, &word, got);
        asked.push(word);
    }
    let first: std::collections::BTreeSet<_> = asked[..4].iter().collect();
    assert_eq!(
        first.len(),
        4,
        "every word comes before any comes twice: {asked:?}"
    );
    let count = |word: &str| asked.iter().filter(|one| *one == word).count();
    assert_eq!(words.map(count), [3, 2, 1, 1], "{asked:?}");
    assert!(asked.windows(2).all(|two| two[0] != two[1]), "{asked:?}");
}

#[test]
fn a_word_alone_is_not_asked_again_at_once_and_one_that_never_comes_is_let_go() {
    let mut device = Device::default();
    tried(&mut device, START, "w1", "wrong");
    assert_eq!(sitting(&device, &["w1"], START + MINUTE), None);
    for turn in 1..8 {
        let word = if turn % 2 == 0 { "w1" } else { "w2" };
        tried(&mut device, START + turn * MINUTE, word, "wrong");
    }
    assert_eq!(sitting(&device, &["w1", "w2"], START + 9 * MINUTE), None);
    // The next day it is a word like any other.
    assert!(sitting(&device, &["w1", "w2"], START + 2 * DAY).is_some());
}

/// Word Sync goes through words nobody was asked about, most of them in no map.
#[test]
fn an_unasked_word_is_worth_more_the_more_often_it_comes_up() {
    let device = studied(12);
    let word = |name: &str, frequency| mlearn_brain::Unasked {
        link: link(&format!("{name}/read>m")),
        about: Dot::parse(name).unwrap(),
        frequency,
    };
    let now = START + 13 * DAY;
    let worth = |words: &[mlearn_brain::Unasked]| device.brain().worth_asking(words, now);
    let common = worth(&[
        word("new1", Some(1e-6)),
        word("new2", Some(1e-3)),
        word("new3", Some(1e-4)),
    ]);
    assert!(common[1] > common[2] && common[2] > common[0], "{common:?}");
    let unknown = worth(&[word("new1", None), word("new2", None)]);
    assert!(unknown[0] > 0.0 && unknown[0] == unknown[1], "{unknown:?}");
}

/// Seconds after the solution the curve sees nothing to gain. Whether the word comes back must not
/// hang on how fast the others were answered.
#[test]
fn a_missed_word_comes_back_however_soon_the_others_were_answered() {
    for known in [false, true] {
        for gap in [1, 3, 8, 20, 45, 90, 240, 900] {
            let mut device = Device::default();
            if known {
                device.answer(START - 9 * DAY, &json!("w1/read>m"), "right");
            }
            tried(&mut device, START, "w1", "wrong");
            tried(&mut device, START + gap * 1_000, "w2", "right");
            tried(&mut device, START + 2 * gap * 1_000, "w3", "right");
            let again = sitting(&device, &["w1", "w2", "w3"], START + 3 * gap * 1_000);
            assert_eq!(
                again.as_deref(),
                Some("w1"),
                "{gap} s, known before: {known}"
            );
        }
    }
}

/// The same for every ability, alone or with others, whatever the learner knew before, how fast they
/// answer and how chance decides.
#[test]
fn whatever_was_missed_is_asked_again_before_review_ends() {
    let mut state = 7_u64;
    let mut pick = |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % below
    };
    for seed in 0..400 {
        let mut device = Device::default();
        let words = ["w1", "w2", "w3"].map(|word| {
            let asked = pick(7) + 1;
            let kinds = ["heard", "read", "found"].into_iter().enumerate();
            let kinds = kinds.filter(|(at, _)| asked >> at & 1 == 1);
            (
                word,
                kinds
                    .map(|(_, kind)| format!("{word}/{kind}>m"))
                    .collect::<Vec<_>>(),
            )
        });
        for (_, needs) in &words {
            for need in needs {
                for _ in 0..pick(4) {
                    let days = 1 + i64::try_from(pick(40)).unwrap();
                    let got = if pick(3) == 0 { "wrong" } else { "right" };
                    device.answer(START - days * DAY, &json!(need), got);
                }
            }
        }
        let mut now = START;
        for (word, needs) in &words {
            // Of the first question one part or more is missed.
            let wrong = usize::try_from(pick(needs.len() as u64)).unwrap();
            let parts = needs.iter().enumerate().map(|(at, need)| {
                let is_missed = *word == "w1" && (at == wrong || pick(2) == 0);
                json!({"need": need, "got": if is_missed { "wrong" } else { "right" }, "judge": "self"})
            });
            let parts: Vec<_> = parts.collect();
            device.full(now, json!(parts), json!([]), None);
            now += 1_000 + i64::try_from(pick(600_000)).unwrap();
        }
        let probes = words
            .iter()
            .flat_map(|(word, needs)| needs.iter().map(|need| just_shown(need, word)));
        let probes: Vec<_> = probes.collect();
        let choice = device.brain().next(&probes, &[], &review(), now, seed);
        let asked = choice.ask.first().map(|&at| probes[at].about.to_string());
        assert_eq!(asked.as_deref(), Some("w1"), "{seed}: {words:?}");
    }
}

/// One part right and one missed: the question is not over.
#[test]
fn a_question_that_was_missed_in_part_comes_back_as_a_whole() {
    let mut device = Device::default();
    device.full(
        START,
        json!([{"need": "w1/read>m", "got": "right", "judge": "self"},
            {"need": "w1/say>m", "got": "wrong", "judge": "self"}]),
        json!([]),
        None,
    );
    tried(&mut device, START + 20_000, "w9", "right");
    let parts = [just_shown("w1/read>m", "w1"), just_shown("w1/say>m", "w1")];
    let choice = device
        .brain()
        .next(&parts, &[], &review(), START + 40_000, 0);
    assert_eq!(choice.ask.len(), 2);
}

/// Hard words are missed on many days. What was missed yesterday is no try of today.
#[test]
fn a_word_that_was_missed_every_day_still_gets_its_tries_today() {
    let mut device = Device::default();
    for days in (0..5).rev() {
        // A little earlier each day.
        let at = START - days * (DAY - 10 * MINUTE);
        tried(&mut device, at, "w1", "wrong");
    }
    tried(&mut device, START + MINUTE, "w2", "right");
    let again = sitting(&device, &["w1", "w2"], START + 2 * MINUTE);
    assert_eq!(again.as_deref(), Some("w1"));
}

/// A minute after the solution, a right answer says little about next week.
#[test]
fn a_right_answer_just_after_the_solution_moves_the_chance_little() {
    let word = link("w1/read>m");
    let later = START + 7 * DAY;
    let week = |device: &Device| device.brain().chance(&word, later).manages;
    let mut missed = Device::default();
    tried(&mut missed, START, "w1", "wrong");
    let mut again = Device::default();
    tried(&mut again, START, "w1", "wrong");
    tried(&mut again, START + MINUTE, "w1", "right");
    let mut cold = Device::default();
    tried(&mut cold, START, "w1", "right");
    let (missed, again, cold) = (week(&missed), week(&again), week(&cold));
    assert!(again >= missed, "{missed} {again}");
    assert!(
        again - missed < (cold - missed) / 3.0,
        "{missed} {again} {cold}"
    );

    // Nobody missed the other direction, so what was just seen of it proves nothing at all.
    let mut shown = Device::default();
    let gives =
        json!([{"ms": 0, "scaffold": {"kind": "solution_before", "gives": {"w1/read>m": "all"}}}]);
    shown.full(
        START,
        json!([{"need": "w1/read>m", "got": "right", "judge": "check"}]),
        gives,
        None,
    );
    let nothing = Device::default();
    assert!((week(&shown) - week(&nothing)).abs() < 1e-12);

    let told = statements(&word, &Lineage::default(), &shown.records);
    assert_eq!(Standing::of(&told).state(), KnowledgeState::Untracked);
}

/// However well it was known before, minutes after its solution a right answer never makes it
/// "Known?". The miss stays the newest thing that says anything.
#[test]
fn right_answers_within_minutes_of_the_solution_never_make_a_word_known() {
    let state = |minutes: &[(i64, &str)]| {
        let mut device = Device::default();
        for days in [60, 30, 12, 4] {
            device.answer(START - days * DAY, &json!("w1/read>m"), "right");
        }
        for (at, got) in minutes {
            tried(&mut device, START + at * MINUTE, "w1", got);
        }
        let told = statements(&link("w1/read>m"), &Lineage::default(), &device.records);
        Standing::of(&told).state()
    };
    assert_eq!(state(&[]), KnowledgeState::InferredKnown);
    for minutes in [
        &[(0, "wrong"), (1, "right")][..],
        &[(0, "wrong"), (1, "right"), (9, "right")],
    ] {
        assert_eq!(
            state(minutes),
            KnowledgeState::InferredUnknown,
            "{minutes:?}"
        );
    }
}

/// The same with a restart in the middle, and where another device sends its part later.
#[test]
fn a_second_try_is_the_same_in_whatever_order_the_answers_arrive() {
    let words = ["w1", "w2", "w3", "w4"];
    let mut device = Device::default();
    let sitting = [
        ("w1", "wrong"),
        ("w2", "wrong"),
        ("w3", "right"),
        ("w4", "wrong"),
        ("w1", "right"),
        ("w2", "wrong"),
    ];
    for (turn, (word, got)) in sitting.into_iter().enumerate() {
        tried(&mut device, START + turn as i64 * MINUTE, word, got);
    }
    let now = START + 7 * MINUTE;
    let seen = |order: &[usize], at_once: usize| {
        let mut brain = Brain::new(&map());
        let records: Vec<Record> = order.iter().map(|&at| device.records[at].clone()).collect();
        records
            .chunks(at_once)
            .for_each(|some| brain.take_all(some));
        let probes = words.map(|word| just_shown(&format!("{word}/read>m"), word));
        let chances = words.map(|word| brain.chance(&link(&format!("{word}/read>m")), now));
        (brain.next(&probes, &[], &review(), now, 0), chances)
    };
    let whole = seen(&[0, 1, 2, 3, 4, 5], 6);
    // w4 was missed longest ago and nothing else is left that helps more.
    assert_eq!(whole.0.ask.first().map(|&at| words[at]), Some("w4"));
    for (order, at_once) in [
        (&[0, 1, 2, 3, 4, 5], 1),
        (&[5, 4, 3, 2, 1, 0], 1),
        (&[3, 4, 5, 0, 1, 2], 3),
        (&[1, 3, 5, 0, 2, 4], 2),
    ] {
        assert!(seen(order, at_once) == whole, "{order:?} by {at_once}");
    }
}

fn just_shown(need: &str, word: &str) -> Probe {
    let mut probe = probe(need, word);
    let mut shown = giving(need, Share::All);
    shown.kind = ScaffoldKind::SolutionBefore;
    probe.ask.scaffolds.push(shown);
    probe
}

/// Word Sync asked how it is written. Review asks that and how it is said, with the same cue and the
/// same answer, so the second part is no new question.
#[test]
fn one_part_more_makes_no_new_question_of_what_was_just_answered() {
    let now = START + MINUTE;
    let asks = |got: &str| {
        let mut device = Device::default();
        tried(&mut device, START, "w1", got);
        tried(&mut device, START + 1_000, "w9", "right");
        let parts = [just_shown("w1/read>m", "w1"), just_shown("w1/say>m", "w1")];
        device
            .brain()
            .next(&parts, &[], &review(), now, 0)
            .ask
            .len()
    };
    assert_eq!(asks("right"), 0);
    assert_eq!(asks("wrong"), 2, "missed, it comes again as a whole");
}

/// What was looked up and never asked comes last, and before any second try.
#[test]
fn a_new_word_that_was_just_looked_up_is_asked_after_the_others_and_before_second_tries() {
    let mut device = Device::default();
    tried(&mut device, START, "w1", "wrong");
    tried(&mut device, START + 1_000, "w9", "right");
    let now = START + MINUTE;
    let mut saved = probe("w2/read>m", "w2");
    let mut shown = giving("w2/read>m", Share::All);
    shown.kind = ScaffoldKind::Inspector;
    saved.ask.scaffolds.push(shown);
    let missed = just_shown("w1/read>m", "w1");
    let other = probe("w3/read>m", "w3");
    let first = |probes: &[Probe]| {
        let choice = device.brain().next(probes, &[], &review(), now, 0);
        choice.ask.first().map(|&at| probes[at].about.to_string())
    };
    let all = [missed.clone(), saved.clone(), other];
    assert_eq!(first(&all).as_deref(), Some("w3"));
    assert_eq!(first(&all[..2]).as_deref(), Some("w2"));
    assert_eq!(first(&all[..1]).as_deref(), Some("w1"));
    // Nobody is interrupted for something they have just seen.
    let moment = Moment {
        interruption: 0.1,
        ..review()
    };
    let interrupted = device.brain().next(&all[..2], &[], &moment, now, 0);
    assert!(interrupted.ask.is_empty());
}

#[test]
fn time_makes_it_less_sure_and_never_flips_a_state() {
    let brain = studied(12).brain();
    let known = link("w1/read>m");
    let mut last = 1.0;
    for day in [12, 13, 20, 60, 200, 400, 900] {
        let chance = brain.chance(&known, START + day * DAY);
        assert!(chance.manages < last, "day {day}");
        assert!(
            last - chance.manages < 0.3 || last > 0.999,
            "no cliff at day {day}"
        );
        last = chance.manages;
    }
    let records = studied(12).records;
    let told = statements(&known, &mlearn_core::history::Lineage::default(), &records);
    assert_eq!(Standing::of(&told).state(), KnowledgeState::InferredKnown);
}

#[test]
fn a_long_break_makes_everything_less_sure_and_a_few_checks_move_all_words_together() {
    let studied = studied(12);
    let later = START + 200 * DAY;
    let unseen = link("w19/read>m");
    let before = studied.brain().chance(&unseen, later + DAY);
    let after = |got: &str| {
        let mut device = Device {
            count: studied.count,
            records: studied.records.clone(),
        };
        for word in 1..9 {
            let need = json!(format!("w{word}/read>m"));
            device.answer(later + word * 60_000, &need, got);
        }
        device.brain().chance(&unseen, later + DAY)
    };
    assert!(after("right").manages > before.manages + 0.02);
    assert!(after("wrong").manages < before.manages - 0.1);
}

#[test]
fn a_worked_out_answer_teaches_working_out_and_leaves_memory_alone() {
    let mut device = studied(3);
    let before = device.brain();
    let at = START + 4 * DAY;
    let part = json!({"need": "w19/heard>m", "got": "right", "judge": "check",
        "how": {"way": "worked_out", "by": "learner"}});
    device.part(at, part);
    let brain = device.brain();
    let heard = brain.chance(&link("w19/heard>m"), at + DAY);
    assert!(heard.why.answers < 1e-9);
    for name in ["w19/heard>m", "w18/heard>m", "w1/read>m"] {
        let remembers = |brain: &Brain| brain.chance(&link(name), at + DAY).manages;
        assert!(remembers(&brain) <= remembers(&before), "{name}");
    }

    for word in [30, 32, 34] {
        device.answer(at, &json!(format!("w{}/read>m", word + 1)), "right");
        let part = json!({"need": format!("w{word}/read>m"), "got": "right", "judge": "check",
            "how": {"way": "worked_out", "by": "learner"}});
        device.part(at + 1000, part);
    }
    let after = device.brain();
    let works = |brain: &Brain| {
        let habits = brain.learning().now;
        let habit = habits.iter().find(|habit| habit.about == Trait::WorksOut);
        habit
            .map(|habit| habit.value)
            .expect("one kind of inference")
    };
    assert!(works(&after) > works(&before));
}

#[test]
fn only_real_answers_travel_and_only_one_step() {
    let mut device = Device::default();
    device.answer(START, &json!("w11/read>m"), "right");
    let brain = device.brain();
    let chance = |word: u32| brain.chance(&link(&format!("w{word}/read>m")), START + DAY);
    assert!(chance(10).works_out > 0.0, "w10 leads through w11");
    assert_eq!(chance(10).why.through, [link("w11/read>m")]);
    assert!(
        chance(9).works_out == 0.0,
        "w9 would need a guess about w10"
    );
    let mut alone = map();
    alone.inferences.clear();
    let mut without = Brain::new(&alone);
    without.take_all(&device.records);
    let same = without.chance(&link("w10/read>m"), START + DAY);
    assert_eq!(
        (chance(10).manages, chance(10).between),
        (same.manages, same.between),
        "what leads there explains, and is no part of the chance"
    );
}

#[test]
fn help_proves_only_what_it_did_not_give_away() {
    let need = json!([{"need": "w1/read>m", "got": "right", "judge": "check"}]);
    let answers = |share: Option<&str>| {
        let mut device = Device::default();
        let gives = share.map_or(
            json!([]),
            |share| json!([{"ms": 0, "scaffold": {"kind": {"package": "note"}, "gives": {"w1/read>m": share}}}]),
        );
        device.full(START, need.clone(), gives, None);
        device
            .brain()
            .chance(&link("w1/read>m"), START + DAY)
            .why
            .answers
    };
    assert!(answers(Some("all")) < 1e-9);
    assert!(answers(Some("part")) > 0.0 && answers(Some("part")) < answers(None));
}

#[test]
fn a_miss_with_two_possible_causes_falls_on_the_shakier_link() {
    let mut device = Device::default();
    for turn in 0..5 {
        device.answer(START + turn * 5 * DAY, &json!("w1/read>m"), "right");
    }
    device.answer(START + 20 * DAY, &json!("w2/read>m"), "wrong");
    let at = START + 21 * DAY;
    let before = device.brain();
    device.answer(at, &json!({"all": ["w1/read>m", "w2/read>m"]}), "wrong");
    let after = device.brain();
    let misses = |brain: &Brain, name: &str| brain.chance(&link(name), at).why.misses;
    let strong = misses(&after, "w1/read>m") - misses(&before, "w1/read>m");
    let shaky = misses(&after, "w2/read>m") - misses(&before, "w2/read>m");
    assert!(
        shaky > 0.7 && strong < 0.3,
        "shaky {shaky}, strong {strong}"
    );
}

#[test]
fn a_miss_just_after_the_solution_counts_for_that_word_and_a_right_answer_for_none() {
    let after = |got: Option<&str>| {
        let mut device = studied(12);
        let (need, at) = (json!("w1/read>m"), START + 20 * DAY);
        device.answer(at, &need, "right");
        if let Some(got) = got {
            let shown = json!([{"ms": 0, "scaffold": {"kind": "solution_before", "gives": {"w1/read>m": "all"}}}]);
            let part = json!([{"need": need, "got": got, "judge": "self"}]);
            device.full(at + 60_000, part, shown, None);
        }
        let brain = device.brain();
        ["w1/read>m", "w7/read>m"].map(|name| brain.chance(&link(name), at + DAY))
    };
    let ([before, other], [missed, untouched]) = (after(None), after(Some("wrong")));
    assert!(missed.manages < before.manages);
    assert!(missed.why.misses > before.why.misses + 0.9);
    assert!((other.manages - untouched.manages).abs() < 1e-3);
    let [right, _] = after(Some("right"));
    assert!((right.manages - before.manages).abs() < 1e-9 && right.why == before.why);
}

#[test]
fn meeting_and_hovering_change_nothing() {
    let mut device = studied(3);
    let at = START + 4 * DAY;
    let before = device.brain().chance(&link("w1/read>m"), at + DAY);
    device.save(
        at,
        json!({"k": "meeting/1", "environment": "watch", "from": {"id": "film", "revision": "1"}, "rel": {"p": "1"},
            "occ": [{"dots": ["w1"], "places": [[0, 3]]}], "scaffolds": [],
            "acts": [{"hover": {"ms": 10, "entry": 0, "lasted": 900}}]}),
    );
    assert_eq!(device.brain().chance(&link("w1/read>m"), at + DAY), before);
}

#[test]
fn the_same_events_give_the_same_numbers_in_any_order() {
    let mut device = studied(12);
    let at = START + 13 * DAY;
    let slip = device.answer(at, &json!("w3/read>m"), "wrong");
    device.answer(
        at + 1,
        &json!({"any": ["w4/read>m", "new/kind>m"]}),
        "right",
    );
    device.answer(
        at + 2,
        &json!({"all": ["other/kind>m", "new/kind>m"]}),
        "wrong",
    );
    device.say(at + 3, json!({"known": "w5/heard>m"}));
    let gone = device.answer(at + 4, &json!("w6/read>m"), "wrong");
    device.change(at + 5, &gone, json!("undo"));
    let fixed = json!({"replace": {"rel": {"p": "1"}, "parts": [
        {"was": 1, "need": "w3/read>m", "got": "right", "judge": "self"}]}});
    device.change(at + 6, &slip, fixed);
    let erased = device.answer(at + 7, &json!("w7/read>m"), "wrong");
    device.change(at + 8, &erased, json!("erase"));
    let helped = json!([{"ms": 0, "scaffold": {"kind": {"package": "hint"}, "gives": {"w8/read>m": "part"}}}]);
    let part = json!([{"need": "w8/read>m", "got": "right", "judge": "check"}]);
    device.full(at + 9, part, helped, None);

    let numbers = |brain: &Brain| {
        let names = [
            "w3/read>m",
            "w5/heard>m",
            "w6/read>m",
            "w7/read>m",
            "w8/read>m",
            "new/kind>m",
            "other/kind>m",
        ];
        names.map(|name| brain.chance(&link(name), at + 9 * DAY))
    };
    let whole = device.brain();
    let mut one_by_one = Brain::new(&map());
    device
        .records
        .iter()
        .for_each(|record| one_by_one.take(record));
    let mut backwards = Brain::new(&map());
    device
        .records
        .iter()
        .rev()
        .for_each(|record| backwards.take(record));
    let mut twice = Brain::new(&map());
    let (even, odd): (Vec<_>, Vec<_>) = device.records.iter().partition(|r| r.id.as_str() < "8");
    twice.take_all(odd.iter().copied().chain(even.iter().copied()));
    twice.take_all(even);
    for other in [&one_by_one, &backwards, &twice] {
        assert_eq!(numbers(&whole), numbers(other));
        assert_eq!(whole.learning().now, other.learning().now);
    }
}

#[test]
fn an_undone_answer_was_never_there() {
    let mut device = studied(12);
    let at = START + 13 * DAY;
    let before = device.brain().chance(&link("w3/read>m"), at + DAY);
    let mut brain = device.brain();
    let slip = device.answer(at, &json!("w3/read>m"), "wrong");
    brain.take(device.records.last().expect("the slip"));
    assert!(brain.chance(&link("w3/read>m"), at + DAY).manages < before.manages);
    device.change(at + 1, &slip, json!("undo"));
    brain.take(device.records.last().expect("the change"));
    assert_eq!(brain.chance(&link("w3/read>m"), at + DAY), before);
}

#[test]
fn something_never_heard_of_still_gets_a_chance() {
    let chance = Brain::new(&Map::default()).chance(&link("who/knows>m"), START);
    assert!(chance.manages > 0.0 && chance.manages < 1.0);
    assert!(
        chance.between.0 < 0.3 && chance.between.1 > 0.7,
        "and nothing is sure"
    );
}

#[test]
fn nothing_to_ask_is_an_answer() {
    let brain = studied(3).brain();
    let choice = brain.next(&[], &[], &review(), START + 4 * DAY, 1);
    assert_eq!((choice.ask.len(), choice.took.as_str()), (0, NOTHING));
    assert_eq!(
        choice.options.last().map(|option| option.name.as_str()),
        Some(NOTHING)
    );
}

#[test]
fn an_interruption_must_be_worth_it() {
    let brain = studied(12).brain();
    let probes: Vec<Probe> = (0..20)
        .map(|word| probe(&format!("w{word}/read>m"), &format!("w{word}")))
        .collect();
    let now = START + 60 * DAY;
    let film = Moment {
        environment: Environment::Watch,
        interruption: 3.0,
    };
    assert!(!brain.next(&probes, &[], &review(), now, 1).ask.is_empty());
    assert!(brain.next(&probes, &[], &film, now, 1).ask.is_empty());
}

#[test]
fn fitting_parts_are_asked_together_and_a_spoiler_is_not() {
    let brain = Device::default().brain();
    let (read, heard) = (probe("w1/read>m", "w1"), probe("w1/heard>m", "w1"));
    let mut telling = heard.clone();
    telling.ask.scaffolds.push(giving("w1/read>m", Share::All));
    let next = |probes: &[Probe]| brain.next(probes, &[], &review(), START, 1).ask;
    assert_eq!(next(&[read.clone(), heard]), [0, 1]);
    assert_eq!(next(&[read, telling]).len(), 1);
}

#[test]
fn moving_a_deadline_away_restores_the_choice_and_never_changes_a_chance() {
    let brain = studied(12).brain();
    let probes: Vec<Probe> = (0..60)
        .map(|word| probe(&format!("w{word}/read>m"), &format!("w{word}")))
        .collect();
    let now = START + 14 * DAY;
    let goal = |by: Option<i64>| {
        vec![Goal {
            name: "test".into(),
            links: (0..60)
                .map(|word| link(&format!("w{word}/read>m")))
                .collect(),
            by,
        }]
    };
    let chances = || (0..60).map(|word| brain.chance(&link(&format!("w{word}/read>m")), now));
    let believed: Vec<_> = chances().collect();
    let calm = brain.next(&probes, &goal(None), &review(), now, 7);
    let rushed = brain.next(&probes, &goal(Some(now + 2 * DAY)), &review(), now, 7);
    assert_ne!(
        calm.options, rushed.options,
        "a deadline changes what is worth asking"
    );
    assert_eq!(calm, brain.next(&probes, &goal(None), &review(), now, 7));
    assert!(chances().eq(believed));
}

#[test]
fn chance_decides_only_between_equals_and_can_be_repeated() {
    let brain = Device::default().brain();
    let twins = [
        probe("w0/read>m", "w0"),
        probe("x/new>m", "x"),
        probe("y/new>m", "y"),
    ];
    let next = |seed| brain.next(&twins, &[], &review(), START, seed);
    assert_eq!(next(5), next(5));
    let taken: std::collections::BTreeSet<String> = (0..20).map(|seed| next(seed).took).collect();
    assert_eq!(
        taken.len(),
        2,
        "only the two that cannot be told apart: {taken:?}"
    );
    let total: f64 = next(5).options.iter().map(|option| option.chance).sum();
    assert!((total - 1.0).abs() < 1e-9);
}

#[test]
fn a_mix_up_is_found_and_named_as_the_cause() {
    let mut device = studied(12);
    let choose = |right: &str, wrong: &str| {
        json!({"chose": {"options": [
            {"shown": {"ch": "t", "v": "1"}, "link": right},
            {"shown": {"ch": "t", "v": "2"}, "link": wrong},
            {"shown": {"ch": "t", "v": "3"}, "link": "w40/read>m"},
            {"shown": {"ch": "t", "v": "4"}, "link": "w41/read>m"}], "chosen": 2}})
    };
    assert!(device.brain().mix_ups().iter().all(|mix| mix.chance < 0.5));
    for turn in 0..10 {
        let (one, other) = if turn % 2 == 0 { (1, 2) } else { (2, 1) };
        let (one, other) = (format!("w{one}/read>m"), format!("w{other}/read>m"));
        let part = json!([{"need": one, "got": "wrong", "judge": "check"}]);
        let resp = Some(choose(&one, &other));
        device.full(START + (13 + turn) * DAY, part, json!([]), resp);
    }
    let brain = device.brain();
    let first = &brain.mix_ups()[0];
    assert_eq!(
        (&first.one, &first.other),
        (&link("w1/read>m"), &link("w2/read>m"))
    );
    assert!(first.chance > 0.5);
    let leech = &brain.leeches()[0];
    assert!(
        matches!(&leech.reason, LeechReason::MixUp { .. }),
        "{leech:?}"
    );
}

#[test]
fn a_typed_mix_up_is_recognised_even_if_its_meaning_arrives_later() {
    let mut device = Device::default();
    for turn in 0..3 {
        let part = json!([{"need": "w1/found>m", "got": "wrong", "judge": "check"}]);
        let resp = Some(json!({"made": [{"ch": "t", "v": "two"}]}));
        device.full(START + turn * DAY, part, json!([]), resp);
    }
    let mut brain = device.brain();
    assert!(brain.mix_ups().is_empty());
    let def = json!({"k": "def/1", "pkg": "p", "rel": "1", "link": "w2/found", "type": "found",
        "ends": {"m": {"dot": "two", "shown": [{"ch": "t", "v": "two"}]},
                 "n": {"dot": "w2", "shown": [{"ch": "s", "v": "two"}]}}});
    brain.take(&Record {
        id: EventId::of("def", &["w2"]),
        event: Event::parse(&def.to_string()).expect("a definition"),
    });
    assert_eq!(brain.mix_ups()[0].other, link("w2/found>m"));
}

#[test]
fn the_learners_own_word_counts_at_once_and_can_be_taken_back() {
    let mut device = Device::default();
    let name = link("w9/heard>m");
    let nothing = device.brain().chance(&name, START + DAY);
    device.say(START, json!({"known": "w9/heard>m"}));
    let said = device.brain().chance(&name, START + DAY);
    assert!(said.manages > nothing.manages);
    device.say(START + 1, json!({"withdraw": "w9/heard>m"}));
    assert!(device.brain().chance(&name, START + DAY).why.answers < 1e-9);
}

#[test]
fn a_warned_confusion_needs_less_proof() {
    let mut warned = map();
    warned.confusions.push(Confusion {
        one: link("w2/found>m"),
        other: link("w1/found>m"),
        kind: "alike".into(),
        confuses: Some(0.3),
    });
    let mut device = Device::default();
    let part = json!([{"need": "w1/found>m", "got": "wrong", "judge": "check"}]);
    let resp = json!({"chose": {"options": [
        {"shown": {"ch": "t", "v": "1"}, "link": "w1/found>m"},
        {"shown": {"ch": "t", "v": "2"}, "link": "w2/found>m"}], "chosen": 2}});
    device.full(START, part, json!([]), Some(resp));
    let chance = |map: &Map| {
        let mut brain = Brain::new(map);
        brain.take_all(&device.records);
        brain.mix_ups()[0].chance
    };
    assert!(chance(&warned) > 5.0 * chance(&map()));
}

#[test]
fn a_need_can_be_nested() {
    let need = json!({"any": ["w1/read>m", {"all": ["w1/heard>m", "w1/found>m"]}]});
    let need: Need = serde_json::from_value(need).expect("a need");
    let brain = Device::default().brain();
    let one = brain.right(&ask("w1/read>m"), START);
    let any = brain.right(
        &Ask {
            need,
            ..ask("w1/read>m")
        },
        START,
    );
    assert!(any > one && any < 1.0);
}

#[test]
fn parts_worked_out_together_leave_memory_alone_too() {
    let mut device = studied(3);
    let before = device.brain();
    let at = START + 4 * DAY;
    let part = json!({"need": {"all": ["w18/heard>m", "w19/heard>m"]}, "got": "right",
        "judge": "check", "how": {"way": "worked_out", "by": "learner"}});
    device.part(at, part);
    let after = device.brain();
    for name in ["w18/heard>m", "w19/heard>m", "w17/heard>m"] {
        let chance = |brain: &Brain| brain.chance(&link(name), at + DAY);
        assert!(chance(&after).manages <= chance(&before).manages, "{name}");
        assert!(chance(&after).why.answers < 1e-9);
    }
}

#[test]
fn an_alternative_that_was_given_away_proves_none_of_the_others() {
    let mut device = Device::default();
    let need = json!({"any": ["w1/read>m", "w1/heard>m", "w1/found>m"]});
    let gives = json!([{"ms": 0, "scaffold": {"kind": {"package": "hint"}, "gives": {"w1/read>m": "all"}}}]);
    let part = json!([{"need": need, "got": "right", "judge": "check"}]);
    device.full(START, part, gives, None);
    let brain = device.brain();
    for name in ["w1/read>m", "w1/heard>m", "w1/found>m"] {
        let answers = brain.chance(&link(name), START + DAY).why.answers;
        assert!(answers < 1e-9, "{name}");
    }
}

#[test]
fn a_fitting_part_comes_along_even_if_only_the_other_one_is_wanted() {
    let brain = Device::default().brain();
    let probes = [
        probe("w1/read>m", "w1"),
        probe("w1/heard>m", "w1"),
        probe("w1/read>m", "w1"),
    ];
    let goal = Goal {
        name: "read".into(),
        links: vec![link("w1/read>m")],
        by: None,
    };
    let choice = brain.next(&probes, &[goal], &review(), START, 1);
    assert_eq!(choice.ask.len(), 2, "the same link is not asked twice");
    assert!(choice.ask.contains(&1));
}

#[test]
fn an_undone_answer_changes_no_choice_in_any_order() {
    let mut device = Device::default();
    let gone = device.answer(START, &json!("x/new>m"), "right");
    device.change(START + 1, &gone, json!("undo"));
    let goal = [Goal {
        name: "new".into(),
        links: vec![link("x/new>m")],
        by: None,
    }];
    let next = |records: Vec<&Record>| {
        let mut brain = Brain::new(&Map::default());
        records.into_iter().for_each(|record| brain.take(record));
        brain.next(&[probe("x/new>m", "x")], &goal, &review(), START + DAY, 1)
    };
    let forwards = next(device.records.iter().collect());
    assert_eq!(forwards, next(device.records.iter().rev().collect()));
    assert_eq!(forwards, next(Vec::new()));
    assert_eq!(forwards.ask, [0]);
}

#[test]
fn taking_back_ones_own_word_leaves_the_checked_answers() {
    let mut device = Device::default();
    device.answer(START, &json!("w1/read>m"), "right");
    device.answer(START + 1, &json!("w2/read>m"), "right");
    let checked = device.brain();
    device.say(START + DAY, json!({"known": "w1/read>m"}));
    assert_ne!(
        device.brain().chance(&link("w1/read>m"), START + 9 * DAY),
        checked.chance(&link("w1/read>m"), START + 9 * DAY)
    );
    device.say(START + 2 * DAY, json!({"withdraw": "w1/read>m"}));
    let mut backwards = Brain::new(&map());
    device
        .records
        .iter()
        .rev()
        .for_each(|record| backwards.take(record));
    for brain in [device.brain(), backwards] {
        for name in ["w1/read>m", "w2/read>m"] {
            let chance = |brain: &Brain| brain.chance(&link(name), START + 9 * DAY);
            assert_eq!(chance(&brain), chance(&checked));
        }
    }
}

#[test]
fn the_time_of_a_corrected_slip_says_nothing_about_speed() {
    let after = |ms: u32| {
        let mut device = Device::default();
        let timed = |word: usize, ms: u32| {
            json!({"k": "answer/1", "environment": "review", "rel": {"p": "1"}, "task": "q",
                "cue": [{"ch": "t", "v": "cue"}], "scaffolds": [], "ms": {"answered": ms},
                "parts": [{"need": format!("w{word}/read>m"), "got": "wrong", "judge": "self"}]})
        };
        for word in 0..5 {
            device.save(
                START + word * 60_000,
                timed(usize::try_from(word).expect("small"), 3_000),
            );
        }
        let slip = device.save(START + DAY, timed(6, ms));
        let fixed = json!({"replace": {"rel": {"p": "1"}, "parts": [
            {"was": 1, "need": "w6/read>m", "got": "right", "judge": "self"}]}});
        device.change(START + DAY + 1, &slip, fixed);
        device.save(START + 2 * DAY, timed(7, 2_000));
        let brain = device.brain();
        ["w6/read>m", "w7/read>m"].map(|name| brain.chance(&link(name), START + 9 * DAY))
    };
    assert_eq!(after(200), after(3_000));
}

#[test]
fn a_huge_statement_about_mix_ups_stays_small() {
    let mut device = Device::default();
    let side = |name: &str| {
        (0..1_500)
            .map(|at| format!("{name}{at}>m"))
            .collect::<Vec<_>>()
    };
    device.say(
        START,
        json!({"mixed": {"on": side("a"), "with": side("b")}}),
    );
    let named = device.brain().mix_ups().len();
    assert!(named > 0 && named <= 1_500, "{named}");
}

#[test]
fn a_hint_between_two_parts_counts_for_the_later_one() {
    let mut device = Device::default();
    let any = json!({"any": ["w1/read>m", "w1/heard>m", "w1/found>m"]});
    let parts = json!([
        {"need": "w1/read>m", "got": "right", "judge": "check", "ms": 1_000},
        {"need": any, "got": "right", "judge": "check", "ms": 5_000}]);
    let hint = json!([{"ms": 3_000, "scaffold": {"kind": {"package": "hint"}, "gives": {"w1/read>m": "all"}}}]);
    device.full(START, parts, hint, None);
    let brain = device.brain();
    let answers = |name: &str| brain.chance(&link(name), START + DAY).why.answers;
    assert!(
        answers("w1/read>m") > 0.9,
        "it was answered before the hint"
    );
    assert!(answers("w1/heard>m") < 1e-9 && answers("w1/found>m") < 1e-9);
}

#[test]
fn working_something_out_raises_no_memory_at_any_time() {
    let mut device = studied(12);
    let at = START + 13 * DAY;
    for turn in 0..4 {
        device.answer(START + (8 + turn) * DAY, &json!("w29/read>m"), "wrong");
    }
    device.answer(at, &json!("w31/read>m"), "right");
    let before = device.brain();
    for turn in 1..6 {
        let part = json!({"need": "w30/read>m", "got": "right", "judge": "check",
            "how": {"way": "worked_out", "by": "learner"}});
        device.part(at + turn * 60_000, part);
    }
    let after = device.brain();
    for days in [1, 5, 40, 400, 3_000] {
        for name in [
            "w1/read>m",
            "w29/read>m",
            "w30/read>m",
            "w31/read>m",
            "w50/read>m",
            "w1/heard>m",
        ] {
            let remembers = |brain: &Brain| brain.chance(&link(name), at + days * DAY).manages;
            let (was, is) = (remembers(&before), remembers(&after));
            assert!(is <= was, "{name} after {days} days: {was} to {is}");
        }
    }
}

#[test]
fn a_part_that_comes_along_costs_its_minutes() {
    let brain = Device::default().brain();
    let goal = [Goal {
        name: "read".into(),
        links: vec![link("w1/read>m")],
        by: None,
    }];
    let value = |minutes: f64| {
        let mut along = probe("w1/heard>m", "w1");
        along.minutes = minutes;
        let choice = brain.next(
            &[probe("w1/read>m", "w1"), along],
            &goal,
            &review(),
            START,
            1,
        );
        (choice.ask.len(), choice.options[0].value)
    };
    let (short, long) = (value(0.1), value(0.3));
    assert_eq!((short.0, long.0), (2, 2));
    assert!((short.1 - long.1 - 0.2).abs() < 1e-9);
}

#[test]
fn a_part_comes_along_at_any_price_only_where_nothing_is_interrupted() {
    let mut device = Device::default();
    for day in 0..40 {
        device.met(START + day * DAY, &["w1"; 40]);
    }
    let brain = device.brain();
    let goal = [Goal {
        name: "read".into(),
        links: vec![link("w1/read>m")],
        by: None,
    }];
    let mut along = probe("w1/heard>m", "w1");
    along.minutes = 2_000.0;
    let probes = [probe("w1/read>m", "w1"), along];
    let asked = |interruption: f64| {
        let moment = Moment {
            environment: Environment::Reader,
            interruption,
        };
        let now = START + 40 * DAY;
        brain.next(&probes, &goal, &moment, now, 1).ask
    };
    assert_eq!((asked(0.0), asked(0.01)), (vec![0, 1], vec![0]));
}

/// Every word can be read and is one probe.
fn readings() -> Vec<Probe> {
    let each = (0..60).map(|word| probe(&format!("w{word}/read>m"), &format!("w{word}")));
    each.collect()
}

#[test]
fn review_goes_on_while_anything_helps_and_then_ends() {
    let mut device = studied(12);
    let mut brain = device.brain();
    let probes = readings();
    let mut now = START + 13 * DAY;
    let (mut asked, mut not_worth_its_minutes) = (0, 0);
    loop {
        let choice = brain.next(&probes, &[], &review(), now, asked);
        let Some(&at) = choice.ask.first() else {
            assert_eq!(choice.took, NOTHING);
            break;
        };
        not_worth_its_minutes += usize::from(choice.options[0].value <= 0.0);
        device.answer(now, &json!(format!("w{at}/read>m")), "right");
        brain.take(device.records.last().expect("an answer"));
        now += 12_000;
        asked += 1;
        assert!(asked < 600, "it never ends");
    }
    println!("asked {asked}, {not_worth_its_minutes} of them not worth their minutes");
    assert!(not_worth_its_minutes > 0);
    let film = Moment {
        environment: Environment::Watch,
        interruption: 0.5,
    };
    let start = START + 13 * DAY;
    let before = studied(12).brain();
    assert!(before.next(&probes, &[], &film, start, 1).ask.is_empty());
}

#[test]
fn what_was_met_is_needed_and_without_any_evidence_equal_words_are_equal() {
    let twins = [probe("w0/read>m", "w0"), probe("w1/read>m", "w1")];
    let mut map = map();
    for ability in map.links.values_mut() {
        ability.rank = None;
    }
    map.inferences.clear();
    let next = |map: &Map, records: &[Record]| {
        let mut brain = Brain::new(map);
        brain.take_all(records);
        brain.next(&twins, &[], &review(), START + 9 * DAY, 1)
    };
    let nothing_known = next(&map, &[]);
    assert_eq!(
        nothing_known.options[0].value,
        nothing_known.options[1].value
    );
    assert!(nothing_known.draw);

    let met = |word: &str| {
        let mut device = Device::default();
        device.met(START, &[word, "w9", word]);
        device.records
    };
    assert_eq!(next(&map, &met("w0")).ask, [0]);
    assert_eq!(next(&map, &met("w1")).ask, [1]);

    for (word, frequency) in [("w0/read>m", 0.001), ("w1/read>m", 0.0001)] {
        let ability = map.links.get_mut(&link(word)).expect("a word");
        ability.frequency = Some(frequency);
    }
    assert_eq!(
        next(&map, &[]).ask,
        [0],
        "the package says it is more common"
    );
    let mut own = Device::default();
    own.met(START, &["w1", "w9"]);
    assert_eq!(next(&map, &own.records).ask, [0], "once says little");
    for day in 1..9 {
        own.met(START + day * DAY, &["w1"; 200]);
    }
    assert_eq!(next(&map, &own.records).ask, [1], "often says more");
}

#[test]
fn a_goal_needs_each_of_its_links_on_the_day_and_what_is_met_until_then() {
    let mut map = map();
    map.inferences.clear();
    for ability in map.links.values_mut() {
        ability.rank = None;
    }
    let mut device = Device::default();
    for day in 0..40 {
        device.met(START + day * DAY, &["w0"]);
    }
    let mut brain = Brain::new(&map);
    brain.take_all(&device.records);
    let now = START + 40 * DAY;
    let names = ["w0/read>m", "w1/read>m"];
    let often_to_never = |goals: &[Goal]| {
        let saves = |name: &str| {
            let probe = probe(name, name.split('/').next().expect("a name"));
            let choice = brain.next(std::slice::from_ref(&probe), goals, &review(), now, 1);
            choice.options[0].value + probe.minutes
        };
        saves(names[0]) / saves(names[1])
    };
    let goal = |by: Option<i64>| Goal {
        name: "test".into(),
        links: names.map(link).to_vec(),
        by,
    };
    let is = |found: f64, expected: f64| (found - expected).abs() < 1e-6;
    assert!(is(often_to_never(&[]), 41.0));
    assert!(is(often_to_never(&[goal(None)]), 42.0 / 2.0));
    let soon = goal(Some(now + 4 * DAY));
    assert!(is(often_to_never(&[soon]), (1.0 + 4.1) / (1.0 + 0.1)));
}

#[test]
fn meetings_give_the_same_choice_in_any_order_and_can_be_undone() {
    let mut device = studied(3);
    let at = START + 4 * DAY;
    device.met(at, &["w3", "w4", "w3"]);
    let gone = device.met(at + 1, &["w5"; 9]);
    device.change(at + 2, &gone, json!("undo"));
    let unsure = device.save(
        at + 3,
        json!({"k": "meeting/1", "environment": "reader", "from": {"id": "book", "revision": "1"}, "rel": {"p": "1"},
            "occ": [{"cand": [["w6"], ["w7"]], "places": [[0, 3]]}], "scaffolds": [], "acts": []}),
    );
    device.change(at + 4, &unsure, json!({"choose": {"entry": 0, "on": [0]}}));
    device.change(at + 5, &unsure, json!({"choose": {"entry": 0, "on": [1]}}));
    let probes = readings();
    let next = |records: &mut dyn Iterator<Item = &Record>| {
        let mut brain = Brain::new(&map());
        records.for_each(|record| brain.take(record));
        brain.next(&probes, &[], &review(), at + DAY, 1)
    };
    let forwards = next(&mut device.records.iter());
    assert_eq!(forwards, next(&mut device.records.iter().rev()));
    let (even, odd): (Vec<_>, Vec<_>) = device.records.iter().partition(|r| r.id.as_str() < "8");
    assert_eq!(
        forwards,
        next(&mut odd.into_iter().chain(even).chain(&device.records))
    );

    let mut only = studied(3);
    only.met(at, &["w3", "w4", "w3"]);
    only.met(at + 3, &["w7"]);
    assert_eq!(forwards, next(&mut only.records.iter()));
}

#[test]
fn more_help_and_other_names_spoil_a_question_too() {
    let mut map = map();
    map.renamed.push((link("w1/read>m"), link("old/read>m")));
    let brain = Brain::new(&map);
    let asked = |given: &str, share: Share| {
        let mut read = probe("w1/read>m", "w1");
        read.ask.scaffolds.push(giving("w1/read>m", Share::Part));
        let mut heard = probe("w1/heard>m", "w1");
        heard.ask.scaffolds.push(giving(given, share));
        brain
            .next(&[read, heard], &[], &review(), START, 1)
            .ask
            .len()
    };
    assert_eq!(
        asked("w1/read>m", Share::Part),
        2,
        "nothing more is given away"
    );
    assert_eq!(asked("w1/read>m", Share::All), 1);
    assert_eq!(asked("old/read>m", Share::All), 1);
}

#[test]
fn an_undone_answer_changes_no_mix_up_in_any_order() {
    let mut device = Device::default();
    let gone = device.answer(START, &json!("y/new>m"), "right");
    device.change(START + 1, &gone, json!("undo"));
    let def = json!({"k": "def/1", "pkg": "p", "rel": "1", "link": "y/new", "type": "new",
        "ends": {"m": {"dot": "y", "shown": [{"ch": "t", "v": "other"}]},
                 "n": {"dot": "z", "shown": [{"ch": "t", "v": "end"}]}}});
    let def = Record {
        id: EventId::of("test", &["def"]),
        event: Event::parse(&def.to_string()).expect("a definition"),
    };
    for turn in 0..4 {
        let part = json!([{"need": "x/new>m", "got": "wrong", "judge": "check"}]);
        let made = json!({"made": [{"ch": "t", "v": "other"}]});
        device.full(START + (turn + 1) * DAY, part, json!([]), Some(made));
    }
    let named = |records: Vec<&Record>| {
        let mut brain = Brain::new(&Map::default());
        records.into_iter().for_each(|record| brain.take(record));
        brain.take(&def);
        brain.mix_ups()
    };
    let forwards = named(device.records.iter().collect());
    assert_eq!(forwards.len(), 1);
    assert_eq!(forwards, named(device.records.iter().rev().collect()));
}

#[test]
fn a_deeply_nested_need_is_read_quickly() {
    let nested = |depth: usize| {
        (0..depth).fold(
            json!("w1/read>m"),
            |need, at| json!({"any": [need, format!("w{}/heard>m", at + 1)]}),
        )
    };
    let mut device = Device::default();
    let depth = std::env::var("NESTED").map_or(31, |depth| depth.parse().expect("a number"));
    device.answer(START, &nested(depth), "right");
    let start = std::time::Instant::now();
    assert!(
        device
            .brain()
            .chance(&link("w1/read>m"), START + DAY)
            .why
            .answers
            > 0.0
    );
    println!("nested {depth}: {:?}", start.elapsed());
}

#[test]
fn working_something_out_raises_no_memory_of_a_weak_kind() {
    let mut map = Map::default();
    for (name, kind) in [
        ("a/weak>m", "weak"),
        ("b/strong>m", "strong"),
        ("c/weak>m", "weak"),
    ] {
        let ability = AbilityFacts {
            kind: kind.into(),
            about: Dot::parse(name.split('/').next().expect("a name")).expect("a dot"),
            rank: None,
            frequency: None,
        };
        map.links.insert(link(name), ability);
    }
    map.inferences.push(Inference {
        to: link("a/weak>m"),
        from: vec![link("b/strong>m")],
        kind: "part".into(),
        helps: Some(0.4),
    });
    let mut device = Device::default();
    device.answer(START, &json!("b/strong>m"), "right");
    device.answer(START, &json!("c/weak>m"), "wrong");
    let part = json!({"need": "a/weak>m", "got": "right", "judge": "check",
        "how": {"way": "worked_out", "by": "learner"}});
    device.part(START, part);
    let (last, before) = device.records.split_last().expect("three answers");
    let mut brain = Brain::new(&map);
    brain.take_all(before);
    let remembers = |brain: &Brain| brain.chance(&link("a/weak>m"), START).manages;
    let was = remembers(&brain);
    brain.take(last);
    assert!(
        was < 0.5 && remembers(&brain) <= was,
        "{was} to {}",
        remembers(&brain)
    );
}

const MINUTE: i64 = 60_000;
/// Somebody who sees the answer and rates themselves needs about this long for a question.
const PACE: i64 = 5_000;

/// Reviews the first words of `readings` as the learner's own judge.
struct Sitting {
    device: Device,
    brain: Brain,
    probes: Vec<Probe>,
    now: i64,
}

impl Sitting {
    /// `past`: whether each of six answers half a year ago was right, for each word that has any.
    fn new(words: usize, past: &[[bool; 6]]) -> Self {
        let now = START + 243 * DAY;
        let mut sitting = Self {
            device: Device::default(),
            brain: Brain::new(&map()),
            probes: readings().into_iter().take(words).collect(),
            now,
        };
        for (turn, ago) in [243, 242, 239, 231, 214, 183].into_iter().enumerate() {
            for (word, right) in past.iter().enumerate() {
                sitting.now = now - ago * DAY + word as i64 * PACE;
                for kind in ["heard", "found", "read"] {
                    sitting.save(word, kind, right[turn]);
                }
            }
        }
        sitting.now = now;
        sitting
    }

    fn answer(&mut self, word: usize, right: bool) {
        self.save(word, "read", right);
        self.now += PACE;
    }

    fn save(&mut self, word: usize, kind: &str, right: bool) {
        let got = if right { "right" } else { "wrong" };
        let need = format!("w{word}/{kind}>m");
        self.device
            .part(self.now, json!({"need": need, "got": got, "judge": "self"}));
        self.brain
            .take(self.device.records.last().expect("an answer"));
    }

    fn next(&self) -> Option<usize> {
        let seed = self.device.count;
        let choice = self
            .brain
            .next(&self.probes, &[], &review(), self.now, seed);
        choice.ask.first().copied()
    }

    /// Goes on until nothing helps. `right` says how a word is answered the first, second ... time.
    fn until_the_end(&mut self, right: impl Fn(usize, usize) -> bool) -> Vec<(usize, bool)> {
        let mut asked: Vec<(usize, bool)> = Vec::new();
        while let Some(word) = self.next() {
            let times = asked.iter().filter(|(of, _)| *of == word).count();
            let right = right(word, times);
            self.answer(word, right);
            asked.push((word, right));
            assert!(asked.len() < 200, "it never ends: {asked:?}");
        }
        asked
    }
}

fn different(asked: &[(usize, bool)]) -> usize {
    let words: std::collections::BTreeSet<_> = asked.iter().map(|(word, _)| word).collect();
    words.len()
}

#[test]
fn what_was_just_answered_is_not_asked_again_within_minutes() {
    let (strong, weak) = ([true; 6], [false, true, false, true, false, true]);
    let past = [strong, strong, strong, strong, weak, weak, weak, weak];
    let new = |word: usize, times: usize| match word {
        0..4 => true,
        4..8 => times % 2 == 1,
        _ => times >= 2,
    };
    for (past, right) in [
        (&past[..], &new as &dyn Fn(usize, usize) -> bool),
        (&[], &|word, times| times > word % 3),
    ] {
        let mut sitting = Sitting::new(13, past);
        let asked = sitting.until_the_end(right);
        assert_eq!(different(&asked[..13]), 13, "each once before any twice");
        for (at, (word, _)) in asked.iter().enumerate() {
            let again = asked[at + 1..].iter().position(|(of, _)| of == word);
            let is_soon = again.is_some_and(|after| (after as i64 + 1) * PACE < 2 * MINUTE);
            assert!(!is_soon, "{word} at {at}: {asked:?}");
        }
        // What was missed fades first, so it comes back before what was right.
        sitting.now += DAY;
        let word = sitting.next().expect("a missed word helps again");
        let last = asked.iter().rev().find(|(of, _)| *of == word);
        assert_eq!(last, Some(&(word, false)), "{asked:?}");
    }
}

#[test]
fn review_does_not_end_before_every_word_of_half_a_year_ago_was_asked() {
    let (strong, weak) = ([true; 6], [false, true, false, true, false, true]);
    let past = [strong, strong, strong, strong, weak, weak, weak, weak];
    // Not all right: that would tell the brain that the half year cost nothing.
    let ways: [&dyn Fn(usize) -> bool; 4] = [
        &|_| false,
        &|word| word < 4,
        &|word| word % 2 == 0,
        &|word| word >= 4,
    ];
    for (way, right) in ways.into_iter().enumerate() {
        let mut sitting = Sitting::new(13, &past);
        let asked = sitting.until_the_end(|word, _| right(word));
        assert_eq!(different(&asked), 13, "way {way}: {asked:?}");
    }
    // Another device asked the same five at the same time, so they were answered twice.
    let mut sitting = Sitting::new(13, &past);
    let both = [(1, true), (0, true), (9, false), (10, false), (6, false)];
    let first = [(7, false), (11, false), (12, false), (8, false)];
    for (word, right) in both.into_iter().chain(both).chain(first) {
        sitting.answer(word, right);
    }
    let asked = sitting.until_the_end(|word, _| word < 4);
    let left = [2, 3, 4, 5].map(|word| asked.iter().any(|(of, _)| *of == word));
    assert_eq!(left, [true; 4], "{asked:?}");
}

#[test]
fn sixty_known_words_are_asked_once_each_and_then_nothing() {
    let mut sitting = Sitting::new(60, &[[true; 6]; 60]);
    let asked = sitting.until_the_end(|_, _| true);
    assert_eq!((asked.len(), different(&asked)), (60, 60));
}

#[test]
fn a_single_card_rests_after_its_answer_and_comes_back_when_that_helps() {
    let after = |right: bool, wait: i64| {
        let mut sitting = Sitting::new(1, &[]);
        assert_eq!(sitting.next(), Some(0));
        sitting.answer(0, right);
        sitting.now += wait;
        sitting.next().is_some()
    };
    for right in [false, true] {
        assert!(!after(right, 0), "the answer was shown just now");
        assert!(!after(right, MINUTE));
        assert!(after(right, 3 * DAY));
    }
    assert!(after(false, 6 * 60 * MINUTE), "a missed one the same day");
}
