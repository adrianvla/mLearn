//! The form that stands in a text decides what its entry shows first. With the real packages.
use mlearn_core::history::Dot;
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{BundledPackage, Runtime, catalog::Manifest};
use mlearn_storage::ProfileStore;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[path = "support/words.rs"]
mod words;

const ENGLISH: &str = "org.mlearn.english";
const JAPANESE: &str = "org.mlearn.japanese";

fn open(root: &Path, package: &str) -> Runtime {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|item| item.id == package).unwrap();
    let assets = manifest.assets.iter().map(|(key, artifact)| {
        let bytes = std::fs::read(artifacts.join(&artifact.path)).unwrap();
        (key.clone(), bytes.into())
    });
    let bundled = BundledPackage {
        code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
        assets: assets.collect::<BTreeMap<_, _>>(),
        manifest,
    };
    Runtime::open(root, CodePolicy::MobileBundled, None, vec![bundled]).unwrap()
}

fn call(runtime: &mut Runtime, request: &Value) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
    assert_ne!(reply["type"], "error", "{request}: {reply}");
    reply
}

struct Package {
    name: &'static str,
    runtime: Runtime,
    _folder: tempfile::TempDir,
}

impl Package {
    fn new(name: &'static str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let runtime = open(folder.path(), name);
        Self {
            name,
            runtime,
            _folder: folder,
        }
    }

    /// The entries of the word that stands in the text, as the Inspector asks for them.
    fn entries(&mut self, text: &str, word: &str) -> Vec<Value> {
        let page = call(&mut self.runtime, &words::read(self.name, text));
        let start = text.find(word).unwrap();
        let mut found = page["output"]["found"][0].as_array().unwrap().iter();
        let found = found.find(|found| found["places"] == json!([[start, start + word.len()]]));
        let items = found.unwrap_or_else(|| panic!("{word}: {page}"))["items"].as_array();
        let words = items.unwrap().iter();
        words
            .map(|item| {
                let word =
                    json!({"item": item["item"], "seen": item["dots"], "hints": item["hints"]});
                call(&mut self.runtime, &words::look_up(self.name, &word))["item"]["item"].clone()
            })
            .collect()
    }

    fn first(&mut self, text: &str, word: &str) -> Value {
        self.entries(text, word).remove(0)
    }

    fn by_name(&mut self, item: &str) -> Value {
        let word = json!({"item": item, "seen": []});
        call(&mut self.runtime, &words::look_up(self.name, &word))["item"]["item"].clone()
    }
}

fn shown(item: &Value) -> Vec<&str> {
    let shown = item["shown"].as_array().unwrap().iter();
    shown.map(|shown| shown["v"].as_str().unwrap()).collect()
}

fn melodies(item: &Value) -> BTreeSet<String> {
    let contours = item["presentation"]["contours"].as_array().unwrap().iter();
    contours
        .map(|contour| {
            let units = contour["units"].as_array().unwrap().iter();
            let heights = units.map(|unit| if unit["height"] == 1.0 { '^' } else { '_' });
            let after = if contour["followingHeight"] == 1.0 {
                "^"
            } else {
                "_"
            };
            heights.collect::<String>() + after
        })
        .collect()
}

/// The link a tap on Known is about, and what it says the word means.
fn tapped<'a>(item: &'a Value, package: &str) -> (&'a str, &'a str) {
    let main = item["main"][format!("{package}:meaning")].as_str().unwrap();
    let link = main.strip_suffix(">sense").unwrap();
    let mut links = item["links"].as_array().unwrap().iter();
    let found = links.find(|found| found["link"] == link).unwrap();
    let meaning = &found["ends"]["sense"]["shown"][0]["v"];
    (link, meaning.as_str().unwrap())
}

#[test]
fn a_kana_word_is_called_as_it_stands_in_the_text() {
    let mut japanese = Package::new(JAPANESE);
    let word = japanese.first("つまり明日は学校です。", "つまり");
    assert_eq!(shown(&word), ["つまり"]);
    let (link, meaning) = tapped(&word, JAPANESE);
    assert_eq!(link, "ja:written/1610430/つまり/org.mlearn.ja-en~twmbex");
    assert_eq!(meaning, "that is to say; that is; in other words");
    assert_eq!(word["presentation"]["labels"][0]["label"], "JLPT N3");

    let first = &word["senses"][0];
    assert_eq!(first["texts"][0], "that is to say");
    assert_eq!(first["labels"], json!(["adverb", "kana"]));
    assert_eq!(first["notes"], json!([]));
    let mut properties = word["presentation"]["properties"]
        .as_array()
        .unwrap()
        .iter();
    let kana = properties.find(|label| label["label"] == "kana").unwrap();
    assert!(kana["color"].as_str().unwrap().starts_with('#'));

    let written = japanese.first("詰まりを直す。", "詰まり");
    assert_eq!(shown(&written), ["詰まり", "つまり"]);
    assert_eq!(
        shown(&japanese.by_name("jmdict:1610430")),
        ["詰まり", "つまり"]
    );
}

#[test]
fn an_old_spelling_stays_on_top_of_the_entry_it_belongs_to() {
    let mut japanese = Package::new(JAPANESE);
    let old = japanese.first("庭に犬がゐる。", "ゐる");
    assert_eq!(old["item"], "jmdict:1577980");
    assert_eq!(shown(&old), ["ゐる", "いる"]);
    assert_eq!(old["senses"][0]["texts"][1], "to exist");
    assert_eq!(
        old["senses"][0]["labels"],
        json!(["1-dan", "intransitive", "kana"])
    );
    assert_eq!(melodies(&old), BTreeSet::from(["_^^".into()]));
    let new = japanese.first("犬がいる。", "いる");
    assert_eq!((&new["item"], shown(&new)), (&old["item"], vec!["いる"]));
    assert_eq!(tapped(&old, JAPANESE), tapped(&new, JAPANESE));
}

#[test]
fn an_inflected_form_leads_with_the_part_of_speech_it_can_be() {
    let mut english = Package::new(ENGLISH);
    let walked = english.first("She walked home.", "walked");
    let (link, meaning) = tapped(&walked, ENGLISH);
    assert!(link.starts_with("en:written/walk/v"), "{link}");
    assert!(
        meaning.starts_with("use one's feet to advance"),
        "{meaning}"
    );
    let headings = |item: &Value| -> Vec<String> {
        let senses = item["senses"].as_array().unwrap().iter();
        let mut all: Vec<_> = senses
            .map(|sense| sense["heading"].as_str().unwrap().to_owned())
            .collect();
        all.dedup();
        all
    };
    assert_eq!(headings(&walked), ["verb", "noun"]);

    // The plain word keeps the order of the dictionary, and so does a form that can be both.
    let walk = english.first("walk", "walk");
    assert_eq!(walk["senses"][0]["heading"], "noun");
    assert_eq!(walk, english.by_name("wordnet:walk"));
    let walks = english.first("He walks.", "walks");
    assert_eq!(walks["senses"], walk["senses"]);
}

#[test]
fn a_word_of_its_own_comes_before_the_one_it_is_a_form_of() {
    let mut english = Package::new(ENGLISH);
    for (word, base) in [("left", "leave"), ("saw", "see")] {
        let entries = english.entries(&format!("They {word} it."), word);
        let names: Vec<_> = entries
            .iter()
            .map(|item| item["item"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [format!("wordnet:{word}"), format!("wordnet:{base}")]
        );
        assert_eq!(entries[1]["senses"][0]["heading"], "verb");
    }
    let piano = english.first("a piano", "piano");
    assert_eq!(piano["label"], "adjective, adverb, noun");

    let mut japanese = Package::new(JAPANESE);
    let entries = japanese.entries("犬がいる。", "いる");
    assert_eq!(entries[0]["item"], "jmdict:1577980");
    assert!(entries.len() > 5, "the others stay available");
    assert!(entries.iter().all(|entry| shown(entry) == ["いる"]));
}

#[test]
fn a_word_with_one_meaning_says_it_once() {
    let bridge = Package::new(JAPANESE).first("橋を見る。", "橋");
    let giraffe = Package::new(ENGLISH).first("a giraffe", "giraffe");
    for (item, package) in [(&bridge, JAPANESE), (&giraffe, ENGLISH)] {
        let [sense] = item["senses"].as_array().unwrap().as_slice() else {
            panic!("one meaning: {item}")
        };
        assert_eq!(sense["heading"], "noun");
        assert_eq!(sense["texts"][0], tapped(item, package).1);
    }
}

#[test]
fn one_melody_is_shown_when_it_is_known_and_otherwise_all() {
    let mut japanese = Package::new(JAPANESE);
    for (why, text, word, expected) in [
        (
            "the text has the adverb",
            "つまり明日は学校です。",
            "つまり",
            &["^___"][..],
        ),
        (
            "the text has no adverb",
            "これはからからだ。",
            "からから",
            &["_^^^^"],
        ),
        (
            "no meaning is an adverb",
            "ほやほやのパン",
            "ほやほや",
            &["_^^^^"],
        ),
        ("the spelling tells", "箸と橋", "箸", &["^__"]),
        ("the spelling tells", "箸と橋", "橋", &["_^_"]),
        (
            "it can be a noun or an adverb",
            "これは一段だ。",
            "一段",
            &["_^^^^", "_^___"],
        ),
        (
            "the source gives both",
            "映画を見る。",
            "映画",
            &["^___", "_^^^"],
        ),
    ] {
        let expected: BTreeSet<_> = expected.iter().map(ToString::to_string).collect();
        assert_eq!(
            melodies(&japanese.first(text, word)),
            expected,
            "{word}: {why}"
        );
    }
}

/// The analyzer has one class for 一番, an adverb, and gives it in every text, and it calls a noun what
/// it knows nothing else about. That is no reason to change the order of the dictionary. For 結構 it
/// has several classes, and the text decides. Most sentences are from 婦人手紙範例文 and 坊っちゃん.
#[test]
fn only_a_class_that_the_text_decided_changes_the_order_of_the_meanings() {
    let mut japanese = Package::new(JAPANESE);
    let first = |item: &Value| item["senses"][0]["texts"][0].clone();
    let best = japanese.first("今日は一番だ。", "一番");
    assert_eq!(first(&best), "number one");
    assert_eq!(
        tapped(&best, JAPANESE).0,
        "ja:written/1165970/一番/org.mlearn.ja-en~pg5uuj"
    );
    assert_eq!(best["senses"], japanese.by_name("jmdict:1165970")["senses"]);

    for (text, word, expected) in [
        ("あまり気の毒だから来た。", "あまり", "(not) very"),
        ("ただ行くばかりである。", "ただ", "only"),
        ("大変な遠くへ行かねばならない。", "大変", "immense"),
        ("大変疲れた。", "大変", "very"),
        ("貴女のお気に召したのを選んで下さい。", "貴女", "you"),
        ("悩みも段々薄らいだ。", "段々", "gradually"),
        (
            "母も京二も皆元気です。",
            "京",
            "imperial capital (esp. Kyoto)",
        ),
        ("六年目になる。", "目", "ordinal number suffix"),
        ("笑い方をした。", "方", "method of"),
        ("同級生の一人が来た。", "生", "life"),
        ("今でも相続が出来るはずだ。", "はず", "should (be)"),
    ] {
        assert_eq!(first(&japanese.first(text, word)), expected, "{text}");
    }

    let labels = |item: &Value| item["senses"][0]["labels"].to_string();
    let good = japanese.first("結構です。", "結構");
    let quite = japanese.first("結構いい。", "結構");
    assert!(labels(&good).contains("な adjective"), "{}", labels(&good));
    assert!(labels(&quite).contains("adverb"), "{}", labels(&quite));
}

/// This sentence of 坊っちゃん took nearly all that one call may use before a package gave hints.
#[test]
fn a_long_sentence_is_still_read_in_one_call() {
    let text = "自分で床の間へかけて、いい出来じゃありませんかと云うから、そうかなと好加減に挨拶をすると、\
        華山には二人ある、一人は何とか華山で、一人は何とか華山ですが、この幅はその何とか華山の方だと、\
        くだらない講釈をしたあとで、どうです、あなたなら十五円にしておきます。";
    let mut japanese = Package::new(JAPANESE);
    let page = call(&mut japanese.runtime, &words::read(JAPANESE, text));
    let found = page["output"]["found"][0].as_array().unwrap();
    let of = |word: &str| -> Vec<&Value> {
        let place = |found: &&Value| {
            let at = |end: usize| found["places"][0][end].as_u64().unwrap() as usize;
            &text[at(0)..at(1)] == word
        };
        found.iter().filter(place).collect()
    };
    // A word that comes again is told the same, in its own place.
    let mountains = of("華山");
    assert_eq!(mountains.len(), 4);
    let starts: BTreeSet<_> = mountains
        .iter()
        .map(|found| found["places"].to_string())
        .collect();
    assert_eq!(starts.len(), 4);
    assert!(
        mountains
            .iter()
            .all(|found| found["items"] == mountains[0]["items"])
    );
}

/// The history is kept under these names.
#[test]
fn links_keep_their_names() {
    let names = |item: &Value| -> BTreeSet<String> {
        let links = item["links"].as_array().unwrap().iter();
        links
            .map(|link| link["link"].as_str().unwrap().into())
            .collect()
    };
    let mut japanese = Package::new(JAPANESE);
    let plain = names(&japanese.by_name("jmdict:1610430"));
    for name in [
        "ja:reading/詰まり/つまり",
        "ja:melody/1610430/つまり/1",
        "ja:melody/1610430/つまり/3",
        "ja:written/1610430/つまり/org.mlearn.ja-en~twmbex",
        "ja:written/1610430/詰まり/org.mlearn.ja-en~5g3pjb",
        "ja:written/1610430/詰り/org.mlearn.ja-en~s2mafz",
        "ja:heard/1610430/つまり/org.mlearn.ja-en~twmbex",
    ] {
        assert!(plain.contains(name), "{name}");
    }
    assert_eq!(
        names(&japanese.first("つまり明日は学校です。", "つまり")),
        plain
    );
    let mut english = Package::new(ENGLISH);
    let plain = names(&english.by_name("wordnet:walk"));
    assert!(plain.contains("en:written/walk/v01904930"));
    assert!(plain.contains("en:heard/walk/n00283568"));
    assert_eq!(names(&english.first("She walked home.", "walked")), plain);
}

/// What the profile holds after a text was read, and a word in it opened and tapped as Known.
struct History {
    events: Vec<Value>,
    states: Vec<String>,
    /// How often each dot was met, opened and replayed.
    met: Vec<(usize, usize, usize)>,
}

/// The whole way from a subtitle to the history, with the word as the app hands it on.
fn history(package: &str, text: &str, word: &str, dots: &[&str], hinted: bool) -> History {
    let folder = tempfile::tempdir().unwrap();
    let profile = folder.path().join("profile");
    let film = folder.path().join("film.mp4");
    let subtitle = folder.path().join("film.srt");
    std::fs::write(&film, b"only its name counts here").unwrap();
    let cue = format!("1\n00:00:00,000 --> 00:00:04,000\n{text}\n");
    std::fs::write(&subtitle, cue).unwrap();
    let mut runtime = open(&profile, package);
    let request = json!({"type": "open_source", "path": film, "packageId": package});
    let source = call(&mut runtime, &request)["window"]["source"]["id"].clone();
    let request = json!({"type": "attach_subtitles", "sourceId": source, "path": subtitle});
    call(&mut runtime, &request);
    let request = json!({"type": "analyze_source", "sourceId": source, "positionMs": 0});
    let batch = call(&mut runtime, &request)["batch"].clone();
    let mut tokens = batch["cues"][0]["tokens"].as_array().unwrap().iter();
    let token = tokens.find(|token| token["text"] == word).unwrap();
    let mut found = words::first(token);
    assert!(found["hints"].is_array(), "{found}");
    if !hinted {
        found.as_object_mut().unwrap().remove("hints");
    }
    call(&mut runtime, &words::look_up(package, &found));
    for day in 0..2_i64 {
        let meeting = json!({"type": "meet", "meeting": {
            "commandId": format!("day-{day}"), "packageId": package, "environment": "watch",
            "source": {"id": "film", "revision": "1"},
            "began": 1_700_000_000_000_i64 + day * 86_400_000, "minutesEast": 60,
            "shownMs": 4_000, "played": [61_000, 64_000],
            "things": [{"place": [token["start"], token["end"]], "candidates": [found],
                "scaffolds": ["sound_above", "meaning_beside"]}],
            "acts": [{"open": {"ms": 900, "entry": 0}},
                {"replay": {"ms": 3_000, "source": [61_000, 64_000]}}]}});
        assert_eq!(call(&mut runtime, &meeting)["type"], "met");
    }
    if hinted {
        call(&mut runtime, &words::tap("tap", package, &found, "known"));
    }
    drop(runtime);

    let path = profile.join("profile.sqlite3");
    let store = ProfileStore::open(&path).unwrap();
    let met = dots.iter().map(|dot| {
        let met = store.dot_meetings(&Dot::parse(dot).unwrap()).unwrap();
        (met.met, met.opened, met.replayed)
    });
    let met = met.collect();
    let db = rusqlite::Connection::open(&path).unwrap();
    let all = |select: &str| -> Vec<String> {
        let mut rows = db.prepare(select).unwrap();
        let rows = rows.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let events = all("SELECT body FROM event ORDER BY n");
    let events = events
        .iter()
        .map(|body| serde_json::from_str(body).unwrap());
    History {
        events: events.collect(),
        // The time of a tap is the clock's, so only its place in the row is compared.
        states: all(
            "SELECT json_array(link,said,answer,answer_at,last_at=said_at,stale,now,tested) FROM state",
        ),
        met,
    }
}

/// The word, its form, its sound and the meaning it was read with. Nothing leaves the history again,
/// so a hint must never get into it.
#[test]
fn the_history_holds_what_was_met_and_no_hint() {
    for (package, text, word, dots, link, ends) in [
        (
            ENGLISH,
            "She walked home.",
            "walked",
            ["wordnet:walk", "en:form/walk", "en:sound/walk"],
            "en:written/walk/v01904930",
            json!({"form": "en:form/walk", "sense": "en:sense/v01904930"}),
        ),
        (
            JAPANESE,
            "庭に犬がゐる。",
            "ゐる",
            ["jmdict:1577980", "ja:form/ゐる", "ja:sound/いる"],
            "ja:written/1577980/いる/org.mlearn.ja-en~hclidl",
            json!({"form": "ja:form/いる", "sense": "ja:sense/1577980/org.mlearn.ja-en~hclidl"}),
        ),
        (
            JAPANESE,
            "つまり明日は学校です。",
            "つまり",
            ["jmdict:1610430", "ja:form/つまり", "ja:sound/つまり"],
            "ja:written/1610430/つまり/org.mlearn.ja-en~twmbex",
            json!({"form": "ja:form/つまり", "sense": "ja:sense/1610430/org.mlearn.ja-en~twmbex"}),
        ),
    ] {
        let kept = history(package, text, word, &dots, true);
        let events = || kept.events.iter();
        let meetings: Vec<_> = events().filter(|event| event["occ"].is_array()).collect();
        assert_eq!(meetings.len(), 2);
        for meeting in meetings {
            let [thing] = meeting["occ"].as_array().unwrap().as_slice() else {
                panic!("one word: {meeting}")
            };
            let meaning = ends["sense"].as_str().unwrap();
            assert_eq!(
                thing["dots"],
                json!([&dots[..], &[meaning]].concat()),
                "{word}"
            );
            assert!(thing["cand"].is_null(), "{thing}");
        }
        let taps: Vec<_> = events().filter(|event| event["said"].is_object()).collect();
        assert_eq!(taps.len(), 1);
        assert_eq!(taps[0]["said"], json!({"known": format!("{link}>sense")}));
        let meant = events().find(|event| event["link"] == link).unwrap();
        for (end, dot) in ends.as_object().unwrap() {
            assert_eq!(meant["ends"][end]["dot"], *dot, "{word}");
        }
        let hints = ["class/", "spelled/", "hints"];
        let is_hinted = |event: &Value| hints.iter().any(|hint| event.to_string().contains(hint));
        assert!(!events().any(is_hinted), "{word}");

        let state = json!([
            format!("{link}>sense"),
            "known",
            null,
            null,
            1,
            0,
            "known",
            0
        ]);
        assert_eq!(kept.states, [state.to_string()], "{word}");
        assert_eq!(kept.met, [(2, 2, 2); 3], "{word}");
        let plain = history(package, text, word, &dots, false);
        assert_eq!(kept.met, plain.met, "{word}");
        assert!(plain.states.is_empty(), "a meeting is no state");
    }
}
