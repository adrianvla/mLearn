//! What the log of failures may hold. It belongs to the process, so this is the only test in its file.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{Runtime, RuntimeExecutor};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
use zip::{ZipWriter, write::SimpleFileOptions};

/// Stands for anything that the learner read, wrote or answered.
const MARKER: &str = "Lakritzschnecke";

fn ask(runtime: &RuntimeExecutor, request: &Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

/// The log, once it has the line with this number.
fn log(root: &Path, number: &Value) -> String {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let text = fs::read_to_string(root.join("failures.log")).unwrap_or_default();
        let is_there = |line: &str| line.split(' ').nth(1) == Some(number.to_string().as_str());
        if text.lines().any(is_there) {
            return text;
        }
        assert!(Instant::now() < until, "no line {number}: {text}");
        std::thread::yield_now();
    }
}

#[test]
fn a_failing_import_leaves_nothing_of_the_learner_in_the_log() {
    let profile = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let runtime = Runtime::open(profile.path(), CodePolicy::MobileBundled, None, Vec::new());
    let runtime = RuntimeExecutor::new(runtime.unwrap());

    let broken = work.path().join(format!("{MARKER} my words.apkg"));
    let mut file = ZipWriter::new(fs::File::create(&broken).unwrap());
    for name in ["collection.anki2", "media"] {
        file.start_file(name, SimpleFileOptions::default()).unwrap();
        file.write_all(format!("{{\"{MARKER}\": 1}}").as_bytes())
            .unwrap();
    }
    file.finish().unwrap();

    let mut last = Value::Null;
    for command in [
        json!({"action": "inspect", "path": broken}),
        json!({"action": "inspect", "path": format!("{}/{MARKER}/gone.apkg", work.path().display())}),
        json!({"action": "import_rows", "source": MARKER, "offset": 0}),
        json!({"action": "import_rows", "source": "x", "offset": MARKER}),
        json!({"action": MARKER}),
    ] {
        let reply = ask(&runtime, &json!({"type": "exchange", "command": command}));
        assert_eq!(reply["type"], "error", "{reply}");
        assert!(!reply.to_string().contains(MARKER), "{reply}");
        if let Some(number) = reply["failure"].get("number") {
            last = number.clone();
        }
    }
    let text = log(profile.path(), &last);
    assert!(text.contains(" declined "), "{text}");
    assert!(!text.contains(MARKER), "{text}");

    // What a library outside Rust says is kept the same way, and only its number comes back.
    let sentence =
        format!("NotAllowedError: play() failed for \"{MARKER}\" in /films/{MARKER}.mp4");
    let kept = ask(
        &runtime,
        &json!({"type": "keep_failure", "sentence": sentence}),
    );
    assert_eq!(kept["failure"]["kind"], "bug", "{kept}");
    let text = log(profile.path(), &kept["failure"]["number"]);
    assert!(text.contains(" client NotAllowedError"), "{text}");
    assert!(!text.contains(MARKER), "{text}");

    let saved = work.path().join("backup.zip");
    let made = ask(
        &runtime,
        &json!({"type": "backup", "command": {"kind": "create", "path": saved}}),
    );
    assert_eq!(made["type"], "backup", "{made}");
    let saved = zip::ZipArchive::new(fs::File::open(saved).unwrap()).unwrap();
    let mut names = saved.file_names().map(Result::unwrap);
    assert!(names.all(|name| !name.contains("failures")));
}
