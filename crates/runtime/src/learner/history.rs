//! The history as the brain needs it.
use super::is_fresh;
use crate::{
    exchange_write::now_ms,
    execution::{Failure, declined},
};
use mlearn_core::history::{Change, Event, Record, Releases};
use mlearn_storage::{OwnHistory, ProfileStore};

/// Fails once the app is closing.
pub(super) type GoOn<'a> = &'a dyn Fn() -> Result<(), Failure>;

/// The next events for a brain that is in use. One that has `room` for so many takes everything if it
/// is no more than that. Otherwise it gets what the learner did here, and the rest is only counted.
pub(super) fn next(store: &ProfileStore, from: i64, room: usize) -> Result<OwnHistory, Failure> {
    if room > 0 {
        let most = u32::try_from(room).unwrap_or(u32::MAX);
        let (end, records) = store.history_after(from, most).map_err(declined)?;
        let (last, _) = store.history_after(end, 1).map_err(declined)?;
        if last == end {
            return Ok(OwnHistory {
                end,
                records: records.into_iter().filter_map(needed).collect(),
                ..OwnHistory::default()
            });
        }
    }
    let mut all = OwnHistory {
        end: from,
        ..OwnHistory::default()
    };
    loop {
        let more = store.own_history_after(all.end, 4_096).map_err(declined)?;
        if more.end == all.end {
            return Ok(all);
        }
        all.end = more.end;
        all.records
            .extend(more.records.into_iter().filter_map(needed));
        all.definitions += more.definitions;
        all.others += more.others;
    }
}

/// What links mean, out of a part of the history.
pub(super) fn definitions(
    store: &ProfileStore,
    mut from: i64,
    until: i64,
    go_on: GoOn<'_>,
) -> Result<Vec<Record>, Failure> {
    let mut all = Vec::new();
    while from < until {
        go_on()?;
        let (to, records) = store.history_after(from, 4_096).map_err(declined)?;
        if to == from {
            break;
        }
        from = to;
        let is_definition = |record: &Record| matches!(record.event, Event::Def(_));
        all.extend(records.into_iter().filter(is_definition));
    }
    Ok(all)
}

/// The next events in the order they were saved, up to the newest.
pub(super) fn read(
    store: &ProfileStore,
    mut from: i64,
    go_on: GoOn<'_>,
) -> Result<(i64, Vec<Record>), Failure> {
    let mut all = Vec::new();
    loop {
        go_on()?;
        let (to, records) = store.history_after(from, 4_096).map_err(declined)?;
        if to == from {
            return Ok((from, all));
        }
        from = to;
        all.extend(records.into_iter().filter_map(needed));
    }
}

/// Leaves out what no estimate and no choice reads. The brain keeps a copy of every answer in
/// memory, and the rest of a long history is larger than what it reads.
fn needed(mut record: Record) -> Option<Record> {
    match &mut record.event {
        Event::Answer(answer) => {
            answer.rel = Releases::new();
            answer.cue = Vec::new();
            (answer.session, answer.item, answer.pick, answer.away) = (None, None, None, None);
            for part in &mut answer.parts {
                part.raw = None;
            }
        }
        Event::Say(say) => {
            say.rel = Releases::new();
            say.cue = Vec::new();
            say.scaffolds = Vec::new();
        }
        // What a solution showed long ago gives nothing away any more.
        Event::Meeting(met) if met.solution().is_some() && !is_fresh(met.stamp.t, now_ms()) => {
            return None;
        }
        Event::Meeting(met) => {
            met.rel = Releases::new();
            met.runs = Vec::new();
            met.acts = Vec::new();
            for entry in &mut met.occ {
                entry.places = Vec::new();
                entry.of = Vec::new();
                (entry.ch, entry.when) = (None, None);
            }
        }
        Event::Edit(edit) => {
            if let Change::Replace { rel, parts } = &mut edit.change {
                *rel = Releases::new();
                for part in parts {
                    part.raw = None;
                }
            }
        }
        Event::Def(_) => {}
        Event::Pick(_) | Event::Sync(_) => return None,
    }
    Some(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_brain::{AbilityFacts, Ask, Brain, Map, Moment, Probe};
    use mlearn_core::{
        Environment,
        history::{Dot, EventId, LinkEnd, LinkUse, Need},
    };
    use serde_json::{Value, json};

    const DAY: i64 = 86_400_000;
    const WORDS: usize = 12;

    fn link(word: usize) -> LinkEnd {
        LinkEnd::parse(&format!("x:{word}/sense>end")).unwrap()
    }

    /// Everything an event can carry, so that whatever the brain starts to read is in here.
    fn history() -> Vec<Record> {
        let mut found = Vec::new();
        let mut save = |name: String, event: Value| {
            let event =
                Event::parse(&event.to_string()).unwrap_or_else(|e| panic!("{e:?}: {event}"));
            let id = EventId::of("test", &[&name]);
            found.push(Record {
                id: id.clone(),
                event,
            });
            id
        };
        let shown = |text: String| json!({"ch": "text", "v": text});
        for word in 0..WORDS {
            let link = link(word).link;
            let end = |name: &str| json!({"dot": format!("x:{word}/{name}"), "shown": [shown(format!("{name} {word}"))]});
            save(
                format!("def {word}"),
                json!({"k": "def/1", "pkg": "x", "rel": "1", "link": link, "type": "sense",
                    "ends": {"end": end("end"), "cue": end("cue")}}),
            );
        }
        for at in 0..400 {
            let (word, other) = (at * 5 % WORDS, (at * 5 + 1) % WORDS);
            let stamp = |after: i64| json!({"by": "here", "c": at * 4 + 1 + after as usize, "t": at as i64 * DAY / 3 + after, "z": 60});
            let got = if at % 4 == 0 { "wrong" } else { "right" };
            let response = if at % 3 == 0 {
                json!({"made": [shown(format!("end {}", if got == "wrong" { other } else { word }))]})
            } else {
                let option = |word: usize| json!({"shown": shown(format!("end {word}")), "link": link(word)});
                json!({"chose": {"options": [option(word), option(other)], "chosen": if got == "wrong" { 2 } else { 1 }}})
            };
            let id = save(
                format!("answer {at}"),
                json!({"k": "answer/1", "environment": "review", "rel": {"x": "1"}, "origin": stamp(0),
                    "task": format!("task {}", at % 3), "session": "one", "cue": [shown(format!("cue {word}"))],
                    "scaffolds": [{"ms": 10, "scaffold": {"kind": {"package": "hint"}, "gives": {link(other).to_string(): "part"}}}],
                    "resp": response, "ms": {"answered": 1_500 + at * 37 % 9_000, "submitted": 12_000},
                    "away": [[200, 400]], "item": {"item": "card", "question": "one"},
                    "parts": [{"need": link(word), "got": got, "judge": if at % 2 == 0 { "check" } else { "self" },
                        "raw": {"easy": at % 5 == 0}}]}),
            );
            if at % 11 == 0 {
                save(
                    format!("correction {at}"),
                    json!({"k": "edit/1", "stamp": stamp(1), "of": id, "change": {"replace": {"rel": {"x": "1"},
                        "parts": [{"was": 1, "need": link(word), "got": "shaky", "judge": "self", "raw": {"easy": true}}]}}}),
                );
            }
            if at % 17 == 0 {
                save(
                    format!("mixed {at}"),
                    json!({"k": "say/1", "stamp": stamp(2), "environment": "review", "rel": {"x": "1"},
                        "cue": [shown("a word".into())], "scaffolds": [],
                        "said": {"mixed": {"on": [link(word)], "with": [link(other)]}}}),
                );
            }
            if at % 7 == 0 {
                save(
                    format!("met {at}"),
                    json!({"k": "meeting/1", "stamp": stamp(3), "environment": "watch", "rel": {"x": "1"},
                        "from": {"id": "film", "revision": "1"}, "runs": [{"source": [0, 900], "shown": [0, 900]}],
                        "occ": [{"dots": [format!("x:{word}")], "places": [[0, 4]], "ch": "text", "when": [0, 900]}],
                        "scaffolds": [{"ms": 5, "scaffold": {"kind": {"package": "gloss"}, "gives": {link(word).to_string(): "all"}}}],
                        "acts": [{"open": {"ms": 5, "entry": 0}}]}),
                );
            }
        }
        found
    }

    #[test]
    fn what_is_left_out_changes_no_chance_and_no_choice() {
        let ability = |word: usize| AbilityFacts {
            kind: "sense".into(),
            about: Dot::parse(&format!("x:{word}")).unwrap(),
            rank: None,
            frequency: Some(1.0 / (word + 2) as f64),
        };
        let map = Map {
            links: (0..WORDS).map(|word| (link(word), ability(word))).collect(),
            ..Map::default()
        };
        let probe = |word: usize| Probe {
            task: "task 0".into(),
            about: Dot::parse(&format!("x:{word}")).unwrap(),
            ask: Ask {
                need: Need::Link(LinkUse {
                    of: link(word),
                    number: None,
                }),
                scaffolds: Vec::new(),
                options: 0,
                lures: Vec::new(),
            },
            shows: Vec::new(),
            minutes: 0.1,
        };
        let probes: Vec<_> = (0..WORDS).map(probe).collect();
        let moment = Moment {
            environment: Environment::Review,
            interruption: 0.0,
        };
        let believes = |records: &[Record]| {
            let mut brain = Brain::new(&map);
            brain.take_all(records);
            let now = 140 * DAY;
            let chances: Vec<_> = (0..WORDS)
                .map(|word| brain.chance(&link(word), now))
                .collect();
            let choice = brain.next(&probes, &[], &moment, now, 1);
            format!(
                "{chances:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                brain.leeches(),
                brain.learning(),
                brain.mix_ups(),
                choice.options,
                choice.took,
                choice.guess
            )
        };
        let whole = history();
        let left: Vec<_> = whole.iter().cloned().filter_map(needed).collect();
        assert_ne!(left, whole);
        assert!(believes(&left) == believes(&whole));
    }
}
