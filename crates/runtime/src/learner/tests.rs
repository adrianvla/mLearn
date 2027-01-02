//! The owner of the brain on real profiles, with the real worker and compiled packages.
use super::*;
use crate::{
    BundledPackage, Runtime, RuntimeExecutor, catalog::Manifest, exchange_write::now_ms,
    items::tests::tide_plugin, native_test_profile::NativeTestProfile,
};
use mlearn_core::{
    ChanceBasis, LinkAsked, ResponseSpec, ReviewAdmission, ReviewSubject, ReviewWorkId,
    history::{EventId, Got, Stamp},
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::{Clock, EntryKind};
use questions::{Near, Subject, Told};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const TIDE: &str = "example.tide";
const JAPANESE: &str = "org.mlearn.japanese";
const ENGLISH: &str = "org.mlearn.english";
const DAY: i64 = 86_400_000;

fn open(root: &Path) -> RuntimeExecutor {
    open_with(root, tide_plugin())
}

fn open_with(root: &Path, plugin: BundledPackage) -> RuntimeExecutor {
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, vec![plugin]);
    RuntimeExecutor::new(runtime.unwrap())
}

/// A package whose questions have several parts. Tide asks about one thing at a time.
fn japanese_plugin() -> BundledPackage {
    compiled_plugin(JAPANESE)
}

pub(crate) fn compiled_plugin(id: &str) -> BundledPackage {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let read = |path: &str| std::fs::read(artifacts.join(path)).unwrap();
    let manifests: Vec<Manifest> = serde_json::from_slice(&read("bundle.json")).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|one| one.id == id).unwrap();
    let assets = manifest.assets.iter();
    BundledPackage {
        code: read(&manifest.code.path),
        assets: assets
            .map(|(key, artifact)| (key.clone(), read(&artifact.path).into()))
            .collect(),
        manifest,
    }
}

fn ask(app: &RuntimeExecutor, request: Value) -> Value {
    serde_json::from_str(&app.execute(&request.to_string())).unwrap()
}

fn call(app: &RuntimeExecutor, request: Value) -> Value {
    let reply = ask(app, request.clone());
    assert_ne!(reply["type"], "error", "{request}: {reply}");
    reply
}

fn learner(app: &RuntimeExecutor) -> Learner {
    let learner = app.runtime.lock().unwrap().learner.learner.clone();
    learner.wake(None);
    // Review can start before this, while the packages still say what is near what.
    let is_behind = |work: &mut Work| work.done < work.asked;
    let (work, waited) = learner
        .0
        .changed
        .wait_timeout_while(held(&learner.0.work), Duration::from_secs(120), is_behind)
        .unwrap();
    assert!(!waited.timed_out(), "{:?}", work.problem);
    drop(work);
    learner
}

/// Saves a sign. Tide asks only about its own signs.
fn save(app: &RuntimeExecutor, sign: &str) -> String {
    save_as(app, sign, &format!("save-{sign}"))
}

fn save_as(app: &RuntimeExecutor, sign: &str, command_id: &str) -> String {
    let item = format!("tide:sign/{sign}");
    let met =
        json!({"packageId": TIDE, "expectedRevision": null, "item": item, "seen": [], "hints": []});
    let found = call(app, json!({"type": "look_up", "met": met}))["item"].clone();
    let content = json!({"packageId": TIDE, "itemId": item, "sense": null, "sound": "",
        "packageRevision": found["packageRevision"], "phrase": sign, "meaning": "its meaning",
        "context": "", "notes": "", "examples": [], "source": null, "attachments": []});
    let command = json!({"commandId": command_id, "distinct": true, "content": content});
    let saved = call(app, json!({"type": "create_material", "command": command}));
    saved["outcome"]["material"]["id"].as_str().unwrap().into()
}

fn link(sign: &str, end: &str) -> LinkEnd {
    LinkEnd::parse(&format!("tide:means/{sign}>{end}")).unwrap()
}

/// What Tide says a link means, as every answer saves it.
fn meant(link: &LinkEnd) -> Event {
    let ends = ["sign", "idea"].map(|end| {
        let shown = json!([{"ch": "text", "v": end}]);
        (
            end,
            json!({"dot": format!("{}/{end}", link.link), "shown": shown}),
        )
    });
    let ends: serde_json::Map<_, _> = ends
        .map(|(end, value)| (end.to_owned(), value))
        .into_iter()
        .collect();
    let def = json!({"k": "def/1", "pkg": TIDE, "rel": "1", "link": link.link, "type": "means", "ends": ends});
    Event::parse(&def.to_string()).unwrap()
}

/// An answer in Review, saved at another time or on another device.
fn answered(root: &Path, name: &str, link: &LinkEnd, at: i64, got: &str) {
    answer_as(root, name, at, json!([]), link, json!({"got": got}));
}

/// The same with the help there was, and with more about how it was answered.
fn answer_as(root: &Path, name: &str, at: i64, scaffolds: Value, link: &LinkEnd, more: Value) {
    let mut store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
    let mut part = json!({"need": link, "got": "right", "judge": "self"});
    for (key, value) in more.as_object().unwrap() {
        part[key] = value.clone();
    }
    let make = |stamp: Stamp| {
        let answer = json!({"k": "answer/1", "environment": "review", "rel": {TIDE: "1"}, "cue": [], "scaffolds": scaffolds,
            "origin": stamp, "task": "old", "parts": [part]});
        Event::parse(&answer.to_string()).unwrap()
    };
    let id = EventId::of("test", &[name]);
    let at = Clock { t: at, z: 0 };
    assert!(store.record_event(&id, at, &[meant(link)], make).unwrap());
}

struct Review<'a> {
    app: &'a RuntimeExecutor,
    session: Value,
}

impl<'a> Review<'a> {
    fn start(app: &'a RuntimeExecutor, id: &str) -> Self {
        Self::start_as(app, id, json!({"kind": "continuous"}))
    }

    fn start_in(app: &'a RuntimeExecutor, id: &str, package: &str) -> Self {
        Self::start_as(app, id, json!({"kind": "continuous", "packageId": package}))
    }

    fn start_as(app: &'a RuntimeExecutor, id: &str, mode: Value) -> Self {
        let start = json!({"commandId": format!("start-{id}"), "sessionId": id, "mode": mode});
        let command = json!({"kind": "start", "start": start});
        let reply = call(app, json!({"type": "review", "command": command}));
        let session = reply["commit"]["session"].clone();
        Self { app, session }
    }

    fn send(&mut self, kind: &str, more: Value) {
        let revision = &self.session["revision"];
        let id = format!("{}-{kind}-{revision}", self.session["id"].as_str().unwrap());
        let mut command = json!({"kind": kind, "mutation": {"commandId": id,
            "sessionId": self.session["id"], "expectedRevision": revision}});
        for (key, value) in more.as_object().unwrap() {
            command[key] = value.clone();
        }
        let request = json!({"type": "review", "command": command});
        let reply = call(self.app, request.clone());
        // Every command can be repeated.
        assert_eq!(call(self.app, request)["commit"], reply["commit"]);
        self.session = reply["commit"]["session"].clone();
    }

    fn is_over(&self) -> bool {
        self.session["state"] == "complete"
    }

    fn links(&self) -> Vec<LinkEnd> {
        let parts = self.session["encounter"]["parts"].as_array().unwrap();
        let links = parts
            .iter()
            .map(|target| target["link"].as_str().unwrap());
        links.map(|link| LinkEnd::parse(link).unwrap()).collect()
    }

    fn grade(&mut self, kind: &str, quality: &str) {
        let encounter = self.session["encounter"].clone();
        let grades = encounter["parts"].as_array().unwrap().iter().map(|target| {
            json!({"partId": target["id"], "quality": quality, "way": "remembered", "easy": false})
        });
        let response =
            json!({"encounterId": encounter["id"], "grades": grades.collect::<Vec<_>>()});
        self.send(kind, json!({"response": response}));
    }

    fn answer(&mut self, quality: &str) {
        self.send(
            "reveal",
            json!({"encounterId": self.session["encounter"]["id"]}),
        );
        self.grade("submit", quality);
    }
}

fn saved(root: &Path, kind: &str) -> Vec<Value> {
    let db = rusqlite::Connection::open(root.join("profile.sqlite3")).unwrap();
    let sql = "SELECT body FROM event WHERE body->>'$.k'=?1 ORDER BY n";
    let mut statement = db.prepare(sql).unwrap();
    let rows = statement
        .query_map([kind], |row| row.get::<_, String>(0))
        .unwrap();
    rows.map(|body| serde_json::from_str(&body.unwrap()).unwrap())
        .collect()
}

/// Every number about some links and about learning, bit for bit.
fn numbers(learner: &Learner, links: &[LinkEnd], now: i64) -> String {
    let links = links.iter().map(|link| LinkAsked {
        link: link.clone(),
        kind: "means".into(),
    });
    let query = LinkChanceQuery {
        package_id: TIDE.into(),
        links: links.collect(),
    };
    let chances = learner.chances(&query, now).unwrap().unwrap();
    // `{:?}` of an f64 names exactly one number.
    format!("{chances:?} {:?}", learner.learning().unwrap().unwrap())
}

#[test]
fn a_card_is_asked_in_one_direction_and_review_ends_when_nothing_helps() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    // Another Material about the same sign.
    save_as(&app, "boat", "again");
    let mut review = Review::start(&app, "one");
    let first = review.links();
    assert_eq!(first.len(), 1);
    review.answer("fluent");
    // The answer showed the other direction.
    review.send("next", json!({}));
    if !review.is_over() {
        panic!(
            "{first:?} and then {:?}: {:#?}",
            review.links(),
            saved(profile.path(), "pick/1")
        );
    }
    let took = saved(profile.path(), "pick/1");
    let took: Vec<_> = took
        .iter()
        .map(|pick| pick["took"].as_str().unwrap())
        .collect();
    assert_eq!(took.len(), 2);
    assert_eq!((took[0] == "nothing", took[1]), (false, "nothing"));
}

/// Two words are left and both were missed: each comes again with the other one between, and ends
/// the Review when it is answered well. A minute after the solution that makes no word known.
#[test]
fn missed_cards_come_back_in_the_same_review_until_they_are_answered_well() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    let mut review = Review::start(&app, "one");
    let (mut asked, mut helped) = (Vec::new(), Vec::new());
    for quality in ["missed", "missed", "fluent", "fluent"] {
        assert!(!review.is_over(), "{asked:?}: {}", review.session);
        asked.extend(review.links());
        helped.push(review.session["encounter"]["conditions"]["scaffolds"] == json!(["solution_before"]));
        review.answer(quality);
        review.send("next", json!({}));
    }
    assert!(review.is_over(), "{asked:?}: {}", review.session);
    assert_ne!(asked[0], asked[1]);
    assert_eq!(asked[2..], asked[..2]);
    // The question says itself that its answer was just seen.
    assert_eq!(helped, [false, false, true, true]);
    drop(app);
    let store = ProfileStore::open(&profile.path().join("profile.sqlite3")).unwrap();
    let states = store.link_states(&asked[..2]).unwrap();
    assert_eq!(states, [mlearn_core::history::KnowledgeState::Unknown; 2]);
}

/// Else it asks the same word all lesson long, and every answer was helped.
#[test]
fn word_sync_leaves_out_what_was_tried_or_shown_a_moment_ago() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    let words = ["boat", "wave"].map(|sign| mlearn_storage::SyncWord {
        item: mlearn_core::ItemPracticeItem {
            package_id: TIDE.into(),
            package_revision: String::new(),
            item_id: format!("tide:sign/{sign}"),
            abilities: Vec::new(),
            source: None,
 link: None,
},
        link: link(sign, "idea"),
        about: mlearn_core::history::Dot::parse(&format!("tide:sign/{sign}")).unwrap(),
        per_million: None,
        is_near: false,
        seen: Vec::new(),
    });
    let offered = || {
        let settled = learner(&app);
        settled.refresh().unwrap();
        let worth = settled.worth_asking(&words, now_ms()).unwrap();
        worth.iter().flatten().count()
    };
    let mut review = Review::start(&app, "one");
    assert_eq!(offered(), 2);
    review.answer("fluent");
    assert_eq!(offered(), 1, "the answered one");
    review.send("next", json!({}));
    let encounter = review.session["encounter"]["id"].clone();
    review.send("reveal", json!({"encounterId": encounter}));
    assert_eq!(offered(), 0, "the one whose solution was looked at");
}

/// An answer makes a word known too, but there is nothing in it to take back.
#[test]
fn only_what_the_learner_said_can_be_taken_back() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    let boat = link("boat", "idea");
    let met = json!({"packageId": TIDE, "expectedRevision": null, "item": "tide:sign/boat", "seen": [], "hints": []});
    let known = || call(&app, json!({"type": "look_up", "met": met}))["item"].clone();
    let state = |item: &Value| {
        let states = item["states"].as_array().unwrap().iter();
        let mut states = states.filter(|state| state["link"] == json!(boat));
        states.next().map(|state| state["state"].clone())
    };
    answered(profile.path(), "yesterday", &boat, now_ms() - DAY, "right");
    let by_answer = known();
    assert!(state(&by_answer).is_some());
    assert_eq!(by_answer["said"], json!([]));
    let tap = |command: &str, said: &str| {
        call(&app, json!({"type": "tap", "tap": {"commandId": command, "met": met, "link": boat,
            "said": said, "environment": "knowledge", "cue": [], "minutesEast": 0,
            "thing": {"place": [0, 0], "candidates": [], "scaffolds": []}}}))["item"].clone()
    };
    let claimed = tap("known", "known");
    assert_eq!((state(&claimed), &claimed["said"]), (Some(json!("known")), &json!([boat])));
    let back = tap("back", "withdraw");
    assert_eq!((state(&back), &back["said"]), (state(&by_answer), &json!([])));
}

/// It is read in the background. Review has something to ask meanwhile, but only for the second time.
#[test]
fn what_was_just_saved_is_waited_for_before_a_second_try() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    let mut review = Review::start(&app, "one");
    review.answer("missed");
    review.send("next", json!({}));
    review.answer("fluent");
    let settled = learner(&app);
    let store = settled.store().unwrap();
    let packages = held(&settled.0.work).packages.clone();
    let is_asked = |effort| {
        let chosen = settled.take(&store, &packages, None, now_ms(), 1, effort);
        chosen.unwrap().map(|chosen| chosen.admission.is_some())
    };
    assert_eq!(is_asked(Effort::Look), Some(true), "the missed one");
    // Something was saved, and the worker has not heard of it.
    let db = rusqlite::Connection::open(profile.path().join("profile.sqlite3")).unwrap();
    db.execute("UPDATE collection_revision SET revision=revision+1", []).unwrap();
    assert_eq!(is_asked(Effort::Look), None);
    assert_eq!(is_asked(Effort::Settle), Some(true), "nobody waits for ever");
}

/// Chance decides between equal questions, and the list of the best ones may be older than the last
/// answer. Neither lets a missed word come back before every other one was asked.
#[test]
fn a_missed_card_waits_for_every_other_one_whatever_chance_decides() {
    for seed in 0..12 {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        let signs = ["boat", "wave"];
        signs.iter().for_each(|sign| drop(save(&app, sign)));
        let mut review = Review::start(&app, &format!("seed-{seed}"));
        let mut asked: Vec<String> = Vec::new();
        while !review.is_over() {
            let card = review.session["encounter"]["materialId"].as_str().unwrap().to_owned();
            assert_ne!(asked.last(), Some(&card), "{seed}: {asked:?}");
            review.answer(if asked.contains(&card) { "fluent" } else { "missed" });
            asked.push(card);
            review.send("next", json!({}));
        }
        let first: std::collections::BTreeSet<_> = asked.iter().take(2).collect();
        assert_eq!((first.len(), asked.len()), (2, 4), "{seed}: {asked:?}");
    }
}

/// With nothing to put between, the same card is not asked back to back.
#[test]
fn a_missed_card_alone_ends_the_review_and_comes_later() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let mut review = Review::start(&app, "one");
    review.answer("missed");
    review.send("next", json!({}));
    assert!(review.is_over(), "{}", review.session);
    assert_eq!(review.session["end"], "missed_waits");
    // The next session missed nothing.
    assert_eq!(Review::start(&app, "two").session["end"], "nothing_helps");
}


#[test]
fn what_was_just_read_is_asked_after_what_was_not() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let word = json!({"item": "tide:sign/boat", "seen": [], "link": link("boat", "idea")});
    let meeting = json!({"commandId": "met", "packageId": TIDE, "environment": "watch", "began": now_ms(),
        "source": {"id": "film", "revision": "1"}, "minutesEast": 0, "shownMs": 10, "played": null,
        "things": [{"place": [0, 1], "candidates": [word], "scaffolds": ["meaning_beside"]}],
        "acts": []});
    call(&app, json!({"type": "meet", "meeting": meeting}));
    let review = Review::start(&app, "one");
    assert_eq!(review.links(), [link("boat", "sign")]);
}

#[test]
fn going_back_and_correcting_counts_like_the_same_history_read_again() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    let mut review = Review::start(&app, "one");
    let mut asked = Vec::new();
    while !review.is_over() {
        asked.extend(review.links());
        review.answer("fluent");
        review.send("next", json!({}));
    }
    assert!(asked.len() >= 2);
    // All the way back, and forward to where the learner was.
    review.send("undo", json!({}));
    while review.session["canUndo"] == true {
        review.send("undo", json!({}));
    }
    let first = review.links();
    // The first step leaves the correction, the second one asks what is next.
    review.send("next", json!({}));
    review.send("next", json!({}));
    assert!(review.is_over());
    let now = now_ms();
    let before = numbers(&learner(&app), &asked, now);
    while review.session["canUndo"] == true {
        review.send("undo", json!({}));
    }
    assert_eq!(review.links(), first);
    review.grade("correct", "missed");
    let after = numbers(&learner(&app), &asked, now);
    assert_ne!(after, before);
    drop(app);
    assert_eq!(numbers(&learner(&open(profile.path())), &asked, now), after);
}

#[test]
fn numbers_depend_on_the_history_and_not_on_arrival_or_on_what_may_be_asked() {
    let now = now_ms();
    let day = |days: i64| now - days * DAY;
    let (boat, wave) = (link("boat", "sign"), link("wave", "idea"));
    let history = [
        ("a", &boat, 90, "right"),
        ("b", &wave, 80, "wrong"),
        ("c", &boat, 60, "wrong"),
        ("d", &wave, 40, "right"),
        ("e", &boat, 9, "right"),
    ];
    let all = ["boat", "wave", "still"].map(|sign| ["sign", "idea"].map(|end| link(sign, end)));
    let all = all.concat();

    // Only the history: nothing may be asked.
    let small = NativeTestProfile::new();
    {
        drop(open(small.path()));
        for (name, link, days, got) in history {
            answered(small.path(), name, link, day(days), got);
        }
    }
    let app = open(small.path());
    let few = learner(&app);
    let alone = numbers(&few, &[boat.clone(), wave.clone()], now);

    // Saving cards adds much that may be asked and nothing that was learned.
    save(&app, "boat");
    save(&app, "wave");
    let many = learner(&app);
    assert!(many.askable().all.len() >= 4);
    assert_eq!(numbers(&many, &[boat.clone(), wave.clone()], now), alone);
    let whole = numbers(&many, &all, now);
    drop(app);

    // Another device gets the same history by sync, the newest first, and counts every event
    // before the next one arrives.
    let late = NativeTestProfile::beside(&small);
    let app = open(late.path());
    save(&app, "wave");
    save(&app, "boat");
    let secret = [5; 32];
    let peer = format!("{:x}", Sha256::digest(secret));
    let stores = [small.path(), late.path()].map(|root| {
        let store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
        store.pair_device(&peer, &secret, false).unwrap();
        store
    });
    let [from, mut to] = stores;
    let mut events = Vec::new();
    loop {
        let (end, batch) = from.device_batch(&peer, false).unwrap();
        if batch.is_empty() {
            break;
        }
        from.acknowledge_device(&peer, end).unwrap();
        events.extend(
            batch
                .into_iter()
                .filter(|entry| entry.kind == EntryKind::Event),
        );
    }
    assert!(events.len() >= history.len());
    for event in events.iter().rev() {
        to.receive_entry(&peer, event).unwrap();
        learner(&app);
    }
    assert_eq!(numbers(&learner(&app), &all, now), whole);
}

#[test]
fn taking_a_card_out_of_review_changes_nothing_that_was_learned() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let wave = save(&app, "wave");
    let now = now_ms();
    let (one, other) = (link("boat", "sign"), link("wave", "sign"));
    // One sign is made around the other, so the later answers say how well that way works.
    for (days, link) in [(60, &one), (50, &other), (20, &one), (9, &other)] {
        let at = now - days * DAY;
        answered(profile.path(), &format!("{days}"), link, at, "right");
    }
    // The word list says which item a link belongs to that was answered without a card.
    let prepare = json!({"commandId": "list", "packageId": TIDE});
    call(
        &app,
        json!({"type": "prepare_collection", "command": prepare}),
    );
    let asked = [one, other];
    let before = numbers(&learner(&app), &asked, now);
    let content = call(&app, json!({"type": "material", "id": wave}))["material"].clone();
    let edit = json!({"commandId": "out", "id": wave, "expectedRevision": content["revision"],
        "content": content["content"], "excluded": true});
    call(&app, json!({"type": "update_material", "command": edit}));
    let after = learner(&app);
    assert_eq!(numbers(&after, &asked, now), before);
    let askable = after.askable();
    let mut left = askable.all.iter();
    assert!(
        left.all(|(subject, _)| questions::item_of(&subject.candidate) == Some("tide:sign/boat"))
    );
    // Otherwise nothing about a way there was compared.
    assert!(!before.contains("through: []"), "{before}");
}

#[test]
fn a_sign_that_is_nothing_to_study_is_never_a_candidate() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    let still = save(&app, "still");
    answered(
        profile.path(),
        "old",
        &link("still", "idea"),
        now_ms() - 30 * DAY,
        "wrong",
    );
    let prepare = json!({"commandId": "list", "packageId": TIDE});
    call(
        &app,
        json!({"type": "prepare_collection", "command": prepare}),
    );
    let review = Review::start(&app, "one");
    assert!(review.is_over(), "{}", review.session);
    assert_eq!(review.session["end"], "nothing_helps");
    let next = json!({"type": "learning_decision", "packageId": TIDE, "outcomeId": null});
    assert_eq!(
        call(&app, next)["decision"]["action"],
        json!({"kind": "defer"})
    );
    assert_eq!(learner(&app).guesses(&link("still", "sign")), []);
    // Whoever wants to practise it can.
    let items = json!([{"materialId": still, "source": null}]);
    let start = json!({"commandId": "practice", "sessionId": "practice", "mode": {"kind": "practice", "items": items}});
    let command = json!({"kind": "start", "start": start});
    let practice = call(&app, json!({"type": "review", "command": command}));
    assert_eq!(
        practice["commit"]["session"]["encounter"]["materialId"],
        still
    );
}

/// A first lesson: look up, save, review. Nobody waits an hour for the words they just saved.
#[test]
fn words_that_were_just_looked_up_and_saved_are_asked_until_they_are_answered_well() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    for (at, sign) in ["boat", "wave"].into_iter().enumerate() {
        save(&app, sign);
        let found = json!({"item": format!("tide:sign/{sign}"), "seen": [], "link": null});
        let meeting = json!({"commandId": format!("met-{sign}"), "packageId": TIDE, "environment": "reader",
            "source": {"id": "page", "revision": "1"}, "began": now_ms() - 60_000 + at as i64, "minutesEast": 0,
            "shownMs": 900, "played": null, "acts": [{"open": {"ms": 100, "entry": 0}}],
            "things": [{"place": [0, 1], "candidates": [found], "scaffolds": []}]});
        call(&app, json!({"type": "meet", "meeting": meeting}));
    }
    learner(&app);
    let mut review = Review::start(&app, "first");
    let (mut asked, mut links) = (Vec::new(), Vec::new());
    for quality in ["missed", "fluent", "fluent"] {
        assert!(!review.is_over(), "{asked:?}: {}", review.session);
        asked.push(review.session["encounter"]["materialId"].clone());
        links.extend(review.links());
        review.answer(quality);
        review.send("next", json!({}));
    }
    assert!(review.is_over(), "{asked:?}: {}", review.session);
    assert_eq!(asked[2], asked[0], "the missed one comes back after the other");
    assert_ne!(asked[1], asked[0]);
    assert_eq!(review.session["end"], "nothing_helps");
    drop(app);
    let store = ProfileStore::open(&profile.path().join("profile.sqlite3")).unwrap();
    for state in store.link_states(&links).unwrap() {
        assert!(["unknown", "untracked"].contains(&state.name()), "{}", state.name());
    }
}

#[test]
fn a_chance_names_the_last_answer_that_proves_something_or_the_newer_word_of_the_learner() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let (asked, other) = (link("boat", "idea"), link("boat", "sign"));
    let day = |days: i64| (now_ms() / 1_000 - days * DAY / 1_000) * 1_000;
    let right = day(3);
    for (name, at, got) in [
        ("old", day(40), "wrong"),
        ("right", right, "right"),
        ("passed over", day(1), "skip"),
    ] {
        answered(profile.path(), name, &asked, at, got);
    }
    let links = [&asked, &other].map(|link| LinkAsked {
        link: link.clone(),
        kind: "means".into(),
    });
    let query = LinkChanceQuery {
        package_id: TIDE.into(),
        links: links.into(),
    };
    let last = || {
        let chances = learner(&app).chances(&query, now_ms()).unwrap().unwrap();
        let last = chances.into_iter().map(|chance| chance.last);
        last.collect::<Vec<_>>()
    };
    let newest = mlearn_core::LastAnswer {
        at: right,
        got: Got::Right,
        said: false,
    };
    assert_eq!(last(), [Some(newest), None]);

    let met = json!({"packageId": TIDE, "expectedRevision": null, "item": "tide:sign/boat", "seen": [], "hints": []});
    let tap = json!({"commandId": "tap", "met": met, "link": asked, "said": "unknown", "environment": "knowledge",
        "cue": [], "minutesEast": 0, "thing": unhelped()});
    call(&app, json!({"type": "tap", "tap": tap}));
    let said = last().remove(0).expect("the learner's word");
    assert!(said.said && said.got == Got::Wrong && said.at > right);
}

/// Why the chance of a link is what it is, as the Inspector reads it.
fn grounds(app: &RuntimeExecutor, link: &LinkEnd) -> (Value, Value) {
    learner(app);
    let query = json!({"packageId": TIDE, "links": [{"link": link, "kind": "means"}]});
    let chance = call(app, json!({"type": "link_chances", "query": query}))["chances"][0].clone();
    (chance["basis"].clone(), chance["last"].clone())
}

/// The first answer about a word that is on no card needs a new brain. Until it is there, the reason
/// is not ready, and never the one from before.
#[test]
fn what_was_just_answered_is_the_reason_or_there_is_none_yet() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    let before = learner(&app);
    let wave = link("wave", "idea");
    let query = LinkChanceQuery {
        package_id: TIDE.into(),
        links: vec![LinkAsked {
            link: wave.clone(),
            kind: "means".into(),
        }],
    };
    let basis = |learner: &Learner| {
        let chances = learner.chances(&query, now_ms()).unwrap();
        chances.map(|chances| chances[0].basis)
    };
    assert_eq!(basis(&before), Some(ChanceBasis::Usual));
    // Written beside the app, so nobody wakes the worker that makes the new brain.
    answered(profile.path(), "first", &wave, now_ms() - 1_000, "right");
    assert_eq!(basis(&before), None);
    assert_eq!(basis(&learner(&app)), Some(ChanceBasis::Answers));
}

#[test]
fn a_word_that_was_asked_but_never_recalled_is_not_called_unasked() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    let (worked, helped, unasked) = (
        link("boat", "idea"),
        link("wave", "idea"),
        link("wave", "sign"),
    );
    let by_hand = json!({"way": "worked_out", "by": "learner"});
    let shown = json!([{"ms": 0, "scaffold": {"kind": {"package": "hint"}, "gives": {helped.to_string(): "all"}}}]);
    for days in [30, 20, 10] {
        let at = now_ms() - days * DAY;
        let name = format!("{days}");
        answer_as(
            profile.path(),
            &format!("worked {name}"),
            at,
            json!([]),
            &worked,
            json!({"how": by_hand}),
        );
        answer_as(
            profile.path(),
            &format!("helped {name}"),
            at,
            shown.clone(),
            &helped,
            json!({}),
        );
    }
    assert_eq!(grounds(&app, &worked), (json!("worked_out"), Value::Null));
    assert_eq!(grounds(&app, &helped), (json!("unproven"), Value::Null));
    assert_eq!(grounds(&app, &unasked), (json!("usual"), Value::Null));
    answered(profile.path(), "recalled", &worked, now_ms() - DAY, "right");
    assert_eq!(grounds(&app, &worked).0, "answers");
}

#[test]
fn a_right_answer_soon_after_the_solution_is_not_the_last_one_that_proves_something() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let boat = link("boat", "idea");
    let missed = (now_ms() / 1_000 - 7_200) * 1_000;
    answered(profile.path(), "missed", &boat, missed, "wrong");
    answered(profile.path(), "soon", &boat, missed + 600_000, "right");
    let miss = json!({"at": missed, "got": "wrong", "said": false});
    assert_eq!(grounds(&app, &boat).1, miss);
    let later = missed + 600_000 + SOLUTION_HELPS_MS;
    answered(profile.path(), "later", &boat, later, "right");
    assert_eq!(
        grounds(&app, &boat).1,
        json!({"at": later, "got": "right", "said": false})
    );
}

/// Everything one device saved, as the other one gets it by sync.
fn received(from: &Path, to: &Path) {
    let secret = [5; 32];
    let peer = format!("{:x}", Sha256::digest(secret));
    let [from, mut to] = [from, to].map(|root| {
        let store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
        store.pair_device(&peer, &secret, false).unwrap();
        store
    });
    loop {
        let (end, batch) = from.device_batch(&peer, false).unwrap();
        if batch.is_empty() {
            break;
        }
        for entry in batch.iter().filter(|entry| entry.kind == EntryKind::Event) {
            to.receive_entry(&peer, entry).unwrap();
        }
        from.acknowledge_device(&peer, end).unwrap();
    }
}

#[test]
fn a_chance_says_how_the_last_answer_went_and_not_only_whether_it_was_right() {
    let kinds = [
        ("fluent", "right"),
        ("struggled", "shaky"),
        ("missed", "wrong"),
    ];
    for (pressed, got) in kinds {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        save(&app, "boat");
        let mut review = Review::start(&app, "one");
        let asked = review.links().remove(0);
        review.answer(pressed);
        assert_eq!(grounds(&app, &asked).1["got"], got, "{pressed}");
    }
    // Only a package that checks an answer finds a part of it right.
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let boat = link("boat", "idea");
    answered(
        profile.path(),
        "partly",
        &boat,
        now_ms() - 7_200_000,
        "part",
    );
    assert_eq!(grounds(&app, &boat).1["got"], "part");
}

/// The state goes by the order in which the learner answered, and so does the sentence.
#[test]
fn the_last_answer_is_the_one_the_state_rests_on_whatever_the_clocks_say() {
    for (first, last, state) in [("right", "wrong", "unknown"), ("wrong", "right", "known")] {
        let there = NativeTestProfile::new();
        drop(open(there.path()));
        let here = NativeTestProfile::beside(&there);
        let app = open(here.path());
        save(&app, "boat");
        let boat = link("boat", "idea");
        // The clock of the other device is a day ahead, and its answer two hours old.
        let ahead = now_ms() + DAY - 7_200_000;
        answered(there.path(), "there", &boat, ahead, first);
        received(there.path(), here.path());
        let now = now_ms();
        answered(here.path(), "here", &boat, now, last);
        let store = ProfileStore::open(&here.path().join("profile.sqlite3")).unwrap();
        let states = store.link_states(std::slice::from_ref(&boat)).unwrap();
        assert_eq!(states[0].name(), state);
        assert_eq!(
            grounds(&app, &boat).1,
            json!({"at": now, "got": last, "said": false})
        );
    }
}

/// Asks about one ability of a sign because the learner chose it.
fn practise(app: &RuntimeExecutor, id: &str, material: &str) -> Value {
    let items = json!([{"materialId": material, "source": null}]);
    let start =
        json!({"commandId": id, "sessionId": id, "mode": {"kind": "practice", "items": items}});
    let command = json!({"kind": "start", "start": start});
    call(app, json!({"type": "review", "command": command}))["commit"]["session"].clone()
}

#[test]
fn what_an_answer_showed_is_known_on_every_device() {
    // Two clocks are never quite the same.
    for ahead in [0, 300_000] {
        let there = NativeTestProfile::new();
        let other = open(there.path());
        save(&other, "boat");
        let mut review = Review::start(&other, "there");
        let asked = review.links();
        review.answer("missed");
        drop(other);
        let db = rusqlite::Connection::open(there.path().join("profile.sqlite3")).unwrap();
        for (kind, at) in [("answer/1", "$.origin.t"), ("meeting/1", "$.stamp.t")] {
            let sql = "UPDATE event SET body=json_set(body,?2,json_extract(body,?2)+?3) WHERE body->>'$.k'=?1";
            db.execute(sql, rusqlite::params![kind, at, ahead]).unwrap();
        }
        drop(db);

        let here = NativeTestProfile::beside(&there);
        let app = open(here.path());
        let boat = save(&app, "boat");
        received(there.path(), here.path());
        learner(&app);
        let review = Review::start(&app, "here");
        assert_eq!(review.session["end"], "nothing_helps", "{}", review.session);

        // Whoever practises it all the same was helped.
        let session = practise(&app, "practice", &boat);
        let mut practice = Review { app: &app, session };
        let tested = practice.links();
        assert_ne!(tested, asked);
        practice.answer("fluent");
        let store = ProfileStore::open(&here.path().join("profile.sqlite3")).unwrap();
        let states = store.link_states(&tested).unwrap();
        assert_eq!(states[0].name(), "untracked", "{tested:?}, {ahead}");
    }
}

#[test]
fn a_miss_counts_although_its_answer_was_just_shown() {
    for is_elsewhere in [false, true] {
        let there = NativeTestProfile::new();
        let other = open(there.path());
        let mut boat = save(&other, "boat");
        let mut review = Review::start(&other, "there");
        let shown = review.links();
        review.answer("fluent");
        let here = NativeTestProfile::beside(&there);
        let (app, path) = if is_elsewhere {
            let app = open(here.path());
            boat = save(&app, "boat");
            received(there.path(), here.path());
            (app, here.path())
        } else {
            (other, there.path())
        };
        let asked = ["sign", "idea"].map(|end| link("boat", end));
        let asked = asked
            .into_iter()
            .find(|link| !shown.contains(link))
            .unwrap();
        answered(path, "days ago", &asked, now_ms() - 3 * DAY, "right");
        let store = ProfileStore::open(&path.join("profile.sqlite3")).unwrap();
        let state = || store.link_states(std::slice::from_ref(&asked)).unwrap()[0].name();
        assert_eq!(state(), "known");

        let session = practise(&app, "practice", &boat);
        let mut practice = Review { app: &app, session };
        assert_eq!(practice.links(), [asked.clone()]);
        practice.answer("missed");
        let helps = saved(path, "answer/1").pop().unwrap()["scaffolds"].clone();
        assert_eq!(helps[0]["scaffold"]["kind"], "solution_before", "the help stays named");
        assert_eq!(state(), "unknown", "elsewhere: {is_elsewhere}");
        assert_eq!(grounds(&app, &asked).1["got"], "wrong");
        let query = json!({"link": asked, "after": null});
        let page = call(&app, json!({"type": "evidence", "query": query}));
        let newest = &page["page"]["items"][0];
        assert_eq!(
            (&newest["now"], &newest["what"]["got"]),
            (&json!(true), &json!("wrong")),
            "{page}"
        );
    }
}

/// What was passed over rests. A solution that was only looked at is no answer, so the word comes.
#[test]
fn a_solution_without_an_answer_does_not_end_the_word() {
    for is_passed_over in [true, false] {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        save(&app, "boat");
        let mut review = Review::start(&app, "one");
        let encounter = review.session["encounter"]["id"].clone();
        review.send("reveal", json!({"encounterId": encounter}));
        if is_passed_over {
            let target = &review.session["encounter"]["parts"][0]["id"];
            let grades = json!([{"partId": target, "quality": null, "way": "remembered", "easy": false}]);
            review.send(
                "submit",
                json!({"response": {"encounterId": encounter, "grades": grades}}),
            );
        }
        let again = Review::start(&app, "two");
        assert_eq!(again.is_over(), is_passed_over, "{}", again.session);
    }
}

#[test]
fn an_erased_answer_takes_what_its_solution_showed_with_it() {
    let there = NativeTestProfile::new();
    let app = open(there.path());
    save(&app, "boat");
    let mut review = Review::start(&app, "one");
    let asked = review.links().remove(0);
    review.answer("missed");
    assert_eq!(Review::start(&app, "two").session["end"], "nothing_helps");

    let secret = [5; 32];
    let peer = format!("{:x}", Sha256::digest(secret));
    let mut from = ProfileStore::open(&there.path().join("profile.sqlite3")).unwrap();
    from.pair_device(&peer, &secret, false).unwrap();
    let before = from.device_batch(&peer, false).unwrap().1;
    let query = mlearn_core::EvidenceQuery {
        link: asked,
        after: None,
    };
    let of = EventId::parse(&from.evidence(&query).unwrap().items[0].id).unwrap();
    let make = |stamp| {
        let erase = json!({"k": "edit/1", "stamp": stamp, "of": of, "change": "erase"});
        Event::parse(&erase.to_string()).unwrap()
    };
    let at = Clock { t: now_ms(), z: 0 };
    let id = EventId::of("test", &["erase"]);
    assert!(from.record_event(&id, at, &[], make).unwrap());
    let kinds = ["answer/1", "meeting/1"];
    assert_eq!(kinds.map(|kind| saved(there.path(), kind).len()), [0, 0]);
    let again = Review::start(&app, "three");
    assert!(!again.is_over(), "{}", again.session);

    // Another device hears of the erasing first, and nothing erased comes back.
    let after = from.device_batch(&peer, false).unwrap().1;
    let here = NativeTestProfile::beside(&there);
    drop(open(here.path()));
    let mut to = ProfileStore::open(&here.path().join("profile.sqlite3")).unwrap();
    to.pair_device(&peer, &secret, false).unwrap();
    let entries = after.iter().chain(&before);
    for entry in entries.filter(|entry| entry.kind == EntryKind::Event) {
        to.receive_entry(&peer, entry).unwrap();
    }
    assert_eq!(kinds.map(|kind| saved(here.path(), kind).len()), [0, 0]);
}

#[test]
fn a_review_counts_as_no_meeting() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let word = json!({"item": "tide:sign/boat", "seen": [], "link": null});
    let meeting = json!({"commandId": "met", "packageId": TIDE, "environment": "watch", "began": now_ms(),
        "source": {"id": "film", "revision": "1"}, "minutesEast": 0, "shownMs": 10, "played": null,
        "things": [{"place": [0, 1], "candidates": [word], "scaffolds": []}],
        "acts": []});
    call(&app, json!({"type": "meet", "meeting": meeting}));
    let counted = || {
        let store = ProfileStore::open(&profile.path().join("profile.sqlite3")).unwrap();
        let dots = [
            "tide:sign/boat",
            "tide:means/boat/sign",
            "tide:means/boat/idea",
        ];
        dots.map(|dot| {
            store
                .dot_meetings(&mlearn_core::history::Dot::parse(dot).unwrap())
                .unwrap()
        })
    };
    let before = counted();
    assert_eq!(before[0].met, 1);
    let mut review = Review::start(&app, "one");
    review.answer("missed");
    assert_eq!(saved(profile.path(), "meeting/1").len(), 2);
    assert_eq!(counted(), before);
}

/// Saves a card for the one grammar item of English. Its package checks some of its questions itself.
fn save_grammar(app: &RuntimeExecutor) {
    let item = format!("{ENGLISH}:grammar/past-simple-negative");
    let met = json!({"packageId": ENGLISH, "expectedRevision": null, "item": item, "seen": []});
    let found = call(app, json!({"type": "look_up", "met": met}))["item"].clone();
    let content = json!({"packageId": ENGLISH, "itemId": item, "sense": null, "sound": "",
        "packageRevision": found["packageRevision"], "phrase": "Past simple negative", "meaning": "",
        "context": "", "notes": "", "examples": [], "source": null, "attachments": []});
    let command = json!({"commandId": "save grammar", "distinct": true, "content": content});
    call(app, json!({"type": "create_material", "command": command}));
}

fn open_with_grammar(root: &Path) -> RuntimeExecutor {
    let app = open_with(root, compiled_plugin(ENGLISH));
    save_grammar(&app);
    app
}

#[test]
fn review_offers_the_questions_that_a_package_checks_itself() {
    let profile = NativeTestProfile::new();
    let app = open_with_grammar(profile.path());
    let settled = learner(&app);
    let packages = held(&settled.0.work).packages.clone();
    // Questions of the same worth take turns, and the name of a command decides whose it is.
    let asked = |turn: &usize| {
        let chosen = settled.choose(&packages, None, &format!("start-{turn}"), now_ms());
        let task = chosen.unwrap().admission?.task?;
        Some(match task.response_spec {
            ResponseSpec::TypedText { .. } => "typed",
            ResponseSpec::ChoiceId { .. } => "chosen",
            ResponseSpec::SelfReport => "rated",
        })
    };
    let kinds: BTreeSet<_> = (0..32).filter_map(|turn| asked(&turn)).collect();
    assert_eq!(kinds, ["chosen", "rated", "typed"].into());

    // Its answer is judged by the package, also when the learner rates it differently.
    let typed = (0..32).find(|turn| asked(turn) == Some("typed")).unwrap();
    let mut review = Review::start(&app, &typed.to_string());
    let encounter = review.session["encounter"].clone();
    assert_eq!(encounter["task"]["responseSpec"]["kind"], "typed_text");
    let id = &encounter["id"];
    let response = json!({"kind": "typed_text", "text": "did not folded"});
    review.send("capture_response", json!({"encounterId": id, "response": response}));
    review.send("reveal", json!({"encounterId": id}));
    let capture = review.session["encounter"]["capture"].clone();
    assert_eq!(capture["feedback"]["parts"][0]["got"], "wrong");
    let grade = json!({"partId": encounter["parts"][0]["id"], "quality": "fluent",
        "way": "remembered", "easy": false});
    let response = json!({"encounterId": id, "captureId": capture["id"], "grades": [grade]});
    review.send("submit", json!({"response": response}));
    let part = saved(profile.path(), "answer/1")[0]["parts"][0].clone();
    assert_eq!((&part["got"], &part["judge"]), (&json!("wrong"), &json!("check")));
}

#[test]
fn home_offers_review_of_the_language_that_is_learned_and_it_stays_there() {
    let profile = NativeTestProfile::new();
    let plugins = vec![tide_plugin(), compiled_plugin(ENGLISH)];
    let runtime = Runtime::open(profile.path(), CodePolicy::MobileBundled, None, plugins);
    let app = RuntimeExecutor::new(runtime.unwrap());
    save(&app, "boat");
    assert_eq!(next_step_of(&app, TIDE), "review");
    assert_eq!(next_step_of(&app, ENGLISH), "defer");
    save_grammar(&app);
    assert_eq!(next_step_of(&app, ENGLISH), "review");

    let mut review = Review::start_in(&app, "one", TIDE);
    assert_eq!(review.session["encounter"]["packageId"], TIDE);
    review.answer("fluent");
    review.send("next", json!({}));
    assert!(review.is_over(), "English still has a question");
    assert_eq!(next_step_of(&app, TIDE), "defer");

    let other = Review::start_in(&app, "two", ENGLISH);
    assert_eq!(other.session["encounter"]["packageId"], ENGLISH);
    // What was begun in one language is not the next step in another.
    assert_eq!(next_step_of(&app, ENGLISH), "resume");
    assert_eq!(next_step_of(&app, TIDE), "defer");
}

#[test]
fn the_brain_is_told_which_options_there_are_and_what_the_answer_shows() {
    let profile = NativeTestProfile::new();
    let app = open_with_grammar(profile.path());
    let askable = learner(&app).askable();
    let (probes, places) = askable.probes(0..askable.all.len(), &JustShown::default(), 1.0);
    let told = |cue: &str| {
        let is_it = |(at, _): &(usize, usize)| askable.question(*at).cue.starts_with(cue);
        &probes[places.iter().position(is_it).expect(cue)]
    };
    let (picked, typed) = (told("Choose the sentence"), told("Complete the negative"));
    assert_eq!((picked.ask.options, typed.ask.options), (2, 0));
    // The answer shows the form and what it means.
    assert_eq!(picked.shows.len(), 2);
    assert_eq!(picked.shows, typed.shows);
    // The wrong sentence of this question belongs to no link.
    assert!(picked.ask.lures.is_empty());

    let mut one = Arc::into_inner(subject("one", None)).unwrap();
    let question = &mut one.told.questions[0];
    let other = LinkEnd::parse("x:other/sense>end").unwrap();
    question.stand_for = vec![question.parts[0].link.clone(), other.clone()];
    let askable = Askable {
        all: Arc::new(vec![(Arc::new(one), 0)]),
        ..Askable::default()
    };
    let (probes, _) = askable.probes([0], &JustShown::default(), 1.0);
    assert_eq!(probes[0].ask.lures, [other]);
}

fn unhelped() -> Value {
    json!({"place": [0, 0], "candidates": [], "scaffolds": []})
}

fn tap(app: &RuntimeExecutor, link: &LinkEnd, said: &str) {
    let item = link.link.as_str().replace("means", "sign");
    let met =
        json!({"packageId": TIDE, "expectedRevision": null, "item": item, "seen": [], "hints": []});
    let tap = json!({"commandId": format!("{link} {said}"), "met": met, "link": link, "said": said,
        "environment": "knowledge", "cue": [], "minutesEast": 0, "thing": unhelped()});
    call(app, json!({"type": "tap", "tap": tap}));
}

fn prepare_list(app: &RuntimeExecutor) {
    let prepare = json!({"commandId": "list", "packageId": TIDE});
    call(
        app,
        json!({"type": "prepare_collection", "command": prepare}),
    );
}

/// The items that may be asked.
fn asked_items(app: &RuntimeExecutor) -> BTreeSet<String> {
    let askable = learner(app).askable();
    let items = askable.all.iter();
    let items = items.filter_map(|(subject, _)| questions::item_of(&subject.candidate));
    items.map(str::to_owned).collect()
}

#[test]
fn a_word_without_a_card_follows_every_change_of_what_is_said_about_it() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    prepare_list(&app);
    let boat = link("boat", "idea");
    let item = BTreeSet::from(["tide:sign/boat".to_owned()]);
    tap(&app, &boat, "known");
    assert_eq!(asked_items(&app), BTreeSet::new());
    let review = Review::start(&app, "known");
    assert_eq!(review.session["end"], "nothing_helps");
    tap(&app, &boat, "unknown");
    let review = Review::start(&app, "unknown");
    assert!(!review.is_over(), "{}", review.session);
    assert_eq!(asked_items(&app), item);
    tap(&app, &boat, "withdraw");
    assert_eq!(asked_items(&app), BTreeSet::new());

    // An answer elsewhere, such as in Practice, makes it a word that can fade.
    let wave = link("wave", "idea");
    tap(&app, &wave, "known");
    assert_eq!(asked_items(&app), BTreeSet::new());
    let at = now_ms() - 30 * DAY;
    answered(profile.path(), "practice", &wave, at, "right");
    assert_eq!(
        asked_items(&app),
        BTreeSet::from(["tide:sign/wave".to_owned()])
    );
}

#[test]
fn what_another_device_says_is_unknown_is_asked_here() {
    let here = NativeTestProfile::new();
    let app = open(here.path());
    prepare_list(&app);
    let boat = link("boat", "idea");
    tap(&app, &boat, "known");
    assert_eq!(asked_items(&app), BTreeSet::new());

    let there = NativeTestProfile::beside(&here);
    let other = open(there.path());
    tap(&other, &boat, "unknown");
    let secret = [5; 32];
    let peer = format!("{:x}", Sha256::digest(secret));
    let [from, mut to] = [there.path(), here.path()].map(|root| {
        let store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
        store.pair_device(&peer, &secret, false).unwrap();
        store
    });
    let (_, batch) = from.device_batch(&peer, false).unwrap();
    for entry in batch.iter().filter(|entry| entry.kind == EntryKind::Event) {
        to.receive_entry(&peer, entry).unwrap();
    }
    assert_eq!(
        asked_items(&app),
        BTreeSet::from(["tide:sign/boat".to_owned()])
    );
}

/// What Home names as the next step.
fn next_step(app: &RuntimeExecutor) -> Value {
    next_step_of(app, TIDE)
}

fn next_step_of(app: &RuntimeExecutor, package: &str) -> Value {
    learner(app);
    let next = json!({"type": "learning_decision", "packageId": package, "outcomeId": null});
    let decision = call(app, next)["decision"].clone();
    assert_eq!(decision["gettingReady"], false, "{decision}");
    decision["action"]["kind"].clone()
}

#[test]
fn home_names_review_whenever_review_has_a_question() {
    let histories: [&[(i64, &str)]; 6] = [
        &[],
        &[(3, "wrong")],
        &[(20, "wrong"), (10, "wrong"), (3, "wrong")],
        &[(40, "right"), (10, "right")],
        &[(190, "right"), (183, "right")],
        &[(60, "right"), (30, "wrong")],
    ];
    for history in histories {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        for sign in ["boat", "wave"] {
            save(&app, sign);
            for (days, got) in history {
                let at = now_ms() - days * DAY;
                let name = format!("{sign} {days}");
                answered(profile.path(), &name, &link(sign, "idea"), at, got);
            }
        }
        assert_eq!(next_step(&app), "review", "{history:?}");
        let mut review = Review::start(&app, "one");
        assert!(!review.is_over(), "{history:?}");
        while !review.is_over() {
            review.answer("fluent");
            review.send("next", json!({}));
        }
        assert_eq!(next_step(&app), "defer", "{history:?}");
        assert!(Review::start(&app, "two").is_over(), "{history:?}");
    }
}

/// Gives Tide a list to plan for with these signs, and a plan for a day so many days from now.
fn plan(app: &RuntimeExecutor, root: &Path, signs: &[&str], days: i64) {
    let name = |name: &str| format!("{TIDE}:{name}");
    let db = rusqlite::Connection::open(root.join("profile.sqlite3")).unwrap();
    let sql = "SELECT description FROM item_lists WHERE package_id=?1";
    let description: String = db.query_row(sql, [TIDE], |row| row.get(0)).unwrap();
    let mut description: Value = serde_json::from_str(&description).unwrap();
    description["scopes"] =
        json!([{"id": name("exam"), "label": "Exam", "color": null, "attribution": "Invented"}]);
    description["outcomes"] = json!([{"id": name("list"), "label": "Exam", "provenance": "community_list",
        "attribution": "Invented", "assessments": [],
        "groups": [{"id": name("group"), "label": "Exam", "member": {"kind": "scope", "id": name("exam")}}],
        "requirements": [{"id": name("understand it"), "label": "Understand", "groups": [name("group")],
            "ability": name("understand")}]}]);
    let sql = "UPDATE item_lists SET description=?1";
    assert_eq!(db.execute(sql, [description.to_string()]).unwrap(), 1);
    for sign in signs {
        let sql = "INSERT INTO collection_scopes VALUES(?1,?2,?3)";
        db.execute(sql, [TIDE, &format!("tide:sign/{sign}"), &name("exam")])
            .unwrap();
    }
    let sql = "SELECT date('now',?1||' day')";
    let day: String = db.query_row(sql, [days], |row| row.get(0)).unwrap();
    let goal = json!({"packageId": TIDE, "outcomeId": name("list"), "groups": [name("group")],
        "deadline": day, "dailyMinutes": null, "revision": 0});
    call(
        app,
        json!({"type": "save_plan_goal", "command": {"commandId": "plan", "goal": goal}}),
    );
}

/// Every item Review asks about until it ends.
fn asked_until_the_end(app: &RuntimeExecutor) -> BTreeSet<String> {
    let mut review = Review::start(app, "all");
    let mut asked = BTreeSet::new();
    while !review.is_over() {
        let links = review.links().into_iter();
        asked.extend(links.map(|link| link.link.as_str().replace("means", "sign")));
        review.answer("fluent");
        review.send("next", json!({}));
    }
    asked
}

#[test]
fn a_plan_adds_its_words_and_silences_nothing_that_was_answered() {
    let words = |signs: &[&str]| -> BTreeSet<String> {
        signs
            .iter()
            .map(|sign| format!("tide:sign/{sign}"))
            .collect()
    };
    for (in_days, asked) in [(-2, words(&["boat"])), (14, words(&["boat", "wave"]))] {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        prepare_list(&app);
        for (days, got) in [(60, "right"), (40, "wrong"), (20, "wrong")] {
            let at = now_ms() - days * DAY;
            answered(
                profile.path(),
                &format!("{days}"),
                &link("boat", "idea"),
                at,
                got,
            );
        }
        plan(&app, profile.path(), &["wave"], in_days);
        learner(&app);
        assert_eq!(asked_until_the_end(&app), asked, "a plan in {in_days} days");
    }
}

#[test]
fn a_plan_that_passes_while_the_app_is_open_leaves_what_was_answered() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    prepare_list(&app);
    for (days, got) in [(60, "right"), (40, "wrong"), (20, "wrong")] {
        let (name, at) = (format!("{days}"), now_ms() - days * DAY);
        answered(profile.path(), &name, &link("boat", "idea"), at, got);
    }
    plan(&app, profile.path(), &["wave"], 14);
    let settled = learner(&app);
    let packages = held(&settled.0.work).packages.clone();
    let chosen = |now| settled.choose(&packages, None, "one", now).unwrap();
    assert_eq!(chosen(now_ms()).goals, [&format!("{TIDE}:list"), "own"]);
    let later = chosen(now_ms() + 20 * DAY);
    assert_eq!(later.goals, ["own"]);
    let asked = later.admission.expect("the answered word");
    assert_eq!(asked.item.as_deref(), Some("tide:sign/boat"));
}

#[test]
fn a_refused_card_is_only_passed_over_once_its_package_was_asked_again() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let settled = learner(&app);
    // What was kept about the card no longer fits it.
    let db = rusqlite::Connection::open(profile.path().join("profile.sqlite3")).unwrap();
    let other = "UPDATE materials SET content=json_set(content,'$.itemId','tide:sign/wave')";
    assert_eq!(db.execute(other, []).unwrap(), 1);
    learner(&app);
    let store = settled.store().unwrap();
    assert_eq!(settled.askable().mark, store.candidate_mark().unwrap());
    let packages = held(&settled.0.work).packages.clone();
    let is_asked = || {
        let chosen = settled.take(&store, &packages, None, now_ms(), 1, Effort::Look);
        chosen.unwrap().map(|chosen| chosen.admission.is_some())
    };
    assert_eq!(is_asked(), None);
    // The worker ended a step that it began before.
    assert_eq!(is_asked(), None);
    learner(&app);
    assert_eq!(is_asked(), Some(true));
}

/// What a package would have to say so that it refuses its own questions.
fn refuse_all(learner: &Learner) {
    let mut lock = learner.0.askable.write().unwrap();
    let subjects = lock.subjects.iter().map(|subject| {
        let mut told = subject.told.clone();
        for question in &mut told.questions {
            question.id = "x:another".into();
        }
        Arc::new(Subject {
            candidate: subject.candidate.clone(),
            stamp: subject.stamp.clone(),
            told,
            near: subject.near.clone(),
        })
    });
    let subjects: Vec<_> = subjects.collect();
    let places = subjects.iter().flat_map(|subject| {
        (0..subject.told.questions.len()).map(move |place| (subject.clone(), place))
    });
    *lock = Arc::new(Askable {
        all: Arc::new(places.collect()),
        subjects: subjects.clone(),
        ..(**lock).clone()
    });
}

#[test]
fn home_does_not_wait_for_ever_for_a_card_its_package_goes_on_refusing() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let settled = learner(&app);
    let is_waiting = |answer: Result<bool, Failure>| matches!(answer, Err(Failure::Told(_)));
    refuse_all(&settled);
    assert!(is_waiting(settled.has_question(TIDE, now_ms())));
    // The worker reads it again, and it is still refused.
    learner(&app);
    refuse_all(&settled);
    for _ in 0..2 {
        assert!(!settled.has_question(TIDE, now_ms()).unwrap());
        assert!(held(&settled.0.work).changed.is_empty());
    }
}

#[test]
fn home_leaves_looking_at_everything_to_the_worker() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let mut review = Review::start(&app, "one");
    review.answer("fluent");
    review.send("next", json!({}));
    assert!(review.is_over());
    let settled = learner(&app);
    // A long list keeps only what can win, and that was nothing.
    let through = settled.askable().with_short(shortlist::Short::default());
    *settled.0.askable.write().unwrap() = Arc::new(through);
    assert!(!settled.has_question(TIDE, now_ms()).unwrap());
    held(&settled.0.swept).0 -= STALE_MS;
    let answer = settled.has_question(TIDE, now_ms());
    assert!(matches!(answer, Err(Failure::Told(_))));
    learner(&app);
    assert!(!settled.has_question(TIDE, now_ms()).unwrap());
}

#[test]
fn waiting_until_the_learner_is_ready_takes_no_place_of_another_call() {
    let profile = NativeTestProfile::new();
    let mut app = open(profile.path());
    app.patience = Duration::ZERO;
    let _working = [(); 3].map(|()| app.admit().unwrap());
    assert_eq!(
        ask(&app, json!({"type": "snapshot"}))["failure"]["kind"],
        "busy"
    );
    let ready = call(&app, json!({"type": "learner_ready"}));
    assert_eq!(ready["ready"], true);
}

#[test]
fn a_second_miss_asks_what_it_was_taken_for() {
    let missed_again = |history: &[(LinkEnd, i64, &str)], sign: &str| {
        let profile = NativeTestProfile::new();
        let app = open(profile.path());
        save(&app, sign);
        for (link, days, got) in history {
            let name = format!("{link} {days}");
            let at = now_ms() - days * DAY;
            answered(profile.path(), &name, link, at, got);
        }
        let mut review = Review::start(&app, "one");
        let asked = review.links();
        review.answer("missed");
        let question = review.session["mixUp"].clone();
        if !question.is_null() {
            // What the card showed stays beside the guesses.
            assert!(question["answer"].as_str().is_some_and(|answer| !answer.is_empty()));
            let guess = &question["guesses"][0]["link"];
            review.send(
                "mix_up",
                json!({"answer": {"kind": "guess", "link": guess}}),
            );
            assert!(review.session["mixUp"].is_null());
        }
        (asked, question["guesses"].clone())
    };
    // Tide says only of a boat what it is taken for. Its other direction is known too well to ask.
    let (sign, idea) = (link("boat", "sign"), link("boat", "idea"));
    let history = [
        (idea.clone(), 90, "right"),
        (idea.clone(), 30, "right"),
        (idea, 1, "right"),
        (sign.clone(), 3, "wrong"),
    ];
    let (asked, guesses) = missed_again(&history, "boat");
    assert_eq!(asked, [sign]);
    let guesses = guesses.as_array().expect("a question").iter();
    let guesses: Vec<_> = guesses.map(|guess| guess["link"].clone()).collect();
    assert_eq!(guesses, [json!(link("wave", "sign"))]);

    // Without a likely guess nothing is asked, whichever direction comes.
    let history = ["sign", "idea"].map(|end| (link("wave", end), 3, "wrong"));
    assert!(missed_again(&history, "wave").1.is_null());
}

/// Practice of one sign with the signs beside it as its other options, as a test asks it.
fn choose_among(app: &RuntimeExecutor, root: &Path, sign: &str, others: &[&str]) -> Value {
    let settled = learner(app);
    let package = held(&settled.0.work).packages[TIDE].clone();
    let revision = package.revision().unwrap();
    let ability = "example.tide:sign".to_owned();
    let target = format!("tide:sign/{sign}");
    let choice = mlearn_core::ChoiceRequest {
        seed: 7,
        distractors: others.iter().map(|other| format!("tide:sign/{other}")).collect(),
    };
    let work = questions::work(&package);
    let abilities = std::slice::from_ref(&ability);
    let mut asked = work.item_questions(&target, Some(abilities), Some(&choice)).unwrap();
    let asked = asked.remove(0);
    let admission = ReviewAdmission {
        work_id: ReviewWorkId("choice".into()),
        subject: ReviewSubject::Item { item_id: target.clone() },
        package_id: TIDE.into(),
        package_version: package.manifest.version.clone(),
        package_revision: revision.clone(),
        item: Some(target.clone()),
        question: asked.question,
        source: None,
        task: Some(asked.task),
        meant: asked.meant,
    };
    let start = json!({"commandId": "start", "sessionId": "choice", "mode": {"kind": "item_practice",
        "items": [{"packageId": TIDE, "packageRevision": revision, "itemId": target,
            "abilities": [ability], "source": null}]}});
    let mut store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
    let start = serde_json::from_value(start).unwrap();
    let commit = store.review_start(&start, &[admission], now_ms() / 1_000).unwrap();
    serde_json::to_value(commit.session).unwrap()
}

#[test]
fn a_wrong_option_is_saved_with_its_link_and_shows_as_a_possible_mix_up() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "wave");
    save(&app, "boat");
    let (wave, boat) = (link("wave", "sign"), link("boat", "sign"));
    // Tide itself does not say that a wave is taken for anything.
    assert!(learner(&app).guesses(&wave).is_empty());

    let session = choose_among(&app, profile.path(), "wave", &["boat", "still"]);
    let encounter = session["encounter"].clone();
    // The links would tell which option is right.
    assert!(!encounter.to_string().contains(&boat.to_string()));
    let options = encounter["task"]["responseSpec"]["options"].as_array().unwrap();
    let taken = options.iter().find(|option| option["label"] == "boat").unwrap();
    let mut review = Review { app: &app, session };
    let id = &encounter["id"];
    let response = json!({"kind": "choice_id", "id": taken["id"]});
    review.send("capture_response", json!({"encounterId": id, "response": response}));
    review.send("reveal", json!({"encounterId": id}));
    let shown = review.session["encounter"].clone();
    assert!(!shown.to_string().contains(&boat.to_string()));
    let grade = json!({"partId": encounter["parts"][0]["id"], "quality": "missed",
        "way": "remembered", "easy": false});
    let response = json!({"encounterId": id, "captureId": shown["capture"]["id"], "grades": [grade]});
    review.send("submit", json!({"response": response}));

    let chose = saved(profile.path(), "answer/1")[0]["resp"]["chose"].clone();
    let at = chose["chosen"].as_u64().unwrap() - 1;
    assert_eq!(chose["options"][usize::try_from(at).unwrap()]["link"], json!(boat));
    let explained = saved(profile.path(), "def/1");
    let explains = |link: &LinkEnd| explained.iter().any(|def| def["link"] == json!(link.link));
    assert!(explains(&wave) && explains(&boat));
    let settled = learner(&app);
    settled.catch_up(&settled.store().unwrap()).unwrap();
    let guesses = settled.guesses(&wave).into_iter();
    assert_eq!(guesses.map(|guess| guess.link).collect::<Vec<_>>(), [boat]);
}

#[test]
fn half_a_year_away_leaves_no_pile() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    save(&app, "wave");
    for (at, sign) in ["boat", "wave"].iter().enumerate() {
        for days in [200, 190, 183] {
            let name = format!("{sign}-{days}");
            let when = now_ms() - days * DAY + at as i64;
            answered(profile.path(), &name, &link(sign, "idea"), when, "right");
        }
    }
    let mut review = Review::start(&app, "back");
    assert!(review.session["total"].is_null());
    review.answer("fluent");
    // The learner stops after one, and nothing was counted that waits for them.
    review.send("pause", json!({}));
    let text = review.session.to_string();
    assert!(!text.contains("due") && !text.contains("overdue"), "{text}");
    review.send("resume", json!({}));
    review.send("next", json!({}));
    assert_eq!(saved(profile.path(), "pick/1").len(), 2);
}

/// So often missed that it seems to fade within seconds: without an end, it would take turns with
/// the other one for ever.
#[test]
fn what_is_missed_again_and_again_is_let_go_after_a_few_tries() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    let links = ["boat", "wave"].map(|sign| ["sign", "idea"].map(|end| link(sign, end)));
    save(&app, "boat");
    save(&app, "wave");
    let missed = |ago: i64| {
        for link in links.as_flattened() {
            let name = format!("{link} {ago}");
            answered(profile.path(), &name, link, now_ms() - ago, "wrong");
        }
    };
    (1..=30).rev().for_each(|days| missed(days * DAY));
    learner(&app);
    assert!(!Review::start(&app, "today").is_over());
    missed(20_000);
    learner(&app);
    let mut asked = Vec::new();
    let mut miss_everything = |id: &str| {
        let mut review = Review::start(&app, id);
        while !review.is_over() {
            asked.extend(review.links());
            let tries = |link: &LinkEnd| asked.iter().filter(|one| *one == link).count();
            // One miss was there before.
            assert!(links.as_flattened().iter().all(|link| tries(link) <= 2), "{asked:?}");
            assert!(asked.windows(2).all(|two| two[0] != two[1]), "{asked:?}");
            review.answer("missed");
            review.send("next", json!({}));
        }
        let is_missed = review.session["completed"] != 0;
        let end = if is_missed { "missed_rests" } else { "nothing_helps" };
        assert_eq!(review.session["end"], end, "{}", review.session);
        asked.len()
    };
    assert!(miss_everything("again") > 0);

    // A device whose clock runs a day ahead changes nothing about that.
    let ahead = now_ms() + DAY;
    let still = link("still", "idea");
    answered(profile.path(), "ahead", &still, ahead, "right");
    let settled = learner(&app);
    miss_everything("ahead");
    // Nor does it hold back anything when that day comes.
    missed(-DAY);
    learner(&app);
    let packages = held(&settled.0.work).packages.clone();
    let later = settled.choose(&packages, None, "later", ahead + 60_000).unwrap();
    assert!(later.admission.is_some());
}

/// Else a page that waits for the brain holds up quitting for all of its patience.
#[test]
fn nobody_waits_for_the_brain_while_the_app_closes() {
    let profile = NativeTestProfile::new();
    let app = Arc::new(open(profile.path()));
    save(&app, "boat");
    // The package answers nobody, so the brain does not get ready.
    let slot = app.guest.lock().unwrap();
    app.cancel_scoped_operations().unwrap();
    let (answered, answer) = std::sync::mpsc::channel();
    let asking = app.clone();
    let waiting = std::thread::spawn(move || {
        let ready = ask(&asking, json!({"type": "learner_ready"}));
        answered.send(ready).unwrap();
    });
    let reply = answer.recv_timeout(std::time::Duration::from_secs(5));
    drop(slot);
    waiting.join().unwrap();
    assert_eq!(reply.unwrap()["type"], "learner_ready");
}

#[test]
fn the_cache_can_be_deleted_at_any_time() {
    let profile = NativeTestProfile::new();
    let app = open(profile.path());
    save(&app, "boat");
    let before = learner(&app).askable().all.len();
    drop(app);
    let cache = profile.path().join("brain-cache.sqlite3");
    assert!(cache.exists());
    std::fs::remove_file(&cache).unwrap();
    let app = open(profile.path());
    assert_eq!(learner(&app).askable().all.len(), before);
}

fn subject(name: &str, share: Option<f64>) -> Arc<Subject> {
    let link = LinkEnd::parse(&format!("x:{name}/sense>end")).unwrap();
    let part = questions::Part {
        link,
        kind: "x sense>end".into(),
    };
    let question = questions::Question {
        id: name.into(),
        cue: name.into(),
        parts: vec![part],
        given_away: Vec::new(),
        options: 0,
        stand_for: Vec::new(),
        shows: Vec::new(),
    };
    Arc::new(Subject {
        candidate: mlearn_storage::Candidate::Item {
            package_id: "x".into(),
            item_id: format!("x:{name}"),
            link: None,
        },
        stamp: String::new(),
        told: Told {
            questions: vec![question],
            share,
        },
        near: OnceLock::new(),
    })
}

/// Two words that are near each other, as both of them say it.
fn alike(one: &str, other: &str, confuses: Option<f64>) -> mlearn_core::package::Bridge {
    let link = |name: &str| LinkEnd::parse(&format!("x:{name}/sense>end")).unwrap();
    mlearn_core::package::Bridge {
        kind: "alike".into(),
        from: link(one),
        to: link(other),
        helps: None,
        confuses,
    }
}

#[test]
fn only_what_is_easily_mixed_up_is_a_guess_the_likeliest_first() {
    let word = subject("promise", None);
    let near = [
        ("assure", None),
        ("never", Some(0.0)),
        ("premises", Some(0.1)),
        ("premise", Some(0.25)),
    ];
    let bridges = near.map(|(other, confuses)| alike("promise", other, confuses));
    let shown = bridges.iter().zip(near);
    let shown = shown.map(|(bridge, (other, _))| (bridge.to.clone(), other.to_owned()));
    let shown = shown.collect();
    let bridges = bridges.into();
    word.near.get_or_init(|| Near { bridges, shown });
    let askable = Askable {
        subjects: vec![word],
        ..Askable::default()
    };
    let asked = LinkEnd::parse("x:promise/sense>end").unwrap();
    let guesses = askable.easily_mixed_up(&asked);
    let guesses: Vec<_> = guesses.iter().map(|(_, shown)| shown.as_str()).collect();
    assert_eq!(guesses, ["premise", "premises"]);
}

#[test]
fn neither_a_large_map_nor_likely_mix_ups_move_a_number() {
    let answered_words = 80;
    let word = |at: usize, share, confuses| {
        let word = subject(&at.to_string(), share);
        // Each answered word is near the next one, and near many that were never answered.
        let next = (at + 1) % answered_words;
        let near = [next, at + 500, at + 900]
            .map(|other| alike(&at.to_string(), &other.to_string(), confuses));
        let near = Near {
            bridges: near.into(),
            shown: BTreeMap::new(),
        };
        word.near.get_or_init(|| near);
        word
    };
    let history: Vec<Record> = (0..1_500)
        .map(|at| {
            let word = at * 7 % answered_words;
            let got = if at % 6 == 0 { "wrong" } else { "right" };
            let answer = json!({"k": "answer/1", "environment": "review", "rel": {"x": "1"}, "cue": [], "scaffolds": [],
                "origin": {"by": "here", "c": at + 1, "t": at as i64 * DAY / 5, "z": 0}, "task": "asked",
                "parts": [{"need": format!("x:{word}/sense>end"), "got": got, "judge": "check"}]});
            Record {
                id: EventId::of("test", &[&at.to_string()]),
                event: Event::parse(&answer.to_string()).unwrap(),
            }
        })
        .collect();
    let links: Vec<_> = (0..answered_words)
        .map(|at| LinkEnd::parse(&format!("x:{at}/sense>end")).unwrap())
        .collect();
    let kinds = links
        .iter()
        .map(|link| (link.clone(), "x sense>end".to_owned()));
    let kinds: BTreeMap<_, _> = kinds.collect();
    let believes = |words: usize, confuses| {
        let share = |at| (at % 3 > 0).then(|| 1e-6 * (at + 1) as f64);
        let words = (0..words).map(|at| word(at, share(at), confuses));
        let askable = Askable {
            subjects: words.collect(),
            ..Askable::default()
        };
        let map = askable.map(kinds.clone(), Vec::new());
        let mut brain = Brain::new(&map);
        brain.take_all(&history);
        let now = 400 * DAY;
        let chances = links.iter().map(|link| brain.chance(link, now));
        let chances: Vec<_> = chances.collect();
        assert!(chances.iter().all(|chance| chance.works_out > 0.0));
        (
            map.links.len(),
            format!("{chances:?} {:?}", brain.learning()),
        )
    };
    let (small, large) = (believes(answered_words, None), believes(3_000, None));
    assert_eq!((small.0, large.0), (80, 3_000));
    assert!(small.1 == large.1);
    assert!(small == believes(answered_words, Some(0.3)));
}

#[test]
fn a_word_without_a_number_is_not_put_behind_rare_words() {
    let subjects = [
        subject("rare", Some(0.2e-6)),
        subject("rarer", Some(0.1e-6)),
        subject("unknown", None),
        subject("common", Some(900e-6)),
    ];
    let askable = Askable {
        subjects: subjects.into(),
        ..Askable::default()
    };
    let askable = askable.complete(&[], &Askable::default());
    let brain = Brain::new(&askable.map(BTreeMap::new(), Vec::new()));
    let (probes, _) = askable.probes(0..4, &JustShown::default(), 0.1);
    let choice = brain.next(&probes, &[], &review(), 0, 0);
    let value = |name: &str| {
        let mut options = choice.options.iter();
        let found = options.find(|option| option.name.starts_with(&format!("{name}: ")));
        found
            .unwrap_or_else(|| panic!("{name}: {:?}", choice.options))
            .value
    };
    assert!(value("unknown") > value("rare") && value("rare") > value("rarer"));
    assert!(value("common") > value("unknown"));
}

/// An import brings thousands of questions at once, all of them equally good. Whoever asks before they
/// are compared must not choose among all: what was possible is saved with each choice.
#[test]
fn very_many_new_questions_wait_until_they_are_compared() {
    let with = |count: usize, before: &Askable| {
        let new = (before.subjects.len()..count).map(|at| subject(&at.to_string(), None));
        let askable = Askable {
            subjects: before.subjects.iter().cloned().chain(new).collect(),
            ..Askable::default()
        };
        askable.complete(&[], before)
    };
    let possible = |askable: &Askable| {
        let brain = Brain::new(&askable.map(BTreeMap::new(), Vec::new()));
        let first = askable.short.first.iter().copied();
        let (probes, _) = askable.probes(first, &JustShown::default(), 0.1);
        // "Nothing" is always possible too.
        brain.next(&probes, &[], &review(), 0, 0).options.len() - 1
    };
    let few = with(10, &Askable::default());
    assert_eq!(possible(&few), 10);
    assert_eq!(
        possible(&with(15, &few)),
        15,
        "a few new ones can win at once"
    );
    let many = with(9_000, &few);
    assert_eq!(possible(&many), 10);
    assert_eq!(many.short.spare.len(), 9_000, "none of them is lost");
}

/// A word a film just spoke: Review asks what it means, and its sound comes along. The answer
/// says what was given away, in the words the chooser was told it.
#[test]
fn what_was_just_shown_comes_along_and_proves_nothing() {
    let profile = NativeTestProfile::new();
    let app = open_with(profile.path(), japanese_plugin());
    let item = "jmdict:1175140";
    let met = json!({"packageId": JAPANESE, "expectedRevision": null, "item": item, "seen": [], "hints": []});
    let look_up = || call(&app, json!({"type": "look_up", "met": met}))["item"].clone();
    let found = look_up();
    let content = json!({"packageId": JAPANESE, "itemId": item, "sense": null, "sound": "",
        "packageRevision": found["packageRevision"], "phrase": "駅", "meaning": "station",
        "context": "", "notes": "", "examples": [], "source": null, "attachments": []});
    let command = json!({"commandId": "save", "distinct": true, "content": content});
    call(&app, json!({"type": "create_material", "command": command}));
    let word = json!({"item": item, "seen": [], "link": null});
    let meeting = json!({"commandId": "met", "packageId": JAPANESE, "environment": "watch", "began": now_ms(),
        "source": {"id": "film", "revision": "1"}, "minutesEast": 0, "shownMs": 10, "played": null,
        "things": [{"place": [0, 3], "candidates": [word], "scaffolds": ["sound_above"]}],
        "acts": []});
    call(&app, json!({"type": "meet", "meeting": meeting}));

    let mut review = Review::start(&app, "one");
    let (given, unseen): (Vec<_>, Vec<_>) = review
        .links()
        .into_iter()
        .partition(|link| link.end.as_str() == "sound");
    assert_eq!((given.len(), unseen.len()), (1, 1));
    review.answer("fluent");
    let saved = saved(profile.path(), "answer/1");
    assert_eq!(
        saved[0]["scaffolds"],
        json!([{"ms": 0, "scaffold": {"kind": "solution_before", "gives": {given[0].to_string(): "all"}}}])
    );

    // Neither what the learner sees nor the brain takes the sound for proven.
    let states = look_up()["states"].clone();
    let state = |link: &LinkEnd| {
        let mut states = states.as_array().unwrap().iter();
        let state = states.find(|state| state["link"] == link.to_string());
        state.map(|state| state["state"].clone())
    };
    assert_eq!(state(&unseen[0]), Some(json!("known")));
    assert_eq!(state(&given[0]), None);
    let asked = [&unseen[0], &given[0]].map(|link| LinkAsked {
        link: link.clone(),
        kind: "written".into(),
    });
    let query = LinkChanceQuery {
        package_id: JAPANESE.into(),
        links: asked.into(),
    };
    let chances = learner(&app).chances(&query, now_ms()).unwrap().unwrap();
    assert_eq!([chances[0].answers, chances[1].answers], [1.0, 0.0]);

    // The answer showed the other direction as well, so nothing is left to ask.
    review.send("next", json!({}));
    assert!(review.is_over(), "{}", review.session);
}

/// What an import brings can be very much, and older than everything else. Whoever asks for the next
/// question never works it in. What the learner answers here counts at once.
#[test]
fn copied_answers_wait_for_the_worker_and_the_learners_own_do_not() {
    let profile = NativeTestProfile::new();
    let copy = |link: &LinkEnd, first: i64, days_ago: i64, count: i64| {
        let answers = (first..first + count).map(|at| {
            let t = now_ms() - days_ago * DAY + at * 1_000;
            let answer = json!({"k": "answer/1", "environment": "outside", "rel": {TIDE: "1"}, "cue": [], "scaffolds": [],
                "origin": {"key": format!("copy-{at}"), "t": t}, "task": "old",
                "item": {"item": format!("card-{}", at % 10), "question": "old"},
                "parts": [{"need": link, "got": if at % 3 == 0 { "wrong" } else { "right" }, "judge": "outside"}]});
            match Event::parse(&answer.to_string()).unwrap() {
                Event::Answer(answer) => answer,
                _ => unreachable!(),
            }
        });
        let mut store = ProfileStore::open(&profile.path().join("profile.sqlite3")).unwrap();
        store
            .import_answers(answers.collect(), &[meant(link)])
            .unwrap();
    };
    let (boat, water) = (link("boat", "idea"), link("water", "idea"));
    drop(open(profile.path()));
    copy(&boat, 0, 400, 600);
    answered(profile.path(), "before", &water, now_ms() - DAY, "right");
    let app = open(profile.path());
    let asked = learner(&app);
    let answers = |learner: &Learner, link: &LinkEnd| {
        let query = LinkChanceQuery {
            package_id: TIDE.into(),
            links: vec![LinkAsked {
                link: link.clone(),
                kind: "means".into(),
            }],
        };
        learner.chances(&query, now_ms()).unwrap().unwrap()[0].answers
    };
    let (known, own) = (answers(&asked, &boat), answers(&asked, &water));
    assert!(known > 0.0 && own > 0.0);
    // Without the worker nobody is left who could work anything in.
    asked.0.is_closed.store(true, Ordering::Release);
    drop(held(&asked.0.work));
    asked.0.changed.notify_all();
    copy(&boat, 600, 800, 40);
    answered(profile.path(), "own", &water, now_ms(), "right");
    assert!(
        answers(&asked, &water) > own,
        "the own answer counts at once"
    );
    assert_eq!(answers(&asked, &boat), known, "what was copied waits");
    assert_eq!(
        asked.uncounted().unwrap(),
        10,
        "and nobody is told otherwise"
    );
    drop((app, asked));
    let app = open(profile.path());
    let whole = learner(&app);
    let now = now_ms();
    assert!(answers(&whole, &boat) > known, "it counts in the end");
    assert_eq!(whole.uncounted().unwrap(), 0);
    // Worked in behind a running app it comes to the same as read from the start.
    copy(&water, 640, 700, 400);
    let behind = numbers(&learner(&app), &[boat.clone(), water.clone()], now);
    drop((app, whole));
    let app = open(profile.path());
    assert_eq!(behind, numbers(&learner(&app), &[boat, water], now));
}
