//! The seven invented collections on the real runtime with the real packages.
#[path = "support/anki_collections.rs"]
mod anki_collections;

use anki_collections::{all, expected, one, pack, serve, Collection};
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{catalog::Manifest, BundledPackage, Runtime, RuntimeExecutor};
use mlearn_storage::{anki_source::read_anki_source, ProfileStore};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const ENGLISH: &str = "org.mlearn.english";
const JAPANESE: &str = "org.mlearn.japanese";
const BOTH: [&str; 2] = [ENGLISH, JAPANESE];
const PARTS: [&str; 5] = ["word", "reading", "meaning", "sound", "sentence"];

/// Enough notes to be sure about them, where nothing depends on how many there are.
fn few(name: &str) -> Collection {
    let mut made = one(name);
    let mut left: BTreeMap<_, usize> = BTreeMap::new();
    made.notes.retain(|note| {
        let kept = left.entry((note.kind, note.cards[0].deck)).or_default();
        *kept += 1;
        *kept <= 10
    });
    made
}

/// A file of the packages, read once for all tests. The dictionaries are large.
fn artifact(path: &str) -> &'static [u8] {
    static READ: Mutex<BTreeMap<String, &'static [u8]>> = Mutex::new(BTreeMap::new());
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let read = || fs::read(artifacts.join(path)).unwrap().leak() as &[u8];
    let mut all = READ.lock().unwrap();
    all.entry(path.to_owned()).or_insert_with(read)
}

fn bundled<'a>(packages: &'a [&str]) -> impl Iterator<Item = BundledPackage> + 'a {
    let manifests: Vec<Manifest> = serde_json::from_slice(artifact("bundle.json")).unwrap();
    let wanted = manifests
        .into_iter()
        .filter(|manifest| packages.contains(&manifest.id.as_str()));
    wanted.map(|manifest| {
        let assets = manifest.assets.iter();
        BundledPackage {
            code: artifact(&manifest.code.path).to_vec(),
            assets: assets
                .map(|(key, asset)| (key.clone(), artifact(&asset.path).into()))
                .collect(),
            manifest,
        }
    })
}

fn open(root: &Path, packages: &[&str]) -> RuntimeExecutor {
    open_with(root, bundled(packages).collect())
}

/// From its first runtime on a test has the packages for itself until it ends. A process keeps one of
/// them awake, so tests side by side only take it from each other and need many times as long.
fn take_turn() {
    static TURN: Mutex<()> = Mutex::new(());
    thread_local! {
        static HELD: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
    }
    HELD.with_borrow_mut(|held| {
        held.get_or_insert_with(|| TURN.lock().unwrap_or_else(PoisonError::into_inner));
    });
}

fn open_with(root: &Path, plugins: Vec<BundledPackage>) -> RuntimeExecutor {
    take_turn();
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, plugins);
    RuntimeExecutor::new(runtime.unwrap())
}

fn reply(runtime: &RuntimeExecutor, request: &Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

fn exchange(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply = reply(runtime, &json!({"type": "exchange", "command": command}));
    assert_eq!(reply["type"], "exchange", "{reply}");
    reply["result"].clone()
}

fn inspect(package: &Path) -> Value {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &[]);
    let command = json!({"action": "inspect", "path": package});
    reply(&runtime, &json!({"type": "exchange", "command": command}))
}

fn stage(runtime: &RuntimeExecutor, made: &Collection) -> Value {
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join(format!("{}.apkg", made.name));
    made.write_newer(&path);
    let preview = exchange(runtime, json!({"action": "inspect", "path": path}));
    // The staged source keeps the file open, so it can go.
    preview["preview"]["source"].clone()
}

fn layouts(runtime: &RuntimeExecutor, source: &Value) -> Vec<Value> {
    loop {
        let found = exchange(runtime, json!({"action": "imported_sets", "source": source}));
        let found = &found["sets"];
        if found["read"] == found["total"] {
            return found["sets"].as_array().unwrap().clone();
        }
    }
}

fn set_up(runtime: &RuntimeExecutor, source: &Value, layout: &Value, setup: &Value) -> Vec<Value> {
    let decks = layout["groups"].as_array().into_iter().flatten();
    let decks: Vec<_> = decks.map(|deck| deck["id"].clone()).collect();
    let command = json!({"action": "set_up_imported", "source": source, "kind": layout["kind"],
        "groups": decks, "setup": setup});
    let found = exchange(runtime, command);
    found["sets"]["sets"].as_array().unwrap().clone()
}

fn import(runtime: &RuntimeExecutor, source: &Value) -> Value {
    let (mut offset, mut all) = (
        json!(0),
        json!({"created": 0, "reused": 0, "updated": 0, "reviews": 0}),
    );
    while !offset.is_null() {
        let command = json!({"action": "import_rows", "source": source, "offset": offset});
        let progress = exchange(runtime, command)["progress"].clone();
        for (key, sum) in all.as_object_mut().unwrap() {
            *sum = json!(sum.as_u64().unwrap() + progress["tally"][key].as_u64().unwrap());
        }
        offset = progress["next"].clone();
    }
    all
}

/// Until the background has worked out everything that changed.
fn settled(runtime: &RuntimeExecutor) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(240);
    loop {
        let found = exchange(runtime, json!({"action": "imported_sets", "source": null}));
        if found["sets"]["left"] == 0 {
            return found["sets"]["sets"].as_array().unwrap().clone();
        }
        assert!(Instant::now() < until, "the background did not finish");
        // Every look takes a turn at the packages, which the background needs to get done.
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Says that everything recognized is right, except what `right` says about it.
fn confirm(runtime: &RuntimeExecutor, source: &Value, right: impl Fn(&Value) -> Value) {
    for layout in layouts(runtime, source) {
        if layout["state"] == "unsure" {
            set_up(runtime, source, &layout, &right(&layout));
        }
    }
}

fn is_named(expected: &Value, found: &Value) -> bool {
    match expected {
        Value::Array(names) => names.contains(found),
        name => name == found,
    }
}

fn wanted(collection: &str, layout: &Value) -> Value {
    let all = expected()["setups"].as_array().unwrap().clone();
    let decks = deck_names(layout);
    let mine = all.iter().filter(|one| one["collection"] == collection);
    let mut mine = mine.filter(|one| one["noteType"] == layout["name"]);
    let found = mine.find(|one| decks.iter().any(|deck| one["deck"] == *deck));
    found.expect("an expected note type").clone()
}

/// The setup as it was written down by hand.
fn by_hand(collection: &str, layout: &Value) -> Value {
    let wanted = wanted(collection, layout);
    let mut setup = json!({"leftOut": false, "language": match wanted["language"].as_str().unwrap() {
        "ja" => json!({"packageId": JAPANESE, "name": "Japanese"}),
        "en" => json!({"packageId": ENGLISH, "name": "English"}),
        _ => json!({"packageId": null, "name": "Chinese"}),
    }});
    for part in PARTS {
        setup["columns"][part] = match &wanted[part] {
            Value::Array(names) => names[0].clone(),
            name => name.clone(),
        };
    }
    setup
}

fn database(profile: &Path) -> Connection {
    Connection::open(profile.join("profile.sqlite3")).unwrap()
}

/// Every copied answer that is saved, by its name.
fn copied(profile: &Path) -> BTreeMap<String, Value> {
    let db = database(profile);
    let sql = "SELECT id,body FROM event WHERE body->>'$.k'='answer/1' AND body->>'$.environment'='outside'";
    let mut statement = db.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)));
    rows.unwrap()
        .map(|row| {
            let (id, body): (String, String) = row.unwrap();
            (id, serde_json::from_str(&body).unwrap())
        })
        .collect()
}

/// What the history says about each link: its state and what it was last answered.
fn states(profile: &Path) -> BTreeMap<String, String> {
    let db = database(profile);
    let sql = "SELECT link,now FROM state WHERE now<>'untracked'";
    let mut statement = db.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    rows.unwrap().map(Result::unwrap).collect()
}

/// The word each note became, or nothing where it stayed a card of its own.
fn words(profile: &Path) -> BTreeMap<i64, Option<String>> {
    let db = database(profile);
    let sql = "SELECT substr(o.origin,11),m.item_id FROM exchange_origins o
        JOIN materials m ON m.id=o.material_id WHERE o.origin LIKE 'anki:note:%'";
    let mut statement = db.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)));
    rows.unwrap()
        .map(|row| {
            let (note, word) = row.unwrap();
            (note.parse().unwrap(), word)
        })
        .collect()
}

/// The same answer without which reading of the review it is.
fn meant(answer: &Value) -> Value {
    let mut answer = answer.clone();
    answer["origin"].as_object_mut().unwrap().remove("read");
    answer
}

fn entries(package: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(package).unwrap()).unwrap();
    let mut entries = BTreeMap::new();
    for at in 0..archive.len() {
        let mut entry = archive.by_index(at).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        entries.insert(entry.name().unwrap().into_owned(), data);
    }
    entries
}

#[test]
fn both_formats_hold_the_same_collection() {
    let work = tempfile::tempdir().unwrap();
    for made in all() {
        let (older, newer) = (work.path().join("older"), work.path().join("newer"));
        made.write_older(&older);
        made.write_newer(&newer);
        let database = |package: &Path, name: &str| {
            let data = entries(package).remove(name).unwrap();
            let data = if name.ends_with('b') {
                zstd::decode_all(&data[..]).unwrap()
            } else {
                data
            };
            let file = work.path().join("collection");
            fs::write(&file, data).unwrap();
            read_anki_source(&file, 100_000).unwrap()
        };
        let read = database(&older, "collection.anki2");
        let new = database(&newer, "collection.anki21b");
        assert_eq!(read, new, "{}", made.name);
        assert_eq!(read.notes.len(), made.notes.len());
        let cards = || read.notes.iter().flat_map(|note| &note.cards);
        let reviews: usize = cards().map(|card| card.reviews.len()).sum();
        assert_eq!(reviews, made.reviews(), "a change by hand is no answer");
        let decks: Vec<_> = made.decks.iter().map(|(_, name)| *name).collect();
        assert_eq!(read.decks.values().collect::<Vec<_>>(), decks);
        assert!(
            cards().all(|card| read.decks[&card.deck] != "Cram"),
            "a filtered deck is no home"
        );

        let of = |package: &Path| {
            let reply = inspect(package);
            let preview = &reply["result"]["preview"];
            assert_eq!(preview["format"], "anki", "{reply}");
            ["media", "reviews", "issues"].map(|key| preview[key].clone())
        };
        assert_eq!(of(&older), of(&newer), "{}", made.name);
    }
}

/// Every way a newer package can be broken is refused with a reason. None of them reads the
/// invented note that older versions of Anki are meant to find.
#[test]
fn a_broken_newer_package_is_refused_and_its_placeholder_never_read() {
    let work = tempfile::tempdir().unwrap();
    let good = work.path().join("good.apkg");
    one("characters").write_newer(&good);
    let good = entries(&good);
    let collection = &good["collection.anki21b"];
    let packed = |data: &[u8]| zstd::encode_all(data, 0).unwrap();
    let huge = packed(&vec![0; 40 * 1024 * 1024]);
    let endless = work.path().join("endless");
    let db = Connection::open(&endless).unwrap();
    db.execute_batch(
        "CREATE TABLE col(models TEXT, decks TEXT); INSERT INTO col VALUES('{}','{}');
         CREATE TABLE cards(id); CREATE TABLE revlog(id);
         CREATE VIEW notes AS WITH RECURSIVE n(id) AS (SELECT 1 UNION ALL SELECT id+1 FROM n)
           SELECT id,'g' guid,1 mid,0 mod,'' tags,'x' flds FROM n WHERE id<0;",
    )
    .unwrap();
    drop(db);
    let endless = packed(&fs::read(endless).unwrap());
    let cut = &collection[..collection.len() / 2];
    let nothing = packed(b"nothing");
    let list = packed(b"{}");
    let no_anki = "not an Anki collection";
    let cases: [(&str, &str, Option<&[u8]>, &str); 12] = [
        // Without it nobody knows which collection counts, and the old one is only a placeholder.
        ("no note about the version", "meta", None, "damaged"),
        ("missing", "collection.anki21b", None, "damaged"),
        ("empty", "collection.anki21b", Some(b""), "damaged"),
        ("cut off", "collection.anki21b", Some(cut), "damaged"),
        (
            "not packed",
            "collection.anki21b",
            Some(b"SQLite format 3\0"),
            "damaged",
        ),
        ("no database", "collection.anki21b", Some(&nothing), no_anki),
        ("too large", "collection.anki21b", Some(&huge), "safe ratio"),
        (
            "an endless view",
            "collection.anki21b",
            Some(&endless),
            no_anki,
        ),
        ("a newer version", "meta", Some(&[8, 4]), "newer Anki"),
        ("version 0", "meta", Some(&[8, 0]), "newer Anki"),
        ("no version", "meta", Some(b"three"), "damaged"),
        ("a broken media list", "media", Some(&list), "media list"),
    ];
    for (name, entry, data, reason) in cases {
        let mut broken = good.clone();
        match data {
            Some(data) => drop(broken.insert(entry.into(), data.to_vec())),
            None => drop(broken.remove(entry)),
        }
        let path = work.path().join("broken.apkg");
        pack(&path, broken.into_iter().collect());
        let reply = inspect(&path);
        assert_eq!(reply["type"], "error", "{name}: {reply}");
        let is_newer = reason.contains("newer");
        let why = if is_newer { "newer_anki" } else { "not_importable" };
        let refused = json!({"kind": "refused", "why": why});
        assert_eq!(reply["failure"], refused, "{name}, {reason}: {reply}");
    }
}

/// The recognition beside what was written down by hand before it existed. Nothing may be wrong
/// without a warning, neither a part of a setup nor the word of a note.
#[test]
fn every_layout_is_read_right_or_says_that_it_is_unsure() {
    let (mut table, mut wrong) = (Vec::new(), Vec::new());
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    for mut made in all() {
        // Past reviews say nothing about a setup or a word, and each of them costs time.
        let reviews = made.reviews();
        for card in made.notes.iter_mut().flat_map(|note| &mut note.cards) {
            card.reviews.clear();
        }
        let source = stage(&runtime, &made);
        let found = layouts(&runtime, &source);
        let mine = expected()["setups"].as_array().unwrap().clone();
        let count = mine
            .iter()
            .filter(|one| one["collection"] == made.name)
            .count();
        assert_eq!(found.len(), count, "{}: {found:?}", made.name);
        let mut rows = Vec::new();
        for layout in &found {
            let wanted = wanted(made.name, layout);
            let language = match layout["setup"]["language"]["packageId"].as_str() {
                Some(JAPANESE) => json!("ja"),
                Some(ENGLISH) => json!("en"),
                _ => Value::Null,
            };
            let mut parts = serde_json::Map::new();
            for (at, part) in ["language"].iter().chain(&PARTS).enumerate() {
                let finding = &layout["findings"][at];
                assert_eq!(finding["part"], *part);
                let value = if *part == "language" {
                    &language
                } else {
                    &layout["setup"]["columns"][*part]
                };
                let grade = match () {
                    () if finding["sure"] == false => "unsure",
                    () if is_named(&wanted[*part], value) => "right",
                    () => "wrong",
                };
                if grade == "wrong" {
                    wrong.push(format!("{} {part}: {layout}", made.name));
                }
                parts.insert(
                    (*part).into(),
                    json!({"grade": grade, "found": value, "expected": wanted[*part], "reason": finding["reason"]}),
                );
            }
            rows.push(
                json!({"noteType": layout["name"], "decks": deck_names(layout),
                "state": layout["state"], "parts": parts}),
            );
        }
        confirm(&runtime, &source, |layout| by_hand(made.name, layout));
        import(&runtime, &source);
        let words = words(profile.path());
        let mut notes = json!({"right": 0, "own": 0, "wrong": 0});
        for note in &made.notes {
            let kind = made.kinds.iter().find(|kind| kind.id == note.kind).unwrap();
            let deck = made
                .decks
                .iter()
                .find(|deck| deck.0 == note.cards[0].deck)
                .unwrap();
            let wanted = wanted(
                made.name,
                &json!({"name": kind.name, "groups": [{"name": deck.1}]}),
            );
            let field = |part: &str| {
                let name = wanted[part].as_str()?;
                let at = kind.fields.iter().position(|field| *field == name)?;
                Some(mlearn_storage::anki_text::plain(&note.values[at]))
            };
            let form = field("word").unwrap_or_default();
            let right = match wanted["matches"].as_str().unwrap() {
                "japanese" => {
                    let all = expected()["japanese"].as_object().unwrap().clone();
                    let rows = anki_collections::japanese();
                    let meaning = field("meaning").unwrap_or_default();
                    let row = rows.iter().find(|row| {
                        let says = |text: &str| meaning.lines().any(|line| line == text);
                        row[0] == form && (says(row[2]) || !row[4].is_empty() && says(row[4]))
                    });
                    let row = row.expect("a word of the list");
                    all[&format!("{}|{}", row[0], row[1])].clone()
                }
                "english" => expected()["english"][&form].clone(),
                _ => Value::Null,
            };
            let grade = match words.get(&note.id).cloned().flatten() {
                None => "own",
                Some(word) if right == word => "right",
                Some(word) => {
                    wrong.push(format!("{} {form}: {word}, not {right}", made.name));
                    "wrong"
                }
            };
            notes[grade] = json!(notes[grade].as_u64().unwrap() + 1);
        }
        table.push(json!({"collection": made.name, "notes": made.notes.len(),
            "reviews": reviews, "layouts": rows, "matches": notes}));
    }
    if let Some(path) = std::env::var_os("MLEARN_ANKI_LAYOUTS") {
        fs::write(path, serde_json::to_string_pretty(&table).unwrap()).unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_second_import_and_the_same_setup_again_add_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("sides");
    let source = stage(&runtime, &made);
    confirm(&runtime, &source, |layout| by_hand("sides", layout));
    let first = import(&runtime, &source);
    assert_eq!(first["created"], made.notes.len());
    assert_eq!(first["reviews"], made.reviews());
    settled(&runtime);
    let (before, states_before) = (copied(profile.path()), states(profile.path()));
    assert_eq!(before.len(), made.reviews());

    let source = stage(&runtime, &made);
    let again = import(&runtime, &source);
    assert_eq!(again["reused"], made.notes.len(), "{again}");
    assert_eq!(
        (&again["created"], &again["reviews"]),
        (&json!(0), &json!(0))
    );
    for layout in settled(&runtime) {
        set_up(&runtime, &Value::Null, &layout, &layout["setup"]);
    }
    settled(&runtime);
    assert!(
        before == copied(profile.path()),
        "the same text for every answer"
    );
    assert_eq!(states_before, states(profile.path()));
}

/// The glosses are English, but what the cards ask is not. A tap must not make English words of them.
#[test]
fn a_language_that_does_not_read_the_front_is_not_offered() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &few("characters"));
    let found = layouts(&runtime, &source).remove(0);
    assert_eq!(found["setup"]["language"], Value::Null, "{found}");
    assert_eq!(found["setup"]["columns"]["word"], "Simplified");
    let same = set_up(&runtime, &source, &found, &found["setup"]).remove(0);
    assert_eq!(same, found, "there is nothing to confirm yet");
    assert_eq!(import(&runtime, &source)["created"], 0);

    let mut setup = found["setup"].clone();
    setup["language"] = json!({"packageId": null, "name": "Chinese"});
    let chosen = set_up(&runtime, &source, &found, &setup).remove(0);
    assert_eq!(chosen["state"], "waiting", "{chosen}");
    assert_eq!(chosen["setup"]["columns"]["word"], "Simplified");

    // Only the explanations cannot be read here, so the language that reads the front is offered.
    let source = stage(&runtime, &few("named"));
    let found = layouts(&runtime, &source);
    let explained = found
        .iter()
        .find(|one| one["name"] == "일본어 단어");
    let explained = explained.unwrap();
    assert_eq!(explained["setup"]["language"]["packageId"], JAPANESE);
    assert_eq!(explained["state"], "unsure");
}

/// Two notes are too few to be sure about, so only what mLearn knows about its own notes can answer.
#[test]
fn what_mlearn_wrote_and_still_has_comes_back_without_a_question() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let mut made = few("numbered");
    made.notes.truncate(2);
    let source = stage(&runtime, &made);
    // First what is wrong is changed, and then the rest is said to be right.
    for _ in 0..2 {
        confirm(&runtime, &source, |layout| by_hand("numbered", layout));
    }
    assert_eq!(import(&runtime, &source)["created"], 2);
    settled(&runtime);
    let (before, words_before) = (copied(profile.path()), words(profile.path()));

    let written = profile.path().join("written.apkg");
    let command = json!({"action": "export", "path": written, "format": "anki_package"});
    assert_eq!(exchange(&runtime, command)["exported"]["items"], 2);
    let inspect = json!({"action": "inspect", "path": written});
    let source = exchange(&runtime, inspect.clone())["preview"]["source"].clone();
    let found = layouts(&runtime, &source);
    assert_eq!(found[0]["state"], "ready", "{found:?}");
    assert_eq!(found[0]["setup"]["language"]["packageId"], JAPANESE);
    let again = import(&runtime, &source);
    assert_eq!(
        (&again["created"], &again["reused"]),
        (&json!(0), &json!(2))
    );
    settled(&runtime);
    assert!(before == copied(profile.path()));
    assert_eq!(words_before, words(profile.path()));

    // Whoever does not have the notes is asked as about every other two.
    let other = tempfile::tempdir().unwrap();
    let elsewhere = open(other.path(), &BOTH);
    let source = exchange(&elsewhere, inspect)["preview"]["source"].clone();
    assert_eq!(layouts(&elsewhere, &source)[0]["importable"], false);
}

/// An item made here, with more than a note of Anki has room for.
fn create(runtime: &RuntimeExecutor, phrase: &str, meaning: &str) {
    create_in(runtime, ENGLISH, phrase, meaning);
}

fn create_in(runtime: &RuntimeExecutor, package: &str, phrase: &str, meaning: &str) {
    let content = json!({"packageId": package, "itemId": null, "packageRevision": null, "sense": null,
        "phrase": phrase, "sound": "", "meaning": meaning, "context": "Seen on a walk.", "notes": "Mine.",
        "examples": [], "source": null, "attachments": []});
    let command = json!({"commandId": phrase, "distinct": true, "content": content});
    let made = reply(runtime, &json!({"type": "create_material", "command": command}));
    assert_eq!(made["type"], "material_written", "{made}");
}

/// Every item with all that it says, and the items that copied answers belong to.
fn items(profile: &Path) -> (BTreeMap<String, String>, Vec<String>) {
    let db = database(profile);
    let mut items = db.prepare("SELECT id,content FROM materials").unwrap();
    let items = items.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    let mut answered = db.prepare("SELECT item FROM copied ORDER BY id").unwrap();
    let answered = answered.query_map([], |row| row.get(0));
    (
        items.unwrap().map(Result::unwrap).collect(),
        answered.unwrap().map(Result::unwrap).collect(),
    )
}

fn export(runtime: &RuntimeExecutor, path: &Path) -> Connection {
    let command = json!({"action": "export", "path": path, "format": "anki_package"});
    exchange(runtime, command);
    let file = path.with_extension("collection");
    fs::write(&file, &entries(path)["collection.anki2"]).unwrap();
    Connection::open(file).unwrap()
}

/// Exports everything, lets the learner answer the river in Anki, and gives the file that comes back.
fn answered_in_anki(runtime: &RuntimeExecutor, path: &Path) {
    let db = export(runtime, path);
    let sql = "INSERT INTO revlog SELECT 1700000200000,c.id,0,3,4,0,2500,5200,1 FROM cards c
        JOIN notes n ON n.id=c.nid WHERE n.sfld='river'";
    assert_eq!(db.execute(sql, []).unwrap(), 1);
    drop(db);
    let mut all = entries(path);
    let collection = fs::read(path.with_extension("collection")).unwrap();
    all.insert("collection.anki2".into(), collection);
    pack(path, all.into_iter().collect());
}

#[test]
fn an_item_made_here_does_not_come_twice_from_a_file() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    create(&runtime, "river", "a large stream of water");
    create(&runtime, "bridge", "something built over water");
    let (before, _) = items(profile.path());
    let river = before.iter().find(|(_, content)| content.contains("river"));
    let river = river.unwrap().0.clone();

    let path = profile.path().join("written.apkg");
    answered_in_anki(&runtime, &path);
    for reviews in [1, 0] {
        let inspect = json!({"action": "inspect", "path": path});
        let source = exchange(&runtime, inspect)["preview"]["source"].clone();
        assert_eq!(layouts(&runtime, &source)[0]["state"], "ready");
        let said = import(&runtime, &source);
        assert_eq!(said["created"], 0, "{said}");
        assert_eq!((&said["reused"], &said["reviews"]), (&json!(2), &json!(reviews)));
        settled(&runtime);
        let (after, answered) = items(profile.path());
        assert_eq!(before, after, "what the learner wrote stays");
        assert_eq!(answered, [river.as_str()]);
        // The other one was only in a file, and nobody knows whether Anki ever took it in.
        let sql = "SELECT group_concat(material_id) FROM external_memberships";
        let stored = database(profile.path()).query_row(sql, [], |row| row.get(0));
        assert_eq!(stored, Ok(river.clone()));
    }
}

#[test]
fn an_item_sent_to_a_running_anki_does_not_come_twice_from_it() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    create(&runtime, "river", "a large stream of water");
    let (before, _) = items(profile.path());
    let anki = deck(vec!["Front", "Back"], Vec::new()).live();
    let (home, kind) = (anki["decks"][0]["name"].clone(), anki["kinds"][0]["name"].clone());
    let (address, live) = serve(anki);
    let port = address.rsplit(':').next().unwrap();
    let command = json!({"action": "save_anki", "commandId": "one", "expectedRevision": 0,
        "endpoint": format!("http://0.0.0.0:{port}"), "deck": home, "noteType": kind});
    exchange(&runtime, command);
    let sent = exchange(&runtime, json!({"action": "send_to_anki", "after": null}));
    assert_eq!(sent["sent"]["sent"], 1, "{sent}");
    let answer = json!({"id": 1_700_000_100_000_i64, "ease": 3, "ivl": 4, "time": 5200, "type": 1});
    live.lock().unwrap()["cards"][0]["reviews"] = json!([answer]);

    // A file in between names the item by another number, and the one in the running Anki still counts.
    let path = profile.path().join("written.apkg");
    answered_in_anki(&runtime, &path);
    let source = exchange(&runtime, json!({"action": "inspect", "path": path}))["preview"]["source"].clone();
    let said = import(&runtime, &source);
    assert_eq!((&said["created"], &said["reviews"]), (&json!(0), &json!(1)));

    for reviews in [1, 0] {
        let source = pull(&runtime);
        for _ in 0..2 {
            confirm(&runtime, &source, |_| {
                json!({"leftOut": false, "language": {"packageId": ENGLISH, "name": "English"},
                    "columns": {"word": "Front", "reading": null, "meaning": "Back", "sound": null, "sentence": null}})
            });
        }
        let said = import(&runtime, &source);
        assert_eq!(said["created"], 0, "{said}");
        assert_eq!((&said["reused"], &said["reviews"]), (&json!(1), &json!(reviews)));
        settled(&runtime);
        let (after, answered) = items(profile.path());
        assert_eq!(before, after, "what the learner wrote stays");
        assert_eq!(answered.len(), 2, "one from the file and one from the running Anki");
        assert!(answered.iter().all(|item| before.contains_key(item)));
    }
    // A running Anki does not tell the mark of a note, and Anki takes notes without one for the same.
    let db = export(&runtime, &profile.path().join("again.apkg"));
    let unmarked = db.query_row("SELECT count(*) FROM notes WHERE guid=''", [], |row| row.get(0));
    assert_eq!(unmarked, Ok(0));
}

/// The first notes of this collection are words and the others are not, so whoever looks only at
/// what is here already would be sure about notes that the learner was asked to check.
#[test]
fn notes_that_are_unsure_wait_for_the_learner_and_are_not_decided_behind_them() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &[JAPANESE]);
    let source = stage(&runtime, &anki_collections::large(1_500, 1_500));
    let shown = layouts(&runtime, &source).remove(0);
    assert_eq!(shown["importable"], false, "{shown}");
    let first = json!({"action": "import_rows", "source": source, "offset": 0});
    exchange(&runtime, first);
    let kept = settled(&runtime).remove(0);
    let said = |layout: &Value| (layout["setup"].clone(), layout["findings"].clone());
    assert_eq!(said(&kept), said(&shown));
    assert!(copied(profile.path()).is_empty());
    let mut setup = kept["setup"].clone();
    setup["language"] = json!({"packageId": JAPANESE, "name": "Japanese"});
    setup["columns"] = json!({"word": "Expression", "reading": "Reading", "meaning": "Meaning",
        "sound": null, "sentence": null});
    let kept = set_up(&runtime, &Value::Null, &kept, &setup).remove(0);
    if kept["importable"] == false {
        set_up(&runtime, &Value::Null, &kept, &kept["setup"]);
    }
    settled(&runtime);
    let answers = copied(profile.path());
    assert_eq!(
        answers.len(),
        100,
        "what the learner confirmed is worked out"
    );
}

/// Anki repeats a new card within minutes. What the learner has just seen proves nothing, so only
/// the first answer of such an hour counts, unless a later one is a miss.
#[test]
fn a_learning_day_counts_as_what_the_learner_knew_before_it() {
    const MINUTE: i64 = 60_000;
    let words = anki_collections::japanese();
    let rows = words.iter().take(10);
    let rows = rows.map(|row| row[..3].iter().map(ToString::to_string).collect());
    let mut made = deck(vec!["A", "B", "C"], rows.collect());
    let days: [(&[(i64, i64)], &str); 5] = [
        (&[(0, 1), (1, 3), (11, 3)], "inferred_unknown"),
        (&[(0, 3), (10, 3)], "inferred_known"),
        (&[(0, 3), (10, 1), (20, 3)], "inferred_unknown"),
        (&[(0, 1), (10, 3), (24 * 60, 3)], "inferred_known"),
        (&[(0, 1), (59, 3), (118, 3), (177, 3)], "inferred_unknown"),
    ];
    let mut cards = BTreeMap::new();
    for (at, (steps, state)) in days.into_iter().enumerate() {
        let card = &mut made.notes[at].cards[0];
        cards.insert(card.id, state);
        card.reviews = steps
            .iter()
            .map(|(after, ease)| anki_collections::Review {
                id: 1_700_000_000_000 + at as i64 * 7 + after * MINUTE,
                ease: *ease,
                interval: -600,
                ms: 3_000,
            })
            .collect();
    }
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    import(&runtime, &source);
    settled(&runtime);
    let states = states(profile.path());
    let mut seen = BTreeSet::new();
    for answer in copied(profile.path()).values() {
        let part = &answer["parts"][0];
        let card = part["raw"]["card"].as_i64().unwrap();
        let need = &part["need"];
        let link = need.as_str().or_else(|| need["any"][0].as_str()).unwrap();
        let now = states.get(link).map(String::as_str);
        assert_eq!(now, Some(cards[&card]), "{card} {link}");
        seen.insert(card);
    }
    assert_eq!(seen.len(), 5);
}

#[test]
fn each_side_of_a_card_counts_for_what_it_shows() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("sides");
    let source = stage(&runtime, &made);
    import(&runtime, &source);
    settled(&runtime);
    let answers = copied(profile.path());
    // By the number of the card in its note type.
    let mut sides: BTreeMap<usize, BTreeSet<(String, bool)>> = BTreeMap::new();
    let cards: BTreeMap<_, _> = made
        .notes
        .iter()
        .flat_map(|note| {
            note.cards
                .iter()
                .map(move |card| (card.id, (note, card.ord)))
        })
        .collect();
    for answer in answers.values() {
        let part = &answer["parts"][0];
        let card = part["raw"]["card"].as_i64().unwrap();
        let (note, ord) = cards[&card];
        let form = &note.values[0];
        let tests = |need: &Value| match need.as_str() {
            Some(link) if link.contains("heard/") && link.ends_with(">sense") => "hearing",
            Some(link) if link.contains("written/") && link.ends_with(">sense") => "reading",
            Some(link) if link.contains("written/") && link.ends_with(">form") => "finding",
            _ => "something else",
        };
        // Where the meaning does not say which sense it is, all of them are named together.
        let need = &part["need"];
        let kinds: BTreeSet<_> = match need["any"].as_array() {
            Some(alike) => alike.iter().map(tests).collect(),
            None => BTreeSet::from([tests(need)]),
        };
        let helped = answer["scaffolds"].as_array().is_some_and(|shown| !shown.is_empty());
        // A word in kana shows how it sounds by itself, so nothing more is given away.
        if *form != note.values[1] {
            let side = sides.entry(ord).or_default();
            side.extend(kinds.iter().map(|kind| ((*kind).to_owned(), helped)));
        }
        let rating = part["raw"]["rating"].as_i64().unwrap();
        let got = part["got"].as_str().unwrap();
        assert_eq!(
            got,
            ["wrong", "shaky", "right", "right"][rating as usize - 1]
        );
    }
    let only = |kind: &str, helped: bool| BTreeSet::from([(kind.to_owned(), helped)]);
    assert_eq!(sides[&0], only("reading", false));
    assert_eq!(sides[&1], only("hearing", false));
    assert_eq!(sides[&2], only("finding", false));
    assert_eq!(sides[&3], only("reading", true));
    let shared = copied(profile.path());
    let both = shared.values().filter(|answer| {
        let (note, _) = cards[&answer["parts"][0]["raw"]["card"].as_i64().unwrap()];
        note.id == made.notes[0].id
    });
    let cards: BTreeSet<_> = both
        .map(|answer| answer["parts"][0]["raw"]["card"].to_string())
        .collect();
    assert!(
        cards.len() > 1,
        "the cards of one note keep their own histories"
    );
}

/// The dictionary has several readings of these words. The note says which one its card plays, so no
/// other one gets a state, neither as what was asked nor as help.
#[test]
fn the_reading_of_the_note_decides_what_was_heard() {
    let words = [
        ["魚", "さかな", "fish"],
        ["日本", "にほん", "Japan"],
        ["一日", "いちにち", "one day"],
        ["海岸", "かいがん", "coast"],
        ["花火", "はなび", "fireworks"],
        ["牛乳", "ぎゅうにゅう", "milk"],
    ];
    let rows = words.iter().map(|[word, reading, meaning]| {
        let sound = format!("[sound:{reading}.mp3]");
        vec![(*word).into(), (*reading).into(), (*meaning).into(), sound]
    });
    let mut made = deck(vec!["Word", "Kana", "Meaning", "Sound"], rows.collect());
    made.kinds[0].cards = vec![
        ("Listen", "{{Sound}}", "{{Meaning}}"),
        ("Read", "{{Word}}<br>{{Kana}}", "{{Meaning}}"),
    ];
    let review = one("basic").notes.iter().find_map(|note| {
        let mut all = note.cards.iter().flat_map(|card| &card.reviews);
        all.find(|review| review.ease == 3).cloned()
    });
    let review = review.unwrap();
    for (at, note) in made.notes.iter_mut().enumerate() {
        let at = at as i64 * 10;
        note.cards.push(note.cards[0].clone());
        for (ord, card) in note.cards.iter_mut().enumerate() {
            (card.id, card.ord) = (9_000 + at + ord as i64, ord);
            let mut review = review.clone();
            review.id += at * 86_400_000 + ord as i64 * 7_200_000;
            card.reviews = vec![review];
        }
    }
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    import(&runtime, &source);
    settled(&runtime);
    let answers = copied(profile.path());
    assert_eq!(answers.len(), 12);
    let states = states(profile.path());
    let mut named = BTreeSet::new();
    for answer in answers.values() {
        let card = answer["parts"][0]["raw"]["card"].as_i64().unwrap();
        let [word, reading, _] = words[(card - 9_000) as usize / 10];
        let mut links = Vec::new();
        match &answer["parts"][0]["need"] {
            Value::String(link) => links.push(link.clone()),
            need => links.extend(
                need["any"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|link| link.as_str().unwrap().to_owned()),
            ),
        }
        for shown in answer["scaffolds"].as_array().unwrap() {
            links.extend(shown["scaffold"]["gives"].as_object().unwrap().keys().cloned());
        }
        for link in links {
            if link.contains("heard/") || link.contains("reading/") {
                assert!(link.contains(&format!("/{reading}")), "{word}: {link}");
                named.insert((card % 10, word));
            }
        }
    }
    assert_eq!(named.len(), 12, "each card names the reading: {named:?}");
    let is_heard = |reading: &str| {
        let mut heard = states.keys().filter(|link| link.contains("heard/"));
        heard.any(|link| link.contains(&format!("/{reading}")))
    };
    for [_, reading, _] in words {
        assert!(is_heard(reading), "{reading}: {states:?}");
    }
    for reading in ["うお", "にっぽん", "いちじつ"] {
        assert!(!is_heard(reading), "{reading}: {states:?}");
    }
}

#[test]
fn another_field_works_out_the_same_history_anew_and_replaces_what_was_wrong() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("numbered");
    let source = stage(&runtime, &made);
    let layout = layouts(&runtime, &source).remove(0);
    let mut wrong = by_hand("numbered", &layout);
    wrong["columns"]["word"] = json!("English");
    wrong["columns"]["meaning"] = json!("Vocab");
    set_up(&runtime, &source, &layout, &wrong);
    import(&runtime, &source);
    settled(&runtime);
    let first = copied(profile.path());
    assert_eq!(first.len(), made.reviews());
    let layout = settled(&runtime).remove(0);
    set_up(
        &runtime,
        &Value::Null,
        &layout,
        &by_hand("numbered", &layout),
    );
    settled(&runtime);
    let second = copied(profile.path());
    assert_eq!(
        first.keys().collect::<Vec<_>>(),
        second.keys().collect::<Vec<_>>()
    );
    for (id, answer) in &second {
        let before = &first[id];
        assert_eq!(answer["origin"]["t"], before["origin"]["t"]);
        assert_eq!(answer["parts"][0]["raw"], before["parts"][0]["raw"]);
        assert_ne!(answer["parts"][0]["need"], before["parts"][0]["need"]);
    }
    let direct = tempfile::tempdir().unwrap();
    let other = open(direct.path(), &BOTH);
    let source = stage(&other, &made);
    confirm(&other, &source, |layout| by_hand("numbered", layout));
    import(&other, &source);
    settled(&other);
    let direct_answers = copied(direct.path());
    let same = second
        .iter()
        .all(|(id, answer)| meant(answer) == meant(&direct_answers[id]));
    assert!(same, "as if it had been set up right at once");
    assert_eq!(states(profile.path()), states(direct.path()));
}

#[test]
fn a_deck_that_is_left_out_proves_nothing_until_it_comes_back() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("shared");
    let source = stage(&runtime, &made);
    confirm(&runtime, &source, |layout| by_hand("shared", layout));
    import(&runtime, &source);
    let all = settled(&runtime);
    let (before, states_before) = (copied(profile.path()), states(profile.path()));
    let english = all
        .iter()
        .find(|one| deck_names(one) == ["Languages::English"])
        .unwrap();
    let mut setup = english["setup"].clone();
    setup["leftOut"] = json!(true);
    set_up(&runtime, &Value::Null, english, &setup);
    settled(&runtime);
    let without = states(profile.path());
    assert!(
        without.keys().all(|link| link.starts_with("ja:")),
        "{without:?}"
    );
    let japanese = states_before
        .iter()
        .filter(|(link, _)| link.starts_with("ja:"));
    assert!(japanese.eq(without.iter()), "the other deck is as it was");
    let after = copied(profile.path());
    assert_eq!(before.len(), after.len(), "every review is still there");
    assert!(after
        .iter()
        .all(|(id, one)| one["parts"][0]["raw"] == before[id]["parts"][0]["raw"]));

    setup["leftOut"] = json!(false);
    set_up(&runtime, &Value::Null, english, &setup);
    settled(&runtime);
    assert_eq!(states_before, states(profile.path()));

    // A deck that was left out from the start gets no cards.
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    let all = layouts(&runtime, &source);
    let english = all
        .iter()
        .find(|one| deck_names(one) == ["Languages::English"])
        .unwrap();
    let mut setup = english["setup"].clone();
    setup["leftOut"] = json!(true);
    set_up(&runtime, &source, english, &setup);
    confirm(&runtime, &source, |layout| by_hand("shared", layout));
    import(&runtime, &source);
    assert_eq!(words(profile.path()).len(), made.notes.len() / 2);
}

#[test]
fn a_language_without_a_package_waits_and_is_read_once_it_arrives() {
    let profile = tempfile::tempdir().unwrap();
    let made = few("numbered");
    {
        let runtime = open(profile.path(), &[ENGLISH]);
        let source = stage(&runtime, &made);
        let layout = layouts(&runtime, &source).remove(0);
        assert_eq!(layout["state"], "unsure", "{layout}");
        let mut setup = layout["setup"].clone();
        setup["language"] = json!({"packageId": null, "name": "Japanese"});
        let layout = set_up(&runtime, &source, &layout, &setup).remove(0);
        assert_eq!(layout["state"], "waiting", "{layout}");
        let tally = import(&runtime, &source);
        assert_eq!(tally["created"], 0);
        assert!(words(profile.path()).is_empty() && copied(profile.path()).is_empty());
    }
    let runtime = open(profile.path(), &BOTH);
    let layout = settled(&runtime).remove(0);
    assert_eq!(layout["setup"]["language"]["packageId"], JAPANESE);
    assert_eq!(layout["state"], "ready", "{layout}");
    let words = words(profile.path());
    assert_eq!(words.len(), made.notes.len(), "no second import");
    assert!(words.values().all(Option::is_some));
    assert_eq!(copied(profile.path()).len(), made.reviews());
}

#[test]
fn after_a_restore_waiting_notes_are_worked_out_and_a_file_from_before_is_gone() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("waiting.mlearnbackup");
    let made = few("numbered");
    let backup = |runtime: &RuntimeExecutor, kind: &str| {
        let command = json!({"kind": kind, "path": file});
        let done = reply(runtime, &json!({"type": "backup", "command": command}));
        assert_eq!(done["type"], "backup", "{done}");
    };
    {
        let runtime = open(&work.path().join("without"), &[ENGLISH]);
        let source = stage(&runtime, &made);
        let layout = layouts(&runtime, &source).remove(0);
        let mut setup = layout["setup"].clone();
        setup["language"] = json!({"packageId": null, "name": "Japanese"});
        set_up(&runtime, &source, &layout, &setup);
        import(&runtime, &source);
        backup(&runtime, "create");
    }
    let profile = work.path().join("with");
    let runtime = open(&profile, &BOTH);
    let staged = stage(&runtime, &few("numbered"));
    backup(&runtime, "restore");
    // Only the database is asked: a question about Anki would itself start the work.
    let until = Instant::now() + Duration::from_secs(240);
    while words(&profile).len() < made.notes.len() {
        assert!(Instant::now() < until, "the restored notes still wait");
        std::thread::sleep(Duration::from_millis(50));
    }
    let command = json!({"action": "import_rows", "source": staged, "offset": 0});
    let refused = reply(&runtime, &json!({"type": "exchange", "command": command}));
    assert_eq!(refused["failure"]["what"], "file", "{refused}");
}

#[test]
fn a_file_and_a_running_anki_give_the_same_answers() {
    let mut made = few("sides");
    let mut named = few("named");
    let cards = |made: &mut Collection, change: &mut dyn FnMut(&mut i64)| {
        let cards = made.notes.iter_mut().flat_map(|note| &mut note.cards);
        cards
            .flat_map(|card| &mut card.reviews)
            .for_each(|review| change(&mut review.id));
    };
    let mut used = BTreeSet::new();
    let mut only_once = |id: &mut i64| {
        while !used.insert(*id) {
            *id += 1;
        }
    };
    cards(&mut made, &mut only_once);
    cards(&mut named, &mut only_once);
    made.kinds.extend(named.kinds);
    made.decks.extend(named.decks.into_iter().skip(1));
    made.notes.extend(named.notes);
    made.media.extend(named.media);
    let right = |layout: &Value| {
        let is_named = layout["name"] != "Vocabulary";
        by_hand(if is_named { "named" } else { "sides" }, layout)
    };
    let (file, live) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let runtime = open(file.path(), &BOTH);
    let source = stage(&runtime, &made);
    let from_file = layouts(&runtime, &source);
    assert_eq!(from_file.len(), 3);
    confirm(&runtime, &source, right);
    import(&runtime, &source);
    settled(&runtime);

    // A phone refuses an address on itself, so the running Anki is asked by its other name.
    let (address, _) = serve(made.live());
    let port = address.rsplit(':').next().unwrap();
    let runtime = open(live.path(), &BOTH);
    let command = json!({"action": "save_anki", "commandId": "one", "expectedRevision": 0,
        "endpoint": format!("http://0.0.0.0:{port}"), "deck": "", "noteType": ""});
    exchange(&runtime, command);
    let source = pull(&runtime);
    assert_eq!(from_file, layouts(&runtime, &source), "one form for both");
    confirm(&runtime, &source, right);
    import(&runtime, &source);
    settled(&runtime);
    let (one, other) = (copied(file.path()), copied(live.path()));
    let keys: BTreeSet<_> = one
        .values()
        .map(|one| one["origin"]["key"].to_string())
        .collect();
    let silent = made.notes.iter().filter(|note| {
        let mine = format!("{}/", note.id);
        note.cards.iter().any(|card| !card.reviews.is_empty())
            && !keys.iter().any(|key| key.contains(&mine))
    });
    let silent: Vec<_> = silent.map(|note| (note.kind, &note.values)).collect();
    assert!(
        silent.is_empty(),
        "notes without an answer: {silent:?} of {from_file:?}"
    );
    assert_eq!(one.len(), made.reviews());
    for (id, answer) in &one {
        assert_eq!(Some(answer), other.get(id));
    }
    assert_eq!(one.len(), other.len());
    assert_eq!(states(file.path()), states(live.path()));
    assert_eq!(words(file.path()), words(live.path()));
}

#[test]
fn a_matched_word_is_in_anki_and_its_history_is_its_own() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &few("sides"));
    import(&runtime, &source);
    settled(&runtime);
    let target = expected()["japanese"]["橋|はし"].clone();
    let asked = json!({"type": "material_eligibility", "items": [{"packageId": JAPANESE, "itemId": target}]});
    let found = reply(&runtime, &asked);
    let stores = &found["items"][0]["externalStorage"];
    assert_eq!(stores[0]["label"], "Anki", "{found}");
    let store = ProfileStore::open_to_read(&profile.path().join("profile.sqlite3")).unwrap();
    let candidates = store.candidates().unwrap();
    let is_word =
        |one: &mlearn_storage::Candidate| format!("{one:?}").contains(target.as_str().unwrap());
    assert!(candidates.iter().any(is_word), "Review can ask it");
}

/// A reply has a fixed limit, and whoever has many note types still sees them all.
#[test]
fn many_wide_note_types_fit_in_one_reply() {
    let mut made = one("basic");
    let (kind, note) = (made.kinds.remove(0), made.notes[0].clone());
    made.notes.clear();
    for at in 0..80 {
        let fields = "ABCDEFGHIJKLMNOPQRST";
        made.kinds.push(anki_collections::Kind {
            id: kind.id + at,
            name: Box::leak(format!("Wide {at}").into_boxed_str()),
            fields: (0..fields.len()).map(|at| &fields[at..=at]).collect(),
            cards: vec![("Card 1", "{{A}}", "{{B}}")],
        });
        let mut note = note.clone();
        note.id += at;
        note.kind = kind.id + at;
        note.values = (0..20)
            .map(|field| format!("{field} {}", "long text ".repeat(40)))
            .collect();
        note.cards.truncate(1);
        note.cards[0].id += at;
        note.cards[0].reviews.clear();
        made.notes.push(note);
    }
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &[]);
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(found.len(), 80);
    let shown = found[0]["examples"][0][1].as_str().unwrap();
    assert!(shown.starts_with("1 long text"), "{shown}");
}

fn mark(profile: &Path) -> i64 {
    let store = ProfileStore::open_to_read(&profile.join("profile.sqlite3")).unwrap();
    store.candidate_mark().unwrap()
}

fn progress(runtime: &RuntimeExecutor) -> Value {
    let query = json!({"scope": null, "ability": null, "after": null});
    let found = reply(runtime, &json!({"type": "progress", "query": query}));
    assert_eq!(found["type"], "progress", "{found}");
    found["page"].clone()
}

/// Progress counts what the brain learns from, and what can be asked changes with every setup.
#[test]
fn progress_and_what_can_be_asked_follow_each_setup() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("shared");
    let source = stage(&runtime, &made);
    let empty = mark(profile.path());
    confirm(&runtime, &source, |layout| by_hand("shared", layout));
    import(&runtime, &source);
    let all = settled(&runtime);
    assert_eq!(progress(&runtime)["attempts"], made.reviews());
    let full = mark(profile.path());
    assert_ne!(empty, full);

    let english = all
        .iter()
        .find(|one| deck_names(one) == ["Languages::English"])
        .unwrap();
    let mut setup = english["setup"].clone();
    setup["leftOut"] = json!(true);
    set_up(&runtime, &Value::Null, english, &setup);
    settled(&runtime);
    let without = mark(profile.path());
    assert_ne!(full, without);
    let judged = copied(profile.path());
    let judged = judged
        .values()
        .filter(|one| one["parts"][0]["got"] != "unjudged");
    assert_eq!(progress(&runtime)["attempts"], judged.count());

    setup["leftOut"] = json!(false);
    set_up(&runtime, &Value::Null, english, &setup);
    settled(&runtime);
    assert_ne!(without, mark(profile.path()));
    assert_eq!(progress(&runtime)["attempts"], made.reviews());
}

/// One note type with its first field on the front.
fn deck(fields: Vec<&'static str>, rows: Vec<Vec<String>>) -> Collection {
    let mut made = one("basic");
    let (mut kind, note) = (made.kinds.remove(0), made.notes[0].clone());
    made.media.clear();
    kind.fields = fields;
    kind.cards.truncate(1);
    let front: &'static str = Box::leak(format!("{{{{{}}}}}", kind.fields[0]).into_boxed_str());
    kind.cards[0].1 = front;
    made.kinds = vec![kind];
    let notes = rows.into_iter().zip(0..).map(|(values, at)| {
        let mut note = note.clone();
        (note.id, note.values) = (note.id + at, values);
        note.cards.truncate(1);
        note.cards[0].id += at;
        note.cards[0].reviews.clear();
        note
    });
    made.notes = notes.collect();
    made
}

/// The columns of a list of words in the order of `take`, for its first `most` rows.
fn picked(list: &str, take: &[usize], most: usize) -> Vec<Vec<String>> {
    let rows = list.lines().take(most).map(|line| {
        let row: Vec<_> = line.split('|').collect();
        take.iter().map(|at| row[*at].to_owned()).collect()
    });
    rows.collect()
}

/// Notes about a language without a package that look like one that has a package. Whoever is asked
/// loses a moment; whoever is not gets a history of the wrong language.
#[test]
fn a_language_that_the_notes_do_not_tell_is_never_sure() {
    let shared = include_str!("support/anki_words/shared.txt");
    let translated = include_str!("support/anki_words/translated.txt");
    let borrowed = include_str!("support/anki_words/borrowed.txt");
    const FULL: [&str; 4] = ["Front", "Sound", "Back", "Example"];
    let cases = [
        (
            "simplified",
            deck(FULL[..3].into(), picked(shared, &[0, 2, 3], 10)),
        ),
        (
            "simplified, sentence",
            deck(FULL.into(), picked(shared, &[0, 2, 3, 4], 10)),
        ),
        (
            "traditional",
            deck(FULL[..3].into(), picked(shared, &[1, 2, 3], 10)),
        ),
        (
            "traditional, sentence",
            deck(FULL.into(), picked(shared, &[1, 2, 3, 4], 10)),
        ),
        (
            "characters and English only",
            deck(vec!["Front", "Back"], picked(shared, &[0, 3], 10)),
        ),
        (
            "characters, English, sentence",
            deck(
                vec!["Front", "Back", "Example"],
                picked(shared, &[0, 3, 4], 10),
            ),
        ),
        (
            "five of them",
            deck(FULL[..3].into(), picked(shared, &[0, 2, 3], 5)),
        ),
        (
            "five without a sound",
            deck(vec!["Front", "Back"], picked(shared, &[0, 3], 5)),
        ),
        (
            "translated",
            deck(vec!["Front", "Back"], picked(translated, &[0, 1], 10)),
        ),
        (
            "translated, sentence",
            deck(
                vec!["Front", "Example", "Back"],
                picked(translated, &[0, 2, 1], 10),
            ),
        ),
        (
            "the other way, sentence",
            deck(
                vec!["Front", "Back", "Example"],
                picked(translated, &[1, 0, 2], 10),
            ),
        ),
        (
            "five translated",
            deck(
                vec!["Front", "Example", "Back"],
                picked(translated, &[0, 2, 1], 5),
            ),
        ),
    ];
    // Words that Japanese shares, in the deck of a type that another deck uses for Japanese.
    let japanese = anki_collections::japanese();
    let rows = japanese.iter().take(10).map(|row| [row[0], row[2]]);
    let rows = rows.map(|row| row.map(str::to_owned).to_vec());
    let mut mixed = rows.collect::<Vec<_>>();
    mixed.extend(picked(shared, &[0, 3], 9));
    let mut mixed = deck(vec!["Front", "Back"], mixed);
    for note in &mut mixed.notes[10..] {
        note.cards[0].deck = 1;
    }
    let mut cases: Vec<_> = cases.map(|(name, made)| (name, made)).into();
    cases.push((
        "French that English shares",
        deck(vec!["Front", "Back"], picked(borrowed, &[0, 1], 10)),
    ));
    cases.push(("in a deck beside Japanese", mixed));
    let dutch = include_str!("support/anki_words/dutch.txt");
    let verbs = include_str!("support/anki_words/verbs.txt");
    let german = "Ufer|shore\nBrücke|bridge\nWald|forest\nInsel|island\nTreppe|stairs\nLöffel|spoon\nKissen|pillow\nSchatten|shadow";
    let two = || vec!["Front", "Back"];
    cases.push((
        "Dutch explained in English",
        deck(two(), picked(dutch, &[0, 1], 39)),
    ));
    cases.push(("five of Dutch", deck(two(), picked(dutch, &[0, 1], 5))));
    let capitals = picked(dutch, &[0, 1], 39).into_iter();
    let capitals = capitals.map(|row| row.iter().map(|text| text.to_uppercase()).collect());
    cases.push(("Dutch in capitals", deck(two(), capitals.collect())));
    cases.push(("pinyin first", deck(two(), picked(shared, &[2, 3], 10))));
    cases.push(("German", deck(two(), picked(german, &[0, 1], 8))));
    cases.push(("French", deck(two(), picked(translated, &[1, 0], 10))));
    let gaps = picked(translated, &[2], 10).into_iter();
    let gaps = gaps.map(|row| vec![row[0].replacen("The ", "The {{c1::", 1) + "}}"]);
    cases.push(("text with a gap", deck(vec!["Text"], gaps.collect())));
    let mut halves = picked(dutch, &[0, 1], 12);
    halves.extend(picked(german, &[0, 1], 8));
    cases.push(("changed halfway", deck(two(), halves)));
    let both = vec!["English", "Japanese", "Sentence", "Translation"];
    cases.push((
        "Japanese verbs with English first",
        deck(both, picked(verbs, &[0, 1, 2, 3], 12)),
    ));
    let mut wrong = Vec::new();
    for packages in [&BOTH[..], &[JAPANESE], &[ENGLISH]] {
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path(), packages);
        for (name, made) in &cases {
            let source = stage(&runtime, made);
            for layout in layouts(&runtime, &source) {
                println!(
                    "{name} with {packages:?}: {} {} {}",
                    layout["groups"], layout["setup"]["language"], layout["findings"]
                );
                // Only that other deck is Japanese, and it is no more than its own notes.
                let is_japanese = deck_names(&layout) == ["Everything"]
                    && layout["rows"] == 10
                    && layout["setup"]["language"]["packageId"] == JAPANESE;
                let is_sure = layout["findings"][0]["sure"] == true || layout["importable"] == true;
                if is_sure && !is_japanese {
                    wrong.push(format!("{name} with {packages:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "sure and wrong: {wrong:?}");
}

/// Nothing is taken in here, so what one deck is does not depend on the one before.
#[test]
fn a_deck_is_sure_with_a_proof_and_the_reason_is_true_without_one() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    a_sentence_with_another_form_of_the_word_proves_it(&runtime);
    nothing_is_called_unread_that_an_installed_language_reads(&runtime);
    five_notes_are_sure_only_if_the_dictionary_confirms_them(&runtime);
}

/// A word stands in a sentence in another form, and only its language knows that it is the same one.
fn a_sentence_with_another_form_of_the_word_proves_it(runtime: &RuntimeExecutor) {
    let verbs = include_str!("support/anki_words/verbs.txt");
    let made = deck(
        vec!["Word", "Meaning", "Sentence"],
        picked(verbs, &[1, 0, 2], 12),
    );
    let source = stage(runtime, &made);
    let layout = layouts(runtime, &source).remove(0);
    assert_eq!(
        layout["setup"]["language"]["packageId"], JAPANESE,
        "{layout}"
    );
    assert_eq!(
        layout["setup"]["columns"]["sentence"], "Sentence",
        "{layout}"
    );
    assert_eq!(layout["findings"][5]["reason"], "holds_word", "{layout}");
    assert_eq!(layout["state"], "ready", "{layout}");
}

/// "No installed language could read this" is only said where it is true.
fn nothing_is_called_unread_that_an_installed_language_reads(runtime: &RuntimeExecutor) {
    let verbs = include_str!("support/anki_words/verbs.txt");
    let names = vec!["English", "Japanese", "Sentence", "Translation"];
    let source = stage(runtime, &deck(names, picked(verbs, &[0, 1, 2, 3], 12)));
    let layout = layouts(runtime, &source).remove(0);
    let mut findings = layout["findings"].as_array().unwrap().iter();
    assert!(findings.all(|one| one["reason"] != "unread"), "{layout}");
}

/// Two decks of one note type, the second one under its own name.
fn beside(names: [&'static str; 2], mut one: Collection, other: Collection) -> Collection {
    one.decks = vec![(1, names[0]), (2, names[1])];
    for note in &mut one.notes {
        note.cards[0].deck = 1;
    }
    for mut note in other.notes {
        (note.id, note.cards[0].id) = (note.id + 500_000, note.cards[0].id + 500_000);
        note.cards[0].deck = 2;
        one.notes.push(note);
    }
    one
}

fn deck_names(layout: &Value) -> Vec<&str> {
    let decks = layout["groups"].as_array().into_iter().flatten();
    decks.map(|deck| deck["name"].as_str().unwrap()).collect()
}

fn of_deck<'a>(layouts: &'a [Value], name: &str) -> &'a Value {
    let mut mine = layouts.iter().filter(|layout| deck_names(layout) == [name]);
    mine.next()
        .unwrap_or_else(|| panic!("{name} has a row of its own: {layouts:?}"))
}

/// Nobody can read either deck, so nothing says that they are alike.
#[test]
fn decks_that_nobody_can_read_are_set_up_one_by_one() {
    let german =
        "Ufer|shore\nBrücke|bridge\nWald|forest\nInsel|island\nTreppe|stairs\nLöffel|spoon";
    let italian = "cane|dog\ngatto|cat\nponte|bridge\nsedia|chair\nchiave|key\nfinestra|window";
    let two = || vec!["Front", "Back"];
    let made = beside(
        ["Deutsch", "Italiano"],
        deck(two(), picked(german, &[0, 1], 6)),
        deck(two(), picked(italian, &[0, 1], 6)),
    );
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(found.len(), 2, "{found:?}");
    let german = of_deck(&found, "Deutsch");
    let mut setup = german["setup"].clone();
    setup["language"] = json!({"packageId": null, "name": "German"});
    let found = set_up(&runtime, &source, german, &setup);
    assert_eq!(of_deck(&found, "Deutsch")["state"], "waiting");
    let italian = of_deck(&found, "Italiano");
    assert_eq!(italian["setup"]["language"], Value::Null);
    let mut setup = italian["setup"].clone();
    setup["leftOut"] = json!(true);
    let found = set_up(&runtime, &source, italian, &setup);
    assert_eq!(of_deck(&found, "Italiano")["state"], "left_out");
    assert_eq!(of_deck(&found, "Deutsch")["state"], "waiting");
    // What was said stays with its deck once the notes are here.
    import(&runtime, &source);
    let kept = settled(&runtime);
    assert_eq!(of_deck(&kept, "Italiano")["state"], "left_out");
    assert_eq!(of_deck(&kept, "Deutsch")["state"], "waiting");
}

#[test]
fn decks_that_are_read_alike_are_one_row_until_one_of_them_differs() {
    let two = || vec!["Front", "Back"];
    let rows: Vec<Vec<String>> = anki_collections::english()
        .iter()
        .map(|row| vec![row[0].to_owned(), row[2].to_owned()])
        .collect();
    let made = beside(
        ["Home", "Work"],
        deck(two(), rows[..40].to_vec()),
        deck(two(), rows[40..80].to_vec()),
    );
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(deck_names(&found[0]), ["Home", "Work"]);
    assert_eq!(found[0]["state"], "ready");
    let split = json!({"action": "split_imported", "source": source, "kind": found[0]["kind"],
        "groups": found[0]["groups"].as_array().unwrap().iter().map(|deck| deck["id"].clone()).collect::<Vec<_>>()});
    let found = exchange(&runtime, split)["sets"]["sets"].clone();
    let found = found.as_array().unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    let work = of_deck(found, "Work");
    let mut setup = work["setup"].clone();
    setup["leftOut"] = json!(true);
    let found = set_up(&runtime, &source, work, &setup);
    assert_eq!(of_deck(&found, "Work")["state"], "left_out");
    assert_eq!(of_deck(&found, "Home")["state"], "ready");
    assert_eq!(import(&runtime, &source)["created"], 40);
    settled(&runtime);
}

/// Several collections as one file. Each keeps a note type and a deck of its own, under this name.
fn together(parts: Vec<(&'static str, Collection)>) -> Collection {
    let mut parts = parts.into_iter().zip(0..).map(|((name, mut part), at)| {
        part.kinds[0].id += at;
        part.kinds[0].name = name;
        part.decks = vec![(at + 1, name)];
        for note in &mut part.notes {
            note.id += at * 500_000;
            note.kind = part.kinds[0].id;
            note.cards[0].id += at * 500_000;
            note.cards[0].deck = at + 1;
        }
        part
    });
    let mut all = parts.next().unwrap();
    for part in parts {
        all.kinds.extend(part.kinds);
        all.decks.extend(part.decks);
        all.notes.extend(part.notes);
    }
    all
}

/// The first Japanese words with their readings and meanings, which is surely read.
fn sure(count: usize) -> Collection {
    let words = anki_collections::japanese();
    let rows = words.iter().take(count);
    let rows = rows.map(|row| row[..3].iter().map(ToString::to_string).collect());
    deck(vec!["Word", "Reading", "Meaning"], rows.collect())
}

const COMMON: &str = "run set take make go get break play hold pass work carry see strike light support \
    check keep turn fall right order heavy give catch cut clear draw head line";

/// The most common words have by far the most meanings. They cost no other deck anything, and come in.
#[test]
fn common_words_are_read_like_all_others() {
    let words = anki_collections::japanese();
    let common = COMMON.split_whitespace().zip(&words);
    let common: Vec<_> = common
        .map(|(word, row)| vec![word.to_owned(), row[0].to_owned()])
        .collect();
    let made = together(vec![
        ("Verbs", deck(vec!["Front", "Back"], common)),
        ("Japanese", sure(40)),
    ]);
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(of_deck(&found, "Japanese")["state"], "ready");
    for _ in 0..2 {
        confirm(&runtime, &source, |_| {
            json!({"leftOut": false, "language": {"packageId": ENGLISH, "name": "English"},
                "columns": {"word": "Front", "reading": null, "meaning": "Back", "sound": null, "sentence": null}})
        });
    }
    assert_eq!(import(&runtime, &source)["created"], made.notes.len());
    settled(&runtime);
    let words = words_of(profile.path(), "wordnet:");
    assert_eq!(words, COMMON.split_whitespace().count(), "each is found");

    // The words that cost each package the most fit in one call too.
    let english = ["break", "take", "get", "hold", "make", "go", "run", "pass"];
    let japanese = [
        "そうそう", "たつ", "と", "あがる", "とる", "さす", "に", "かける",
    ];
    let sentence = "Working, playing, carrying, seeing, striking, lighting, supporting, checking, keeping \
        and turning it, they were falling.";
    let long = "それはそうとあがるときにとるものをさすとつくのでかけるにおうきゅうなひとがたつ。";
    let note = |form: &str, text: &str| {
        json!({"form": form, "sound": "", "meaning": "something nobody ever wrote about it", "text": text})
    };
    let sentences = |words: &[&str]| -> Vec<String> {
        let line = |at: usize| (0..5).map(|step| format!("{}s ", words[(at + step) % 8])).collect();
        (0..24).map(line).collect()
    };
    for (package, call, input) in [
        (ENGLISH, "match", json!({"notes": english.map(|word| note(word, sentence))})),
        (ENGLISH, "sample", json!({"values": sentences(&english)})),
        (JAPANESE, "match", json!({"notes": japanese.map(|word| note(word, ""))})),
        (JAPANESE, "sample", json!({"values": vec![long.repeat(2); 24]})),
        // Texts that are no word and begin like as many as possible.
        (ENGLISH, "typed", json!({"text": "straingtht"})),
        (ENGLISH, "typed", json!({"text": "sxt"})),
        (JAPANESE, "typed", json!({"text": "しょうかぬ"})),
        (JAPANESE, "typed", json!({"text": "こうしょうかいく"})),
    ] {
        let request = json!({"type": "invoke_plugin", "packageId": package, "capability": call, "input": input});
        let found = reply(&runtime, &request);
        assert_eq!(found["type"], "plugin_result", "{package} {call}: {found}");
    }
}

/// How many notes became a word of the dictionary with this prefix.
fn words_of(profile: &Path, prefix: &str) -> usize {
    let words = words(profile).into_values().flatten();
    words.filter(|word| word.starts_with(prefix)).count()
}

const STUB: &str = "example.stub";

/// A package that reads nothing, refuses every sample with a "#" in it, and every match.
fn stub(described: &Value) -> BundledPackage {
    let writing = &described["writing"];
    let mut described = described.clone();
    described["label"] = json!("Stub");
    let described = described.to_string().replace(ENGLISH, STUB);
    let replies = [
        format!(r#"{{"ok":true,"value":{described}}}"#),
        r#"{"ok":true,"value":{"words":0,"sounds":0,"texts":0,"own":0}}"#.to_owned(),
        r#"{"ok":false,"error":"The stub reads nothing"}"#.to_owned(),
    ];
    let mut start = 1024;
    let (mut data, mut spans) = (String::new(), Vec::new());
    for reply in &replies {
        let bytes: String = reply.bytes().map(|byte| format!("\\{byte:02x}")).collect();
        data += &format!("(data (i32.const {start}) \"{bytes}\")\n");
        spans.push((start as u64) << 32 | reply.len() as u64);
        start += reply.len().next_multiple_of(8);
    }
    let [describe, sample, refuse] = spans[..] else {
        unreachable!()
    };
    // The name of the call begins at byte 15 of what it is given.
    let code = wat::parse_str(format!(
        r#"(module (memory (export "memory") 32) {data}
        (func (export "mlearn_abi_version") (result i32) i32.const 6)
        (func (export "mlearn_alloc") (param i32) (result i32) i32.const 1048576)
        (func (export "mlearn_dealloc") (param i32 i32))
        (func (export "mlearn_call") (param $at i32) (param $length i32) (result i64) (local $call i32)
            (local.set $call (i32.load8_u offset=15 (local.get $at)))
            (if (i32.eq (local.get $call) (i32.const {})) (then (return (i64.const {describe}))))
            (if (i32.ne (local.get $call) (i32.const {})) (then (return (i64.const {refuse}))))
            (loop $next
                (if (i32.eq (i32.load8_u (local.get $at)) (i32.const {}))
                    (then (return (i64.const {refuse}))))
                (local.set $at (i32.add (local.get $at) (i32.const 1)))
                (br_if $next (local.tee $length (i32.sub (local.get $length) (i32.const 1)))))
            i64.const {sample}))"#,
        b'd', b's', b'#',
    ));
    let code = code.unwrap();
    let hash = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(&code))
    };
    let manifest = json!({"id": STUB, "displayName": "Stub", "version": "1", "abiVersion": 6,
        "writing": writing, "letters": "AZaz",
        "capabilities": ["describe", "links", "read", "ask", "check", "sample", "match"], "assets": {},
        "code": {"path": format!("modules/{hash}.wasm"), "sha256": hash, "byteLength": code.len()}});
    BundledPackage {
        manifest: serde_json::from_value(manifest).unwrap(),
        assets: BTreeMap::new(),
        code,
    }
}

/// One deck cannot be read at all and one cannot be worked out. Both are rows like any other, and
/// neither the list, nor the import, nor the background leaves the third one out because of them.
#[test]
fn a_deck_that_a_package_fails_on_stops_no_other_deck() {
    let profile = tempfile::tempdir().unwrap();
    let described = {
        let runtime = open(profile.path(), &[ENGLISH]);
        let request = json!({"type": "invoke_plugin", "packageId": ENGLISH, "capability": "describe", "input": null});
        reply(&runtime, &request)["output"].clone()
    };
    let profile = tempfile::tempdir().unwrap();
    let plugins = bundled(&BOTH).chain([stub(&described)]).collect();
    let runtime = open_with(profile.path(), plugins);
    let rows = |sign: &str| -> Vec<Vec<String>> {
        let rows = (0..6).map(|at| vec![format!("{sign}zuv{at}"), format!("qaxu{at}")]);
        rows.collect()
    };
    let two = || vec!["Front", "Back"];
    let made = together(vec![
        ("Refused", deck(two(), rows("#"))),
        ("Unmatched", deck(two(), rows(""))),
        ("Japanese", sure(12)),
    ]);
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(of_deck(&found, "Japanese")["state"], "ready");
    let refused = of_deck(&found, "Refused");
    assert_eq!(refused["state"], "unsure", "{refused}");
    let mut setup = refused["setup"].clone();
    setup["leftOut"] = json!(true);
    let found = set_up(&runtime, &source, refused, &setup);
    assert_eq!(of_deck(&found, "Refused")["state"], "left_out");

    let setup = json!({"leftOut": false, "language": {"packageId": STUB, "name": "Stub"},
        "columns": {"word": "Front", "reading": null, "meaning": "Back", "sound": null, "sentence": null}});
    let chosen = |source: &Value, mut found: Vec<Value>| {
        for _ in 0..2 {
            found = set_up(&runtime, source, of_deck(&found, "Unmatched"), &setup);
        }
        found
    };
    let found = chosen(&source, found);
    assert_eq!(of_deck(&found, "Unmatched")["importable"], true);
    assert_eq!(import(&runtime, &source)["created"], 12);
    let kept = settled(&runtime);
    assert_eq!(of_deck(&kept, "Unmatched")["state"], "unsure", "it is asked about again");

    // The same in the background, where the deck that fails comes first.
    chosen(&Value::Null, kept.clone());
    let japanese = of_deck(&kept, "Japanese");
    let mut setup = japanese["setup"].clone();
    setup["leftOut"] = json!(true);
    set_up(&runtime, &Value::Null, japanese, &setup);
    let kept = settled(&runtime);
    assert_eq!(of_deck(&kept, "Unmatched")["state"], "unsure");
    let sql = "SELECT count(*) FROM materials WHERE excluded=1";
    let out: i64 = database(profile.path())
        .query_row(sql, [], |row| row.get(0))
        .unwrap();
    assert_eq!(out, 12, "the Japanese deck was worked out");
}

/// What the learner said about one deck is no proof for another one of its type. It is asked about with
/// that setup filled in, under its own name, and one tap is enough.
#[test]
fn a_small_deck_of_a_type_that_was_set_up_is_asked_about_with_that_setup() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let two = || vec!["Front", "Back"];
    let english = anki_collections::english();
    // Explained in Japanese, so nobody but the learner says which of the two is learned.
    let rows = english.iter().take(35);
    let rows = rows.map(|row| vec![row[0].to_owned(), row[3].to_owned()]);
    let mut big = deck(two(), rows.collect());
    big.decks = vec![(1, "English")];
    for note in &mut big.notes {
        note.cards[0].deck = 1;
    }
    let source = stage(&runtime, &big);
    let first = layouts(&runtime, &source).remove(0);
    assert_eq!(first["importable"], false, "{first}");
    let setup = json!({"leftOut": false, "language": {"packageId": ENGLISH, "name": "English"},
        "columns": {"word": "Front", "reading": null, "meaning": "Back", "sound": null, "sentence": null, "picture": null}});
    for _ in 0..2 {
        confirm(&runtime, &source, |_| setup.clone());
    }
    assert_eq!(import(&runtime, &source)["created"], 35);
    settled(&runtime);

    let shared = "Gift|something that kills you\nWinter|the cold season\n\
        Hand|the part at the end of the arm\nWind|air that moves";
    let german = "Ufer|shore\nBrücke|bridge\nWald|forest";
    let mut made = together(vec![
        ("English", big),
        ("Deutsch", deck(two(), picked(shared, &[0, 1], 4))),
        ("Andere", deck(two(), picked(german, &[0, 1], 3))),
    ]);
    let kind = made.kinds[0].id;
    made.kinds.truncate(1);
    for note in &mut made.notes {
        note.kind = kind;
    }
    let source = stage(&runtime, &made);
    let found = layouts(&runtime, &source);
    assert_eq!(of_deck(&found, "English")["state"], "ready");
    for name in ["Deutsch", "Andere"] {
        let small = of_deck(&found, name);
        assert_eq!(small["state"], "unsure", "{small}");
        assert_eq!(small["importable"], false, "{small}");
        assert_eq!(small["setup"], setup, "{small}");
        assert_eq!(small["findings"][0]["reason"], "few", "{small}");
    }
    let said = import(&runtime, &source);
    assert_eq!(said["created"], 0, "nothing comes in before the answer");
    settled(&runtime);

    // One tap for one of them says nothing about the other.
    let source = stage(&runtime, &made);
    let small = of_deck(&found, "Deutsch");
    let found = set_up(&runtime, &source, small, &small["setup"]);
    assert_eq!(of_deck(&found, "Deutsch")["state"], "ready");
    assert_eq!(of_deck(&found, "Andere")["state"], "unsure");
}

/// mLearn knows what it sent, so nothing is asked about it, whichever deck it was sent to.
#[test]
fn an_item_sent_to_another_deck_of_a_type_comes_back_without_a_question() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let rows = anki_collections::english().into_iter().take(40);
    let rows = rows.map(|row| vec![row[0].to_owned(), row[2].to_owned()]);
    let mut made = deck(vec!["Front", "Back"], rows.collect());
    made.decks = vec![(1, "Words"), (2, "Mine")];
    for note in &mut made.notes {
        note.cards[0].deck = 1;
    }
    let source = stage(&runtime, &made);
    assert_eq!(layouts(&runtime, &source)[0]["state"], "ready");
    import(&runtime, &source);
    settled(&runtime);
    create(&runtime, "pebble", "a small round stone");

    let kind = made.kinds[0].name;
    let (address, live) = serve(made.live());
    let port = address.rsplit(':').next().unwrap();
    let command = json!({"action": "save_anki", "commandId": "one", "expectedRevision": 0,
        "endpoint": format!("http://0.0.0.0:{port}"), "deck": "Mine", "noteType": kind});
    exchange(&runtime, command);
    let sent = exchange(&runtime, json!({"action": "send_to_anki", "after": null}));
    assert_eq!(sent["sent"]["sent"], 1, "{sent}");
    let source = pull(&runtime);
    let found = layouts(&runtime, &source);
    let mine = found.iter().find(|one| deck_names(one).contains(&"Mine"));
    assert_eq!(mine.unwrap()["state"], "ready", "{found:?}");
    assert_eq!(import(&runtime, &source)["created"], 0);

    // Another note beside it is not from here, so now somebody has to say what the deck is.
    settled(&runtime);
    {
        let mut live = live.lock().unwrap();
        let id = 1_900_000_000_000_i64;
        let mut note = live["notes"].as_array().unwrap().last().unwrap().clone();
        (note["noteId"], note["cards"]) = (json!(id), json!([id]));
        note["fields"]["Front"]["value"] = json!("Gift");
        let mut card = live["cards"].as_array().unwrap().last().unwrap().clone();
        (card["cardId"], card["note"]) = (json!(id), json!(id));
        live["notes"].as_array_mut().unwrap().push(note);
        live["cards"].as_array_mut().unwrap().push(card);
    }
    let source = pull(&runtime);
    let found = layouts(&runtime, &source);
    let mine = of_deck(&found, "Mine");
    assert_eq!(mine["state"], "unsure", "{found:?}");
    assert_eq!(mine["setup"]["language"]["packageId"], ENGLISH);
}

/// Gets every note of the running Anki and gives the name they are staged under.
fn pull(runtime: &RuntimeExecutor) -> Value {
    let (mut offset, mut source) = (json!(0), Value::Null);
    while !offset.is_null() {
        let step = exchange(runtime, json!({"action": "pull_anki", "offset": offset}));
        offset = step["progress"]["next"].clone();
        source = step["progress"]["source"].clone();
    }
    source
}

/// Nobody has to say when a card changed its front: a review keeps the one it was first read with, and
/// the help that front gave. Only what comes with the new front counts for the new one.
#[test]
fn a_changed_front_counts_only_for_the_reviews_that_come_with_it() {
    const DAY: i64 = 86_400_000;
    let shown = |mut made: Collection, front: &'static str, eases: &[i64]| {
        made.kinds[0].cards[0].1 = front;
        for (at, note) in made.notes.iter_mut().enumerate() {
            let reviews = eases.iter().zip(1..).map(|(ease, day)| anki_collections::Review {
                id: 1_700_000_000_000 + at as i64 + day * DAY,
                ease: *ease,
                interval: 1,
                ms: 3_000,
            });
            note.cards[0].reviews = reviews.collect();
        }
        made
    };
    let with = |front, eases: &[i64]| shown(sure(12), front, eases);
    let (word, meaning) = ("{{Word}}", "{{Meaning}}");
    for is_live in [false, true] {
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path(), &BOTH);
        let (address, live) = serve(with(word, &[]).live());
        let port = address.rsplit(':').next().unwrap();
        let command = json!({"action": "save_anki", "commandId": "one", "expectedRevision": 0,
            "endpoint": format!("http://0.0.0.0:{port}"), "deck": "", "noteType": ""});
        exchange(&runtime, command);
        let take = |made: &Collection| {
            let source = if is_live {
                *live.lock().unwrap() = made.live();
                pull(&runtime)
            } else {
                stage(&runtime, made)
            };
            import(&runtime, &source);
            settled(&runtime);
            copied(profile.path())
        };
        let first = take(&with(word, &[3, 3]));
        assert_eq!(first.len(), 24);
        let all = take(&with(meaning, &[3, 3, 1, 1]));
        assert_eq!(all.len(), 48);
        let states_now = states(profile.path());
        let (mut read, mut found) = (0, 0);
        for (id, answer) in &all {
            if let Some(before) = first.get(id) {
                assert_eq!(meant(answer), meant(before));
            }
            // Where nobody can tell the meaning, no link has a state.
            let Some(link) = answer["parts"][0]["need"].as_str() else {
                continue;
            };
            let state = if first.contains_key(id) {
                read += 1;
                assert!(link.ends_with(">sense"), "{answer}");
                "inferred_known"
            } else {
                found += 1;
                assert!(link.ends_with(">form"), "{answer}");
                "inferred_unknown"
            };
            assert_eq!(states_now.get(link).map(String::as_str), Some(state), "{link}");
        }
        assert!(read > 0 && found > 0);

        // What Anki was like before says nothing new.
        assert!(take(&with(word, &[3, 3])) == all);
        assert_eq!(states(profile.path()), states_now);

        // Another setup reads all of them anew, each with its own front.
        let layout = settled(&runtime).remove(0);
        let mut setup = layout["setup"].clone();
        setup["columns"]["meaning"] = Value::Null;
        let layout = set_up(&runtime, &Value::Null, &layout, &setup).remove(0);
        settled(&runtime);
        for (id, answer) in copied(profile.path()) {
            assert_eq!(answer["cue"], all[&id]["cue"]);
        }
        setup["columns"]["meaning"] = json!("Meaning");
        set_up(&runtime, &Value::Null, &layout, &setup);
        settled(&runtime);
        let again = copied(profile.path());
        assert!(again.iter().all(|(id, answer)| meant(answer) == meant(&all[id])));

        // The front of another type, with other words, held the answer. That it does not any more proves
        // nothing about what was answered then.
        let before = states(profile.path());
        for front in ["{{Word}}<br>{{Meaning}}", word] {
            let mut made = sure(24);
            made.notes.drain(..12);
            let mut made = shown(made, front, &[3, 3]);
            made.kinds[0].id += 1;
            for note in &mut made.notes {
                (note.id, note.kind) = (note.id + 500_000, made.kinds[0].id);
                note.cards[0].id += 500_000;
            }
            assert_eq!(take(&made).len(), 72);
            assert_eq!(states(profile.path()), before, "{front}");
        }
    }
}

/// Both profiles give each other what the other one misses, as two paired devices do.
fn sync(one: &Path, other: &Path) {
    let key = [7u8; 32];
    let id = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(key))
    };
    let mut stores =
        [one, other].map(|root| ProfileStore::open(&root.join("profile.sqlite3")).unwrap());
    for (at, store) in stores.iter().enumerate() {
        if store.device_key(&id).is_err() {
            store.pair_device(&id, &key, at == 1).unwrap();
        }
    }
    for from in [0, 1] {
        loop {
            let (end, batch) = stores[from].device_batch(&id, false).unwrap();
            if batch.is_empty() {
                break;
            }
            for entry in &batch {
                stores[1 - from].receive_entry(&id, entry).unwrap();
            }
            stores[from].acknowledge_device(&id, end).unwrap();
        }
    }
    for store in &mut stores {
        store.device_synced(&id).unwrap();
    }
}

/// How many copied answers still say something.
fn counted(profile: &Path) -> usize {
    let answers = copied(profile);
    let judged = answers.values().filter(|answer| {
        let mut parts = answer["parts"].as_array().unwrap().iter();
        parts.any(|part| part["got"] != "unjudged")
    });
    judged.count()
}

/// A setup is a decision of the learner. The later one counts on both devices and for all notes
/// alike, and both screens say what is really counted.
#[test]
fn what_the_learner_decided_about_a_deck_holds_on_the_other_device() {
    let made = few("numbered");
    let profiles = [(); 2].map(|()| tempfile::tempdir().unwrap());
    let runtimes = [0, 1].map(|at| open(profiles[at].path(), &BOTH));
    for runtime in &runtimes {
        let source = stage(runtime, &made);
        import(runtime, &source);
        settled(runtime);
    }
    let all = made.reviews();
    let same = |state: &str, count: usize, why: &str| {
        sync(profiles[0].path(), profiles[1].path());
        for (at, runtime) in runtimes.iter().enumerate() {
            let layout = settled(runtime).remove(0);
            assert_eq!(layout["state"], state, "{why}, device {at}: {layout}");
            assert_eq!(counted(profiles[at].path()), count, "{why}, device {at}");
        }
        // What each of them worked out by itself is the same.
        sync(profiles[0].path(), profiles[1].path());
        let copies = profiles.each_ref().map(|profile| copied(profile.path()));
        assert!(copies[0] == copies[1], "{why}");
    };
    same("ready", all, "at the start");
    let change = |at: usize, change: &dyn Fn(&mut Value)| {
        let layout = settled(&runtimes[at]).remove(0);
        let mut setup = layout["setup"].clone();
        change(&mut setup);
        set_up(&runtimes[at], &Value::Null, &layout, &setup);
        settled(&runtimes[at]);
    };
    change(0, &|setup| setup["leftOut"] = json!(true));
    same("left_out", 0, "left out on the first");
    // The same unchanged file on the other device is no new decision.
    let source = stage(&runtimes[1], &made);
    assert_eq!(layouts(&runtimes[1], &source)[0]["state"], "left_out");
    import(&runtimes[1], &source);
    same("left_out", 0, "the same file again");
    change(1, &|setup| setup["leftOut"] = json!(false));
    same("ready", all, "taken back on the second");
    // Both change it before they speak. The later one holds for every note.
    change(0, &|setup| setup["columns"]["meaning"] = Value::Null);
    change(1, &|setup| setup["leftOut"] = json!(true));
    same("left_out", 0, "changed apart");
}

/// Anki writes the reading into the word where its cards use the furigana filters, and as <ruby>.
#[test]
fn a_reading_inside_the_word_is_read_as_one() {
    let words = anki_collections::japanese();
    let words = words.iter().filter(|row| row[0] != row[1]).take(12);
    let words: Vec<_> = words.collect();
    let written = |ruby: bool| {
        let rows = words.iter().map(|row| {
            let word = if ruby {
                format!(
                    "<ruby>{}<rp>(</rp><rt>{}</rt><rp>)</rp></ruby>",
                    row[0], row[1]
                )
            } else {
                format!(" {}[{}]", row[0], row[1])
            };
            vec![word, row[2].to_owned()]
        });
        rows.collect::<Vec<_>>()
    };
    for (name, ruby, front) in [
        ("furigana", false, "{{furigana:Word}}"),
        ("only the word shows", false, "{{kanji:Word}}"),
        ("ruby", true, "{{Word}}"),
    ] {
        let mut made = deck(vec!["Word", "Meaning"], written(ruby));
        made.kinds[0].cards[0].1 = front;
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path(), &BOTH);
        let source = stage(&runtime, &made);
        let layout = layouts(&runtime, &source).remove(0);
        assert_eq!(layout["state"], "ready", "{name}: {layout}");
        import(&runtime, &source);
        let db = database(profile.path());
        let sql =
            "SELECT count(*) FROM materials WHERE content->>'$.phrase'=?1 AND item_id IS NOT NULL
            AND id IN (SELECT material_id FROM exchange_origins)";
        for row in &words {
            let found: i64 = db.query_row(sql, [row[0]], |row| row.get(0)).unwrap();
            // One spelling can be two words.
            let wanted = words.iter().filter(|other| other[0] == row[0]).count();
            assert_eq!(found, wanted as i64, "{name}: {}", row[0]);
        }
    }
}

/// Nobody knows whether a hint on the front was opened, so the history does not say that there was
/// no help.
#[test]
fn a_hint_on_the_front_leaves_the_help_open() {
    let mut made = few("sides");
    made.kinds[0].cards.truncate(1);
    made.kinds[0].cards[0].1 = "{{Expression}}{{hint:Meaning}}";
    for note in &mut made.notes {
        note.cards.truncate(1);
    }
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &made);
    import(&runtime, &source);
    settled(&runtime);
    let answers = copied(profile.path());
    assert_eq!(answers.len(), made.reviews());
    for answer in answers.values() {
        assert!(answer.get("scaffolds").is_none(), "{answer}");
    }
    // So they set no state, however many of them were right.
    assert_eq!(states(profile.path()), BTreeMap::new());
}

/// Five notes are the fewest that can be sure, and only if the dictionary confirms them.
fn five_notes_are_sure_only_if_the_dictionary_confirms_them(runtime: &RuntimeExecutor) {
    let words = anki_collections::japanese();
    let rows = |count: usize| {
        let rows = words.iter().take(count);
        rows.map(|row| row[..3].iter().map(ToString::to_string).collect())
            .collect::<Vec<_>>()
    };
    for (count, state) in [(4, "unsure"), (5, "ready")] {
        let source = stage(runtime, &deck(vec!["A", "B", "C"], rows(count)));
        let layout = layouts(runtime, &source).remove(0);
        println!("{count}: {layout}");
        assert_eq!(layout["state"], state, "{count}");
    }
}

fn finding<'a>(layout: &'a Value, part: &str) -> &'a Value {
    let mut all = layout["findings"].as_array().unwrap().iter();
    all.find(|one| one["part"] == part).unwrap()
}

/// More words than are looked at closely, so that most notes are never in the sample.
fn many_words() -> Vec<Vec<String>> {
    let words = anki_collections::japanese();
    let rows = words.iter().cycle().take(words.len().max(300));
    rows.map(|row| row[..3].iter().map(ToString::to_string).collect())
        .collect()
}

const DRAWING: &str = "<svg viewBox=\"0 0 9 9\"><path d=\"M0 9L9 0\"/></svg>";

/// One drawing in one word of many, in a note that no sample holds. Nobody here knows what it says.
#[test]
fn a_word_that_holds_more_than_text_is_asked_about_and_stays_as_it_came() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let names = || vec!["Word", "Reading", "Meaning"];
    let source = stage(&runtime, &deck(names(), many_words()));
    let plain = layouts(&runtime, &source).remove(0);
    assert_eq!(plain["state"], "ready", "{plain}");

    let mut rows = many_words();
    rows[1][0].push_str(DRAWING);
    let word = rows[1][0].clone();
    let made = deck(names(), rows);
    let source = stage(&runtime, &made);
    let asked = layouts(&runtime, &source).remove(0);
    assert_eq!(finding(&asked, "word")["reason"], "holds_more", "{asked}");
    assert_eq!(finding(&asked, "reading")["sure"], true, "{asked}");
    assert_eq!(asked["importable"], false);
    assert_eq!(import(&runtime, &source)["created"], 0);

    let said = set_up(&runtime, &source, &asked, &asked["setup"]).remove(0);
    assert_eq!(finding(&said, "word")["reason"], "chosen", "{said}");
    import(&runtime, &source);
    settled(&runtime);
    assert_eq!(words(profile.path()).len(), made.notes.len());
    // It stays confirmed, and the note stays whole.
    let source = stage(&runtime, &made);
    let again = layouts(&runtime, &source).remove(0);
    assert_eq!(finding(&again, "word")["reason"], "chosen", "{again}");
    let sql = "SELECT fields FROM anki_notes WHERE id=?1";
    let db = database(profile.path());
    let kept = db.query_row(sql, [made.notes[1].id], |row| row.get::<_, String>(0));
    assert_eq!(kept.unwrap().split('\u{1f}').next(), Some(word.as_str()));
}

/// A mark inside a sentence says which word it is about. On the word itself it can be part of what the
/// note teaches, and nobody here knows.
#[test]
fn bold_is_understood_in_a_sentence_and_asked_about_on_the_word() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let rows = |word: &dyn Fn(&str) -> String, sentence: &dyn Fn(&str) -> String| {
        let words = anki_collections::japanese().into_iter().take(40);
        let words = words.enumerate().map(|(at, row)| {
            let of = |is: bool, as_written: &dyn Fn(&str) -> String| match is {
                true => as_written(row[0]),
                false => row[0].to_owned(),
            };
            let sentence = of(true, sentence);
            vec![
                of(at == 1, word),
                row[1].to_owned(),
                row[2].to_owned(),
                format!("昨日、{sentence}を見ました。"),
            ]
        });
        deck(vec!["Word", "Reading", "Meaning", "Sentence"], words.collect())
    };
    let bold = |text: &str| format!("<b>{text}</b>");
    let plain = |text: &str| text.to_owned();
    let red = |text: &str| format!("<span style=\"color:red\">{text}</span>");
    for (name, made, doubted, state) in [
        ("a bold word in a sentence", rows(&plain, &bold), None, "ready"),
        ("a red word in a sentence", rows(&plain, &red), Some("sentence"), "unsure"),
        ("a bold word", rows(&bold, &plain), Some("word"), "unsure"),
    ] {
        let source = stage(&runtime, &made);
        let layout = layouts(&runtime, &source).remove(0);
        assert_eq!(layout["state"], state, "{name}: {layout}");
        assert_eq!(layout["importable"], doubted != Some("word"), "{name}");
        let more = layout["findings"].as_array().unwrap().iter();
        let more = more.filter(|one| one["reason"] == "holds_more");
        let more: Vec<_> = more.map(|one| one["part"].as_str().unwrap()).collect();
        assert_eq!(more, Vec::from_iter(doubted), "{name}: {layout}");
    }
    let source = stage(&runtime, &rows(&plain, &bold));
    import(&runtime, &source);
    let db = database(profile.path());
    let sql = "SELECT count(*) FROM anki_notes WHERE fields LIKE '%昨日、<b>%</b>を見ました。'";
    let kept: i64 = db.query_row(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(kept, 40, "what came stays as it came");
}

/// The setup was sure when the first file came. That says nothing about what a later one holds.
#[test]
fn a_sure_setup_is_asked_about_once_a_note_holds_more() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let names = || vec!["Word", "Reading", "Meaning"];
    let source = stage(&runtime, &deck(names(), many_words()));
    import(&runtime, &source);
    let before = words(profile.path());

    let mut made = deck(names(), many_words());
    made.notes[1].values[0].push_str(DRAWING);
    made.notes[1].modified += 1;
    let source = stage(&runtime, &made);
    let asked = layouts(&runtime, &source).remove(0);
    assert_eq!(finding(&asked, "word")["reason"], "holds_more", "{asked}");
    import(&runtime, &source);
    assert_eq!(words(profile.path()), before, "what is here stays as it is");
}

#[test]
fn a_column_of_pictures_is_read_as_one() {
    let mut rows = many_words();
    for (at, row) in rows.iter_mut().enumerate() {
        row.push(format!("<img src=\"{at}.png\">"));
    }
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let source = stage(&runtime, &deck(vec!["Word", "Reading", "Meaning", "Seen"], rows));
    let layout = layouts(&runtime, &source).remove(0);
    assert_eq!(layout["setup"]["columns"]["picture"], "Seen", "{layout}");
    assert_eq!(finding(&layout, "picture")["reason"], "pictures", "{layout}");
    assert_eq!(layout["state"], "ready", "{layout}");
}

fn asked(runtime: &RuntimeExecutor, source: &Value) -> Value {
    exchange(runtime, json!({"action": "imported_sets", "source": source}))["sets"].clone()
}

fn answered(runtime: &RuntimeExecutor, source: &Value, is_right: bool) -> Value {
    let question = asked(runtime, source)["question"].clone();
    let command = json!({"action": "answer_imported", "source": source, "kind": question["kind"],
        "groups": question["groups"], "part": question["part"], "right": is_right});
    exchange(runtime, command)["sets"].clone()
}

/// The sample would never show this note, and its question would make no sense without it.
#[test]
fn a_question_shows_the_note_that_raised_it_and_yes_settles_it() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let mut rows = many_words();
    let (word, meaning) = (rows[1][0].clone(), rows[1][2].clone());
    rows[1][0].push_str(DRAWING);
    let made = deck(vec!["Word", "Reading", "Meaning"], rows);
    let source = stage(&runtime, &made);
    let sets = asked(&runtime, &source);
    let question = &sets["question"];
    assert_eq!(sets["questions"], 1, "{question}");
    assert_eq!(question["part"], "word", "{question}");
    assert_eq!(question["reason"], "holds_more", "{question}");
    assert_eq!(question["value"], word, "{question}");
    assert_eq!(question["rows"], made.notes.len(), "{question}");
    assert!(question["card"].as_array().unwrap().contains(&json!(meaning)), "{question}");

    let sets = answered(&runtime, &source, true);
    assert_eq!((&sets["question"], &sets["questions"]), (&Value::Null, &json!(0)));
    assert_eq!(sets["sets"][0]["importable"], true);
}

/// A column that was refused is never offered again for the same part, and whatever was said before
/// stays said.
#[test]
fn no_offers_the_next_best_column_and_then_none() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let mut rows = many_words();
    rows[1][0].push_str(DRAWING);
    let source = stage(&runtime, &deck(vec!["Word", "Reading", "Meaning"], rows));
    let mut offered = vec![asked(&runtime, &source)["sets"][0]["setup"]["columns"]["word"].clone()];
    for _ in 0..4 {
        let sets = answered(&runtime, &source, false);
        if sets["question"]["part"] != "word" {
            break;
        }
        offered.push(sets["sets"][0]["setup"]["columns"]["word"].clone());
    }
    assert_eq!(offered, ["Word", "Reading", "Meaning"]);
    let set = asked(&runtime, &source)["sets"][0].clone();
    assert_eq!(set["setup"]["columns"]["word"], Value::Null, "{set}");
    assert_eq!(finding(&set, "word")["reason"], "chosen", "{set}");
    assert_eq!(set["importable"], false, "{set}");
}

/// Once the word was refused, a package can take the other column for the text to learn without any
/// doubt. The learner still has to hear of it.
#[test]
fn what_takes_the_place_of_a_refused_column_is_asked_about() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &[ENGLISH]);
    let rows = anki_collections::english().into_iter().take(40);
    let mut rows: Vec<Vec<String>> = rows.map(|row| vec![row[0].into(), row[2].into()]).collect();
    rows[7][0].push_str(DRAWING);
    let source = stage(&runtime, &deck(vec!["Front", "Back"], rows));
    assert_eq!(asked(&runtime, &source)["question"]["part"], "word");
    let sets = answered(&runtime, &source, false);
    let set = &sets["sets"][0];
    assert_eq!(set["setup"]["columns"]["word"], "Back", "{set}");
    assert_eq!(finding(set, "word")["sure"], false, "{set}");
    assert_eq!(sets["question"]["part"], "word", "{sets}");
    assert_eq!(set["importable"], false, "{set}");

    let sets = answered(&runtime, &source, false);
    let set = &sets["sets"][0];
    assert_eq!(set["setup"]["columns"]["word"], Value::Null, "{set}");
    assert_eq!(finding(set, "word")["reason"], "chosen", "{set}");
    assert_eq!(sets["question"]["part"], "meaning", "{sets}");
    assert_eq!(set["importable"], false, "{set}");

    // The text that is left was never confirmed, and another answer does not change that.
    let sets = answered(&runtime, &source, false);
    assert_eq!(sets["question"]["part"], "sentence", "{sets}");
    assert_eq!(sets["sets"][0]["importable"], false, "{sets}");
}

/// The sentence was sure to hold the word. That does not say that somebody learns the sentence, also if
/// nothing else is left.
#[test]
fn without_its_word_a_card_teaches_nothing_until_the_learner_says_what() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("numbered");
    let source = stage(&runtime, &made);
    let staged = layouts(&runtime, &source).remove(0);
    assert_eq!(staged["state"], "ready", "{staged}");
    let mut without = staged["setup"].clone();
    without["columns"]["word"] = Value::Null;

    // While they come in.
    let asked = set_up(&runtime, &source, &staged, &without).remove(0);
    assert_eq!(finding(&asked, "word")["reason"], "chosen", "{asked}");
    assert_eq!(finding(&asked, "sentence")["sure"], false, "{asked}");
    assert_eq!(asked["importable"], false, "{asked}");
    set_up(&runtime, &source, &asked, &staged["setup"]);
    import(&runtime, &source);

    // And in Settings, where they are already here.
    let kept = settled(&runtime).remove(0);
    assert_eq!(kept["importable"], true, "{kept}");
    let asked = set_up(&runtime, &Value::Null, &kept, &without).remove(0);
    assert_eq!(finding(&asked, "sentence")["sure"], false, "{asked}");
    assert_eq!(asked["importable"], false, "{asked}");
    let said = set_up(&runtime, &Value::Null, &asked, &asked["setup"]).remove(0);
    assert_eq!(finding(&said, "sentence")["reason"], "chosen", "{said}");
    assert_eq!(said["importable"], true, "{said}");
}

/// Also what was proven can be wrong. The notes that were kept are enough to take it back, and what the
/// old answers say goes with it.
#[test]
fn a_proven_column_is_changed_later_and_the_states_follow_without_the_file() {
    let profile = tempfile::tempdir().unwrap();
    let made = few("numbered");
    {
        let runtime = open(profile.path(), &BOTH);
        let source = stage(&runtime, &made);
        import(&runtime, &source);
        settled(&runtime);
    }
    // Another start: nothing of the file is left.
    let runtime = open(profile.path(), &BOTH);
    let kept = settled(&runtime).remove(0);
    let word = finding(&kept, "word");
    assert_eq!((&word["sure"], &word["reason"]), (&json!(true), &json!("read")), "{kept}");
    let first = states(profile.path());
    assert!(!first.is_empty());

    let mut other = kept["setup"].clone();
    other["columns"]["word"] = other["columns"]["reading"].take();
    set_up(&runtime, &Value::Null, &kept, &other);
    let changed = settled(&runtime).remove(0);
    assert_eq!(changed["setup"]["columns"]["word"], "Kana", "{changed}");
    assert_ne!(states(profile.path()), first, "the answers still speak of the old word");

    set_up(&runtime, &Value::Null, &changed, &kept["setup"]);
    settled(&runtime);
    assert_eq!(states(profile.path()), first);
}

/// The dictionary agreed about the old word, and the sentence holds the old one. Neither says anything about
/// another word. What the learner said themselves stays.
#[test]
fn what_was_proven_with_a_word_is_asked_about_again_with_another_one() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let made = few("numbered");
    let source = stage(&runtime, &made);
    let proven = layouts(&runtime, &source).remove(0);
    assert_eq!(finding(&proven, "meaning")["reason"], "agrees", "{proven}");
    assert_eq!(finding(&proven, "sentence")["reason"], "holds_word", "{proven}");
    let mut other = proven["setup"].clone();
    other["columns"]["word"] = other["columns"]["reading"].take();
    let asked = set_up(&runtime, &source, &proven, &other).remove(0);
    assert_eq!(finding(&asked, "word")["reason"], "chosen", "{asked}");
    for part in ["meaning", "sentence"] {
        assert_eq!(finding(&asked, part)["sure"], false, "{part}: {asked}");
    }
    assert_eq!(finding(&asked, "sound")["sure"], true, "{asked}");
    let said = set_up(&runtime, &source, &asked, &asked["setup"]).remove(0);
    assert_eq!(finding(&said, "meaning")["reason"], "chosen", "{said}");

    // The learner named the meaning, so the word does not matter to it.
    let back = set_up(&runtime, &source, &said, &proven["setup"]).remove(0);
    assert_eq!(finding(&back, "meaning")["reason"], "chosen", "{back}");
}

/// Three notes prove nothing, so the language is asked first. What was only unsure because of it is
/// settled with the answer.
#[test]
fn the_language_is_asked_before_anything_else() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let mut rows = many_words();
    rows.truncate(3);
    let source = stage(&runtime, &deck(vec!["Word", "Reading", "Meaning"], rows));
    let sets = asked(&runtime, &source);
    assert_eq!(sets["question"]["part"], "language", "{sets}");
    assert_eq!(sets["question"]["language"]["packageId"], JAPANESE, "{sets}");
    assert_eq!(sets["questions"], 1, "{sets}");
    let mut left = 0;
    while !asked(&runtime, &source)["question"].is_null() {
        answered(&runtime, &source, true);
        left += 1;
        assert!(left < 5, "it never ends");
    }
    assert_eq!(asked(&runtime, &source)["sets"][0]["importable"], true);
}

/// What the learner has in Anki is theirs. mLearn only ever adds notes of its own.
#[test]
fn notes_that_mlearn_did_not_make_stay_as_they_are_to_the_last_byte() {
    let profile = tempfile::tempdir().unwrap();
    let runtime = open(profile.path(), &BOTH);
    let mut rows = many_words();
    rows.truncate(12);
    rows[1][0].push_str(DRAWING);
    rows[2][2] = format!("<b>{}</b>&nbsp;[sound:a.mp3]", rows[2][2]);
    let made = deck(vec!["Word", "Reading", "Meaning"], rows);
    let (address, live) = serve(made.live());
    let foreign = || {
        let live = live.lock().unwrap();
        let notes = live["notes"].as_array().unwrap().iter();
        let notes = notes.filter(|note| made.notes.iter().any(|one| note["noteId"] == one.id));
        notes.map(Value::to_string).collect::<Vec<_>>()
    };
    let before = foreign();
    assert_eq!(before.len(), 12);
    let port = address.rsplit(':').next().unwrap();
    let command = json!({"action": "save_anki", "commandId": "one", "expectedRevision": 0,
        "endpoint": format!("http://0.0.0.0:{port}"), "deck": made.decks[0].1, "noteType": made.kinds[0].name});
    exchange(&runtime, command);
    let columns = json!({"leftOut": false, "language": {"packageId": JAPANESE, "name": "Japanese"},
        "columns": {"word": "Word", "reading": "Reading", "meaning": "Meaning", "sound": null, "sentence": null, "picture": null}});
    let source = pull(&runtime);
    for _ in 0..2 {
        confirm(&runtime, &source, |_| columns.clone());
    }
    assert_eq!(import(&runtime, &source)["created"], 12);
    settled(&runtime);

    // The learner changes an item from there, reads a column as something else, and sends new ones.
    let db = database(profile.path());
    let sql = "UPDATE materials SET content=json_set(content,'$.meaning','changed here'),revision=revision+1";
    assert_eq!(db.execute(sql, []), Ok(12));
    let mut other = columns.clone();
    other["columns"]["meaning"] = Value::Null;
    for layout in settled(&runtime) {
        set_up(&runtime, &Value::Null, &layout, &other);
    }
    settled(&runtime);
    create_in(&runtime, JAPANESE, "川岸", "the land along a river");
    let sent = exchange(&runtime, json!({"action": "send_to_anki", "after": null}));
    let source = pull(&runtime);
    import(&runtime, &source);
    assert_eq!(foreign(), before);
    let added = live.lock().unwrap()["added"].as_array().map_or(0, Vec::len);
    assert_eq!((&sent["sent"]["sent"], added), (&json!(1), 1), "{sent}");
}

/// Somebody who pressed "easy" a hundred times said nothing to mLearn. It can only guess from that.
#[test]
fn answers_from_elsewhere_give_a_guess_and_never_more() {
    for name in ["sides", "characters"] {
        let mut made = one(name);
        for card in made.notes.iter_mut().flat_map(|note| &mut note.cards) {
            for review in &mut card.reviews {
                (review.ease, review.interval) = (4, 3_650);
            }
        }
        let profile = tempfile::tempdir().unwrap();
        let runtime = open(profile.path(), &BOTH);
        let source = stage(&runtime, &made);
        confirm(&runtime, &source, |layout| by_hand(name, layout));
        import(&runtime, &source);
        settled(&runtime);
        let states = states(profile.path());
        assert!(name != "sides" || !states.is_empty());
        let told = states.values().filter(|state| !state.starts_with("inferred"));
        assert_eq!(told.count(), 0, "{name}: {states:?}");
    }
}
