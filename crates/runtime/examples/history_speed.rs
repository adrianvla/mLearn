//! How long one save takes with a long history. Usage: history_speed [answers]
#[path = "../../storage/tests/support/review.rs"]
pub mod review;
use mlearn_core::{history::*, *};
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPlugin, Runtime, RuntimeExecutor, catalog::Manifest};
use mlearn_storage::{Clock, ProfileStore};
use review::{mutation, response};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Instant};

const ENGLISH: &str = "org.mlearn.english";
const CARDS: usize = 1_024;

fn english() -> BundledPlugin {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let read = |path: &str| fs::read(artifacts.join(path)).unwrap();
    let manifests: Vec<Manifest> = serde_json::from_slice(&read("bundle.json")).unwrap();
    let manifest = manifests.into_iter().find(|m| m.id == ENGLISH).unwrap();
    BundledPlugin {
        code: read(&manifest.code.path),
        assets: manifest
            .assets
            .iter()
            .map(|(key, artifact)| (key.clone(), read(&artifact.path).into()))
            .collect(),
        manifest,
    }
}

fn send(app: &RuntimeExecutor, request: &Value) -> Value {
    let reply: Value = serde_json::from_str(&app.execute(&request.to_string())).unwrap();
    assert_ne!(reply["type"], "error", "{request} -> {reply}");
    reply
}

fn review(app: &RuntimeExecutor, command: &ReviewCommand) -> ReviewSession {
    let reply = send(app, &json!({"type": "review", "command": command}));
    serde_json::from_value(reply["commit"]["session"].clone()).unwrap()
}

fn start(app: &RuntimeExecutor, name: &str) -> ReviewSession {
    let start = ReviewStart {
        command_id: format!("{name}-start"),
        session_id: ReviewSessionId(name.into()),
        mode: ReviewMode::Finite {
            limit: 128,
            package_id: None,
        },
    };
    review(app, &ReviewCommand::Start { start })
}

fn rate(
    app: &RuntimeExecutor,
    session: &ReviewSession,
    id: &str,
    times: &mut Vec<f64>,
) -> ReviewSession {
    let encounter = session.encounter.as_ref().unwrap();
    let reveal = ReviewCommand::Reveal {
        mutation: mutation(session, &format!("{id}-show")),
        encounter_id: encounter.id.clone(),
        drawn: Vec::new(),
    };
    let shown = review(app, &reveal);
    let submit = ReviewCommand::Submit {
        mutation: mutation(&shown, &format!("{id}-rate")),
        response: response(&shown, Some(AttemptQuality::Fluent)),
    };
    let since = Instant::now();
    let rated = review(app, &submit);
    times.push(since.elapsed().as_secs_f64() * 1e3);
    if rated.state != ReviewSessionState::Active || rated.encounter.is_some() {
        return rated;
    }
    review(
        app,
        &ReviewCommand::Next {
            mutation: mutation(&rated, &format!("{id}-next")),
        },
    )
}

fn memory() -> u64 {
    let id = std::process::id().to_string();
    let ps = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &id])
        .output()
        .unwrap();
    String::from_utf8(ps.stdout)
        .unwrap()
        .trim()
        .parse::<u64>()
        .unwrap()
        / 1024
}

fn report(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
    println!(
        "{what}: {} times, half under {:.1} ms, 99% under {:.1} ms, slowest {:.1} ms",
        times.len(),
        at(0.5),
        at(0.99),
        at(1.0)
    );
}

fn main() {
    let answers: usize = std::env::args()
        .nth(1)
        .map_or(140_000, |n| n.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("profile");
    let open = || {
        RuntimeExecutor::new(
            Runtime::open(&root, CodePolicy::MobileBundled, None, vec![english()]).unwrap(),
        )
    };
    let app = open();
    for n in 0..CARDS {
        let content = json!({"packageId": ENGLISH, "targetId": null, "packageRevision": null, "sense": null,
            "phrase": format!("card {n}"), "sound": "", "meaning": format!("meaning {n}"), "context": "",
            "notes": "", "examples": [], "source": null, "attachments": []});
        send(
            &app,
            &json!({"type": "create_material", "command": {"commandId": format!("card-{n}"), "content": content, "distinct": true}}),
        );
    }
    // One round through all cards tells the names of their questions.
    let mut cards = Vec::new();
    for round in 0..CARDS / 128 {
        let mut session = start(&app, &format!("first-{round}"));
        while let Some(shown) = session.encounter.clone() {
            let ReviewSubject::Material { material_id, .. } = shown.subject.clone() else {
                panic!("a card")
            };
            cards.push((
                material_id.0,
                shown.probe_id.clone(),
                shown.targets[0].link.clone(),
            ));
            session = rate(
                &app,
                &session,
                &format!("first-{round}-{}", cards.len()),
                &mut Vec::new(),
            );
        }
    }
    drop(app);
    println!("{} questions", cards.len());

    let since = Instant::now();
    let mut store = ProfileStore::open(&root.join("profile.sqlite3")).unwrap();
    let meaning = format!("{ENGLISH}:meaning");
    let ability = package::Ability {
        id: meaning.clone(),
        label: "Meaning".into(),
        kind: "written".into(),
        end: End::parse("sense").unwrap(),
    };
    store.keep_abilities(ENGLISH, &[ability]).unwrap();
    let begin = 1_400_000_000_000_i64;
    let mut dice = 7_u64;
    let mut roll = |below: usize| {
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (dice >> 33) as usize % below
    };
    for n in 0..answers {
        // A fifth of the answers is on the cards that are reviewed later, three of them very often.
        let card = match roll(10) {
            0 => Some(roll(3)),
            1 => Some(roll(cards.len())),
            _ => None,
        };
        let (item, on) = match card {
            Some(card) => {
                let (item, question, link) = cards[card].clone();
                (Some(ItemQuestion { item, question }), link)
            }
            None => (
                None,
                LinkEnd::parse(&format!("en:other/{}>sense", roll(6_000))).unwrap(),
            ),
        };
        let meant = Event::Def(Def {
            pkg: ENGLISH.into(),
            rel: "1".into(),
            kind: "written".into(),
            ends: ["form", "sense"]
                .map(|end| {
                    let shown = Shown {
                        ch: "text".into(),
                        v: "a word".into(),
                        span: None,
                        writing: None,
                    };
                    let meaning = EndMeaning {
                        dot: Dot::parse(&format!("{}/{end}", on.link)).unwrap(),
                        shown: vec![shown],
                    };
                    (End::parse(end).unwrap(), meaning)
                })
                .into(),
            link: on.link.clone(),
            place: None,
        });
        let got = if roll(8) == 0 { Got::Wrong } else { Got::Right };
        let make = |stamp| {
            Event::Answer(Answer {
                origin: Origin::Device(stamp),
                environment: Environment::Review.into(),
                rel: [("en".into(), "1".into())].into(),
                task: Some("seed".into()),
                session: Some(format!("seed-{}", n / 50)),
                cue: vec![Shown {
                    ch: "text".into(),
                    v: "a word in a sentence".into(),
                    span: None,
                    writing: None,
                }],
                scaffolds: Some(Vec::new()),
                cut_short: false,
                resp: None,
                ms: None,
                away: None,
                parts: vec![Part {
                    need: Need::Link(LinkUse {
                        of: on,
                        number: None,
                    }),
                    got,
                    judge: Judge::Learner,
                    how: None,
                    free: false,
                    ms: None,
                    resp: None,
                    raw: None,
                }],
                item,
                pick: None,
            })
        };
        let at = Clock {
            t: begin + n as i64 * 2_000_000,
            z: 60,
        };
        store
            .record_event(&EventId::of("seed", &[&n.to_string()]), at, &[meant], make)
            .unwrap();
    }
    drop(store);
    let size = fs::metadata(root.join("profile.sqlite3")).unwrap().len() / 1_048_576;
    println!(
        "{answers} answers in {:.0} s, profile {size} MB",
        since.elapsed().as_secs_f32()
    );

    let since = Instant::now();
    let app = open();
    println!(
        "opened in {:.0} ms, memory {} MB",
        since.elapsed().as_secs_f64() * 1e3,
        memory()
    );
    let mut reviews = Vec::new();
    let mut starts = Vec::new();
    for round in 0..CARDS / 128 {
        let since = Instant::now();
        let mut session = start(&app, &format!("timed-{round}"));
        starts.push(since.elapsed().as_secs_f64() * 1e3);
        let mut n = 0;
        while session.encounter.is_some() {
            n += 1;
            session = rate(&app, &session, &format!("timed-{round}-{n}"), &mut reviews);
        }
    }
    report("starting a Review", starts);
    report("Review answers", reviews);
    let heavy = &cards[0].2;
    let item = |word: &str| json!({"packageId": ENGLISH, "expectedRevision": null, "item": format!("wordnet:{word}"), "seen": []});
    let words = [
        "cat", "dog", "house", "river", "book", "walk", "run", "tree",
    ];
    let (mut taps, mut meetings) = (Vec::new(), Vec::new());
    for n in 0..400 {
        let word = words[n % words.len()];
        let looked = send(&app, &json!({"type": "look_up", "met": item(word)}));
        let link = looked["item"]["item"]["links"][0].clone();
        let end = link["ends"]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap()
            .clone();
        let on = format!("{}>{end}", link["link"].as_str().unwrap());
        let said = ["known", "unknown"][n / 8 % 2];
        let tap = json!({"type": "tap", "tap": {"commandId": format!("tap-{n}"), "met": item(word), "link": on,
            "said": said, "environment": "reader", "cue": [], "minutesEast": 60,
            "thing": {"place": [0, 4], "soundShown": false, "meaningShown": false,
                "candidates": [{"item": format!("wordnet:{word}"), "seen": [], "link": null}]}}});
        let since = Instant::now();
        send(&app, &tap);
        taps.push(since.elapsed().as_secs_f64() * 1e3);
        let things: Vec<_> = (0..60).map(|at| json!({"place": [at * 5, at * 5 + 4], "soundShown": false, "meaningShown": false,
            "candidates": [{"item": format!("wordnet:{}", words[at % words.len()]), "seen": [], "link": null}]})).collect();
        let meet = json!({"type": "meet", "meeting": {"commandId": format!("meet-{n}"), "packageId": ENGLISH, "environment": "reader",
            "source": {"id": format!("book/{n}"), "revision": "1"}, "began": 1_800_000_000_000_i64 + n as i64, "minutesEast": 60,
            "shownMs": 9_000, "played": null, "things": things, "acts": []}});
        let since = Instant::now();
        send(&app, &meet);
        meetings.push(since.elapsed().as_secs_f64() * 1e3);
    }
    report("taps", taps);
    report("meetings of 60 words", meetings);
    for (what, ability) in [("all", None), ("one ability", Some(&meaning))] {
        let query = json!({"scope": null, "capability": ability, "after": null});
        let mut times = Vec::new();
        for _ in 0..20 {
            let since = Instant::now();
            let page = send(&app, &json!({"type": "progress", "query": query}));
            times.push(since.elapsed().as_secs_f64() * 1e3);
            assert!(
                page["page"]["attempts"].as_u64().unwrap() as usize > answers / 2,
                "{page}"
            );
        }
        report(&format!("Progress, {what}"), times);
    }
    println!("memory at the end {} MB; heaviest link {heavy}", memory());
}
