//! Sends calls to a built package through the real host and prints each answer with its time.
//! Usage: calls MODULE fresh|persistent [NAME=bytes:PATH | NAME=table:PATH]... < calls.jsonl
//! Every input line is `{"call": "links", "input": {...}}`.
use mlearn_language_host::{
    AssetMap, CompiledPlugin, ExecutionPolicy, Resource, ResourceKind, Resources,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::BufRead, path::Path, time::Instant};

fn resource(text: &str) -> Result<(String, Resource), String> {
    let usage = || format!("Not NAME=bytes:PATH or NAME=table:PATH: {text}");
    let (name, rest) = text.split_once('=').ok_or_else(usage)?;
    let (kind, path) = rest.split_once(':').ok_or_else(usage)?;
    let kind = match kind {
        "bytes" => ResourceKind::BytesV1,
        "table" => ResourceKind::KeyValueSqliteV1,
        _ => return Err(usage()),
    };
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut file, &mut hash).map_err(|error| error.to_string())?;
    let size = usize::try_from(size).map_err(|error| error.to_string())?;
    let resource = Resource::open(
        Path::new(path),
        size,
        &format!("{:x}", hash.finalize()),
        kind,
    )?;
    Ok((name.into(), resource))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let code = std::fs::read(args.next().ok_or("Which module?")?).map_err(|e| e.to_string())?;
    let policy = match args.next().as_deref() {
        Some("fresh") => ExecutionPolicy::Fresh,
        Some("persistent") => ExecutionPolicy::PersistentV1,
        _ => return Err("fresh or persistent?".into()),
    };
    let resources = args
        .map(|text| resource(&text))
        .collect::<Result<Resources, _>>()?;
    let plugin =
        CompiledPlugin::with_verified_resources(&code, AssetMap::new(), resources, policy)?;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        let mut request: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
        let call = request["call"].as_str().ok_or("Which call?")?.to_owned();
        let started = Instant::now();
        let answer = plugin.invoke(&call, request["input"].take());
        let us = u64::try_from(started.elapsed().as_micros()).map_err(|error| error.to_string())?;
        let answer = match answer {
            Ok(value) => json!({"call": call, "us": us, "ok": value}),
            Err(error) => json!({"call": call, "us": us, "error": error.to_string()}),
        };
        println!("{answer}");
    }
    Ok(())
}
