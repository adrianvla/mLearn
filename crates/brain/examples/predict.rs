//! Reads a history as JSON lines and writes one forecast for every judged part of every
//! answer, each made from the events before it.
//!
//! `cargo run --release -p mlearn-brain --example predict -- map.json < history.jsonl`
//!
//! A line is `{"id": "<32 hex digits>", "event": {...}}`, the event as the history stores it.
//! `map.json` is a `Map`; without it, links have no kinds and lead nowhere.
use mlearn_brain::{Ask, Brain, Map};
use mlearn_core::history::{Event, EventId, Record};
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use std::io::{BufRead, Write};
use std::process::ExitCode;

#[derive(Deserialize)]
struct Line<'a> {
    id: EventId,
    #[serde(borrow)]
    event: &'a RawValue,
}

fn record(line: &str) -> Result<Record, String> {
    let line: Line<'_> = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let event = Event::parse(line.event.get()).map_err(|error| error.to_string())?;
    Ok(Record { id: line.id, event })
}

fn map(path: Option<String>) -> Result<Map, String> {
    let Some(path) = path else {
        return Ok(Map::default());
    };
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))
}

fn run() -> Result<(), String> {
    let mut brain = Brain::new(&map(std::env::args().nth(1))?);
    let mut records = Vec::new();
    for (at, line) in std::io::stdin().lock().lines().enumerate() {
        let line = line.map_err(|error| error.to_string())?;
        if !line.trim().is_empty() {
            let record = record(&line).map_err(|error| format!("line {}: {error}", at + 1))?;
            records.push(record);
        }
    }
    records.sort_by_cached_key(|record| (record.event.moment(|_| true), record.id.clone()));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for record in &records {
        if let Event::Answer(answer) = &record.event {
            let at = record.event.moment(|_| true);
            for (number, part) in answer.parts.iter().enumerate() {
                let ask = Ask::before(answer, part);
                let [curve, personal, linked] = brain.each(&ask, at);
                let line = json!({"id": record.id, "at": at, "part": number + 1,
                    "need": part.need, "got": part.got, "judge": part.judge,
                    "right": brain.right(&ask, at),
                    "curve": curve, "personal": personal, "linked": linked});
                writeln!(out, "{line}").map_err(|error| error.to_string())?;
            }
        }
        brain.take(record);
    }
    out.flush().map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
