//! How long Review needs from an answer to the next question, and from opening the app to the
//! first one, for a learner with many cards and a long history. Everything is invented; the cards
//! are real words of the English package.
//!
//! Each step is a process of its own, so that none is charged for the memory of another. They
//! need `npm run build:plugin`, and macOS for the memory:
//!   review_speed invent <folder> [answers] [cards]
//!   review_speed new <folder>              opens it as on a new device
//!   review_speed again <folder> [answers] [seconds]  opens it again and answers that often, each
//!                                          after so many seconds. Without `new` before it the
//!                                          words are still being read, and it says so
//!   review_speed end <folder>              everything was answered a moment ago, so Review ends
//!   review_speed quit <folder>             quits 0 to 10 seconds after opening
use mlearn_core::{history::*, *};
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPackage, Runtime, RuntimeExecutor, catalog::Manifest};
use mlearn_storage::ProfileStore;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

const ENGLISH: &str = "org.mlearn.english";
const DAY: i64 = 86_400_000;

fn english() -> BundledPackage {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let read = |path: &str| fs::read(artifacts.join(path)).unwrap();
    let manifests: Vec<Manifest> = serde_json::from_slice(&read("bundle.json")).unwrap();
    let manifest = manifests.into_iter().find(|m| m.id == ENGLISH).unwrap();
    let assets = manifest.assets.iter();
    BundledPackage {
        code: read(&manifest.code.path),
        assets: assets
            .map(|(key, artifact)| (key.clone(), read(&artifact.path).into()))
            .collect(),
        manifest,
    }
}

fn open(root: &Path) -> RuntimeExecutor {
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, vec![english()]);
    RuntimeExecutor::new(runtime.unwrap())
}

fn ask(app: &RuntimeExecutor, request: &Value) -> Value {
    serde_json::from_str(&app.execute(&request.to_string())).unwrap()
}

fn send(app: &RuntimeExecutor, request: &Value) -> Value {
    let reply = ask(app, request);
    assert_ne!(reply["type"], "error", "{request} -> {reply}");
    reply
}

/// What the system counts for this app, now and at most: the number a phone sets its limit by.
fn memory() -> String {
    let id = std::process::id().to_string();
    let found = std::process::Command::new("footprint").arg(id).output();
    let found = String::from_utf8(found.unwrap().stdout).unwrap();
    let mut lines = found.lines().map(str::trim);
    let mut line = |name: &str| {
        let value = lines.find_map(|line| line.split_once(name));
        value
            .unwrap()
            .1
            .split('(')
            .next()
            .unwrap()
            .trim()
            .to_owned()
    };
    let now = line("Footprint: ");
    format!("{now}, at most {}", line("phys_footprint_peak: "))
}

fn report(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).ceil() as usize];
    println!(
        "{what}: {} times, half under {:.1} ms, 99% under {:.1} ms, slowest {:.1} ms",
        times.len(),
        at(0.5),
        at(0.99),
        at(1.0)
    );
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap().as_millis() as i64
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % below
    }
}

/// Real words as cards, and answers about them over two years up to yesterday.
fn invent(root: &Path, answers: usize, cards: usize) {
    let app = open(root);
    let prepare = json!({"commandId": "list", "packageId": ENGLISH});
    let done = send(
        &app,
        &json!({"type": "prepare_collection", "command": prepare}),
    );
    assert_eq!(done["status"]["phase"], "succeeded", "{done}");
    drop(app);
    let profile = root.join("profile.sqlite3");
    let db = Connection::open(&profile).unwrap();
    let mut listed = db
        .prepare(
            "SELECT t.item_id,json_extract(t.document,'$.summary.title'),c.link,a.kind,
                (SELECT revision FROM item_lists)
             FROM listed_items t JOIN listed_abilities c USING(package_id,item_id)
             JOIN ability a ON a.package=c.package_id AND a.id=c.ability
             WHERE c.asked=1 AND t.ordinal%7=0 GROUP BY t.item_id ORDER BY t.ordinal LIMIT ?1",
        )
        .unwrap();
    let words: Vec<[String; 5]> = listed
        .query_map([cards as i64], |row| {
            Ok([
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ])
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(words.len(), cards);
    drop(listed);
    drop(db);
    let mut store = ProfileStore::open(&profile).unwrap();
    for (at, [item, title, _, _, revision]) in words.iter().enumerate() {
        let content = json!({"packageId": ENGLISH, "itemId": item, "packageRevision": revision,
            "sense": null, "phrase": title, "sound": "", "meaning": "invented", "context": "",
            "notes": "", "examples": [], "source": null, "attachments": []});
        let create = MaterialCreate {
            command_id: format!("card-{at}"),
            distinct: true,
            media_imports: vec![],
            content: serde_json::from_value(content).unwrap(),
        };
        store.create_material(&create).unwrap();
    }
    let mut dice = Dice(7);
    let first = now() - 730 * DAY;
    let step = 729 * DAY / answers as i64;
    let mut history = Vec::with_capacity(answers);
    for at in 0..answers {
        // Some words come back much more often than others.
        let word = dice.roll(cards).min(dice.roll(cards));
        // Every seventh is about a meaning that the list does not name.
        let link = match at % 7 {
            0 => words[word][2].replacen('>', "/other>", 1),
            _ => words[word][2].clone(),
        };
        let answer = json!({"k": "answer/1", "environment": "review", "rel": {ENGLISH: "1"}, "task": "old", "about": words[word][0],
            "origin": {"key": format!("old-{at}"), "t": first + at as i64 * step}, "cue": [], "scaffolds": [],
            "ms": {"answered": 2_000 + dice.roll(9_000)},
            "parts": [{"need": link, "judge": "self",
                "got": if dice.roll(6) == 0 { "wrong" } else { "right" }}]});
        let Event::Answer(answer) = Event::parse(&answer.to_string()).unwrap() else {
            unreachable!()
        };
        history.push(answer);
    }
    let meant = words.iter().map(|[_, _, link, kind, _]| {
        let (link, end) = link.split_once('>').unwrap();
        let meaning = json!({"dot": format!("{link}/{end}"), "shown": [{"ch": "text", "v": "x"}]});
        let other = json!({"dot": format!("{link}/cue"), "shown": [{"ch": "text", "v": "y"}]});
        let def = json!({"k": "def/1", "pkg": ENGLISH, "rel": "1", "link": link, "type": kind,
            "ends": {end: meaning, "cue": other}});
        Event::parse(&def.to_string()).unwrap()
    });
    let meant: Vec<_> = meant.collect();
    let saved = store.import_answers(history, &meant).unwrap();
    assert_eq!(saved as usize, answers);
}

struct Review<'a> {
    app: &'a RuntimeExecutor,
    session: Value,
}

impl Review<'_> {
    fn send(&mut self, kind: &str, more: Value) -> f64 {
        let revision = &self.session["revision"];
        let mut command = json!({"kind": kind, "mutation": {"expectedRevision": revision,
            "commandId": format!("{}-{kind}-{revision}", self.session["id"]), "sessionId": self.session["id"]}});
        for (key, value) in more.as_object().unwrap() {
            command[key] = value.clone();
        }
        let since = Instant::now();
        let reply = send(self.app, &json!({"type": "review", "command": command}));
        self.session = reply["commit"]["session"].clone();
        since.elapsed().as_secs_f64() * 1e3
    }
}

/// Opens the app and asks for the first question at once, as often as it says that it is getting
/// ready.
fn first_question<'a>(app: &'a RuntimeExecutor, id: &str, since: Instant) -> Review<'a> {
    let start = json!({"commandId": id, "sessionId": id, "mode": {"kind": "continuous"}});
    let request = json!({"type": "review", "command": {"kind": "start", "start": start}});
    loop {
        let reply = ask(app, &request);
        if reply["failure"]["kind"] == "not_ready" {
            println!(
                "  still getting ready after {:.1} s",
                since.elapsed().as_secs_f64()
            );
            continue;
        }
        let session = reply["commit"]["session"].clone();
        assert!(session["encounter"].is_object(), "{reply}");
        println!(
            "  first question after {:.2} s, memory {}",
            since.elapsed().as_secs_f64(),
            memory()
        );
        return Review { app, session };
    }
}

/// How long Home needs for its next step, asked again as the app does while it is getting ready.
fn home(app: &RuntimeExecutor, what: &str, expected: &str) {
    let next = json!({"type": "learning_decision", "packageId": ENGLISH, "outcomeId": null});
    let (mut waits, mut turns) = (Vec::new(), 0);
    for _ in 0..20 {
        loop {
            let since = Instant::now();
            let decision = send(app, &next)["decision"].clone();
            waits.push(since.elapsed().as_secs_f64() * 1e3);
            if decision["gettingReady"] == false {
                assert_eq!(decision["action"]["kind"], expected, "{decision}");
                break;
            }
            turns += 1;
            send(app, &json!({"type": "learner_ready"}));
        }
    }
    report(
        &format!("Home, {what} ({turns} times getting ready)"),
        waits,
    );
}

fn opened(root: &Path) -> (RuntimeExecutor, Instant) {
    let since = Instant::now();
    let app = open(root);
    let snapshot = send(&app, &json!({"type": "snapshot"}));
    assert_eq!(snapshot["type"], "snapshot");
    let list = json!({"packageId": ENGLISH, "list": "material", "sort": "default", "after": null,
        "filter": {"kind": "all", "filters": []}});
    send(&app, &json!({"type": "collection", "query": list}));
    println!(
        "  usable after {:.0} ms",
        since.elapsed().as_secs_f64() * 1e3
    );
    (app, since)
}

fn cards(root: &Path) -> usize {
    let db = Connection::open(root.join("profile.sqlite3")).unwrap();
    let sql = "SELECT count(*) FROM materials";
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// How many cards the packages have said this about.
fn told(root: &Path, kind: &str) -> usize {
    let cache = Connection::open(root.join("brain-cache.sqlite3")).unwrap();
    let sql = "SELECT count(*) FROM said WHERE kind=?1";
    cache.query_row(sql, [kind], |row| row.get(0)).unwrap()
}

fn new_device(root: &Path) {
    for end in ["", "-wal", "-shm"] {
        let file = root.join(format!("brain-cache.sqlite3{end}"));
        assert!(!file.exists() || fs::remove_file(file).is_ok());
    }
    let cards = cards(root);
    let (app, since) = opened(root);
    first_question(&app, "new", since).send("stop", json!({}));
    for (kind, what) in [("subject", "every card"), ("near", "every neighbour")] {
        while told(root, kind) < cards {
            assert!(since.elapsed() < Duration::from_secs(900), "it got stuck");
            std::thread::sleep(Duration::from_millis(100));
        }
        println!(
            "  {what} read after {:.1} s, memory {}",
            since.elapsed().as_secs_f64(),
            memory()
        );
    }
}

/// Review starts where nothing helps any more, so everything has to be looked at before it ends.
fn end(root: &Path) {
    let profile = root.join("profile.sqlite3");
    let db = Connection::open(root.join("brain-cache.sqlite3")).unwrap();
    let sql = "SELECT DISTINCT part.value->>'$.link' FROM said,
               json_each(said.answer,'$.questions') question, json_each(question.value,'$.parts') part
               WHERE said.kind='subject'";
    let mut asked = db.prepare(sql).unwrap();
    let links = asked.query_map([], |row| row.get::<_, String>(0)).unwrap();
    let answers = links.enumerate().map(|(at, link)| {
        let answer = json!({"k": "answer/1", "environment": "review", "rel": {ENGLISH: "1"}, "task": "end",
            "origin": {"key": format!("end-{at}"), "t": now() - 60_000}, "cue": [], "scaffolds": [],
            "parts": [{"need": link.unwrap(), "judge": "self", "got": "right"}]});
        match Event::parse(&answer.to_string()).unwrap() {
            Event::Answer(answer) => answer,
            _ => unreachable!(),
        }
    });
    let answers: Vec<_> = answers.collect();
    let count = answers.len();
    let mut store = ProfileStore::open(&profile).unwrap();
    store.import_answers(answers, &[]).unwrap();
    let (app, since) = opened(root);
    while ask(&app, &json!({"type": "learner_ready"}))["ready"] != true {
        assert!(since.elapsed() < Duration::from_secs(120), "it got stuck");
    }
    let mut waits = Vec::new();
    for turn in 0..5 {
        let id = format!("end-{turn}-{}", now());
        let start = json!({"commandId": id, "sessionId": id, "mode": {"kind": "continuous"}});
        let since = Instant::now();
        let request = json!({"type": "review", "command": {"kind": "start", "start": start}});
        let reply = send(&app, &request);
        waits.push(since.elapsed().as_secs_f64() * 1e3);
        let session = &reply["commit"]["session"];
        assert_eq!(session["state"], "complete", "{session}");
    }
    report(&format!("last question, {count} just answered"), waits);
    home(&app, "nothing helps", "defer");
}

fn again(root: &Path, row: usize, pause: Duration) {
    let (app, since) = opened(root);
    let id = format!("again-{}", now());
    let mut review = first_question(&app, &id, since);
    let cards = cards(root);
    let (mut waits, mut nexts, mut first) = (Vec::new(), Vec::new(), Vec::new());
    let mut dice = Dice(11);
    for _ in 0..row {
        std::thread::sleep(pause);
        // Only once on a device: who answers faster than the words are read has to wait for them.
        let is_read = told(root, "subject") >= cards;
        let shown = review.session["encounter"].clone();
        assert!(shown.is_object(), "Review ended early: {}", review.session);
        review.send("reveal", json!({"encounterId": shown["id"]}));
        let quality = if dice.roll(6) == 0 {
            "missed"
        } else {
            "fluent"
        };
        let grades = shown["parts"].as_array().unwrap().iter().map(|target| {
            json!({"partId": target["id"], "quality": quality, "way": "remembered", "easy": false})
        });
        let response = json!({"encounterId": shown["id"], "grades": grades.collect::<Vec<_>>(),
            "ms": {"answered": 2_000, "submitted": 2_500}});
        let submit = review.send("submit", json!({"response": response}));
        let next = review.send("next", json!({}));
        if is_read {
            waits.push(submit + next);
            nexts.push(next);
        } else {
            first.push(submit + next);
        }
    }
    if !first.is_empty() {
        report("while the words are read for the first time", first);
    }
    if !waits.is_empty() {
        report("answer to next question", waits);
        report("  of it, choosing", nexts);
    }
    // An unfinished Review comes first on Home, so it is ended.
    review.send("stop", json!({}));
    home(&app, "something helps", "review");
    println!("memory at the end {}", memory());
}

/// How long it takes to quit so soon after the start, with a brain that was there before and as on a
/// new device.
fn quit(root: &Path) {
    for is_new in [false, true] {
        for wait in [0, 300, 800, 1_500, 4_000, 10_000] {
            if is_new {
                for end in ["", "-wal", "-shm"] {
                    let _ = fs::remove_file(root.join(format!("brain-cache.sqlite3{end}")));
                }
            }
            let (app, _) = opened(root);
            let start = json!({"type": "learner_ready"});
            let app = std::sync::Arc::new(app);
            let asking = app.clone();
            let asked = std::thread::spawn(move || ask(&asking, &start));
            std::thread::sleep(Duration::from_millis(wait));
            let since = Instant::now();
            app.cancel_scoped_operations().unwrap();
            asked.join().unwrap();
            let waited = since.elapsed().as_secs_f64() * 1e3;
            drop(app);
            println!(
                "quit {wait} ms after opening, new device {is_new}: {:.0} ms, of it {waited:.0} ms for a request that waits for the brain",
                since.elapsed().as_secs_f64() * 1e3
            );
        }
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let step = arguments.next().expect("invent, new, again, end or quit");
    let root = arguments.next().expect("a folder");
    let root = Path::new(&root);
    let mut number = |usual| arguments.next().map_or(usual, |n| n.parse().unwrap());
    match step.as_str() {
        "invent" => invent(root, number(140_000), number(20_000)),
        "new" => new_device(root),
        "again" => {
            let row = number(200);
            again(root, row, Duration::from_secs(number(0) as u64));
        }
        "end" => end(root),
        "quit" => quit(root),
        _ => panic!("invent, new, again, end or quit"),
    }
}
