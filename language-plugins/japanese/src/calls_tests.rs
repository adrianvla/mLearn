use super::super::meanings::fixture;
use super::*;
use mlearn_language_sdk::serde_json::json;

fn word(id: u32, form: &str) -> Value {
    json!({"targetId": format!("jmdict:{id}"), "headword": form,
        "variants": [{"written": "はし", "reading": "はし"}, {"written": form, "reading": "はし"}],
        "senses": [{"name": "only", "pos": ["noun"], "glosses": [form]}]})
}

fn lookup(key: &str) -> Result<Option<Rc<Value>>, String> {
    let same = |ids: &[u32]| -> Value {
        let of = |id: &u32| json!({"id": format!("jmdict:{id}"), "reading": "はし", "classes": ["名詞"]});
        ids.iter().map(of).collect()
    };
    Ok(match key {
        "metadata" => Some(json!({"schema": "org.mlearn.japanese.lexicon", "schemaVersion": 6,
            "valueCodec": "json-or-zlib-v1", "entries": 3,
            "linguisticSchema": {"id": "org.mlearn.japanese.linguistic", "version": 1},
            "characterSchema": {"id": "org.mlearn.japanese.characters", "version": 1, "characters": 2}})),
        "linguistic/3:橋はし" => Some(json!({"accent":[],"jlpt":[1,5]})),
        "linguistic/3:箸はし" => Some(json!({"accent":[],"jlpt":[5]})),
        "entry/9999999" => Some(word(9999999, "ＪＭｄｉｃｔ")),
        "character/20000" => Some(json!({"literal":"𠀀","codepoint":"20000","groups":[],"nameReadings":[]})),
        "entry/1" => {
            let mut bridge = word(1, "橋");
            bridge["perMillion"] = json!(79.0);
            Some(bridge)
        }
        "entry/2" => Some(word(2, "箸")),
        "alike/2" => Some(json!({"looks": [["3", 0.1]], "sounds": [["1", 0.27]]})),
        "entry/3" => Some(json!({"targetId": "jmdict:3", "headword": "嘴",
            "variants": [{"written": "くちばし", "reading": "くちばし"}, {"written": "はし", "reading": "はし"},
                {"written": "嘴", "reading": "くちばし"}, {"written": "嘴", "reading": "はし"}],
            "senses": [{"name": "only", "pos": ["noun"], "glosses": ["beak"]}]})),
        "form/はし" => Some(same(&[1, 2, 3])),
        "form/橋" => Some(same(&[1])),
        "character/6a4b" => Some(json!({"literal": "橋", "codepoint": "6a4b", "nameReadings": [],
            "groups": [{"name": "only", "readings": [], "meanings": [{"text": "bridge", "attributes": {}}]}]})),
        _ => None,
    }
    .map(Rc::new))
}

fn keys(prefix: &str, after: Option<&str>, _: usize) -> Result<ResourceKeyPage, String> {
    let (keys, next) = match (prefix, after) {
        ("entry/", None) => (vec!["entry/1"], Some("entry/1")),
        ("entry/", Some("entry/1")) => (vec!["entry/2"], Some("entry/2")),
        ("entry/", Some("entry/2")) => (vec!["entry/9999999"], None),
        ("character/", None) => (vec!["character/20000"], Some("character/20000")),
        ("character/", Some("character/20000")) => (vec!["character/6a4b"], None),
        other => return Err(format!("unexpected {other:?}")),
    };
    Ok(ResourceKeyPage {
        keys: keys.into_iter().map(String::from).collect(),
        next: next.map(String::from),
    })
}

fn call(name: &str, value: Value) -> Value {
    let mut analyze = |_: &str| Ok(Vec::new());
    let has_word = |_: &str, _: &[&str]| Ok(false);
    let answer = handle(
        name,
        value,
        &mut analyze,
        &has_word,
        &lookup,
        &fixture::english(lookup),
        &keys,
    );
    let answer = answer.expect("an answer");
    serde_json::from_str(answer.get()).unwrap()
}

fn links(value: Value) -> LinksPage {
    let in_list = value["of"] == "page";
    let language: Description = input(call("describe", Value::Null)).unwrap();
    language.check().unwrap();
    language
        .catalog
        .as_ref()
        .unwrap()
        .validate(super::super::PACKAGE)
        .unwrap();
    let page: LinksPage = input(call("links", value)).unwrap();
    page.check(&language, in_list).unwrap();
    page
}

fn names(page: &LinksPage) -> Vec<&str> {
    page.items.iter().map(|item| item.item.as_str()).collect()
}

#[test]
fn the_whole_list_is_reached_page_by_page() {
    let (mut after, mut seen) = (None, Vec::new());
    for _ in 0..5 {
        let page = links(json!({"of": "page", "after": after, "limit": 1}));
        assert_eq!(page.total, Some(5));
        assert_eq!(page.items.len(), 1);
        seen.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert!(after.is_none());
    let ids: Vec<_> = seen.iter().map(|item| item.item.as_str()).collect();
    assert_eq!(
        ids,
        [
            "jmdict:1",
            "jmdict:2",
            "jmdict:9999999",
            "kanjidic:20000",
            "kanjidic:6a4b"
        ]
    );
    let listed = |at: usize| seen[at].listed.as_ref().unwrap();
    let levels = |at| {
        listed(at)
            .levels
            .iter()
            .map(|l| l.level.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(levels(0), ["N1", "N5"]);
    assert_eq!(levels(1), ["N5"]);
    assert_eq!(
        seen[0]
            .presentation
            .as_ref()
            .unwrap()
            .levels
            .as_ref()
            .unwrap()[0]
            .level,
        "N1"
    );
    let not_studied: Vec<_> = seen.iter().map(|item| item.not_studied).collect();
    assert_eq!(not_studied, [false, false, true, false, false]);
    let per_million: Vec<_> = seen.iter().map(|item| item.per_million).collect();
    assert_eq!(per_million, [Some(79.0), None, None, None, None]);
    assert_eq!(listed(4).kind, "org.mlearn.japanese:character");
    for at in [2, 3] {
        assert!(seen[at].main.is_empty());
    }
    assert!(!seen[4].main.is_empty());
    assert!(seen.iter().all(|item| item.links.is_empty()));
    for at in 2..5 {
        assert!(levels(at).is_empty());
        assert!(seen[at].presentation.is_none());
    }
    assert!(page(Some("lemma/a"), 1, &lookup, &fixture::english(lookup), &keys).is_err());
}

#[test]
fn a_large_window_resumes_after_the_last_word_that_fit() {
    let records = |key: &str| {
        if key == "metadata" {
            let mut data = lookup(key)?.unwrap().as_ref().clone();
            data["entries"] = json!(LIST + 1);
            data["characterSchema"]["characters"] = json!(0);
            return Ok(Some(Rc::new(data)));
        }
        Ok(key
            .strip_prefix("entry/")
            .map(|id| Rc::new(word(id.parse().unwrap(), "語"))))
    };
    let window = |_: &str, after: Option<&str>, limit: usize| {
        let mut available = (0..=LIST)
            .map(|n| format!("entry/{}", 100 + n))
            .filter(|key| after.is_none_or(|after| key.as_str() > after));
        let keys: Vec<_> = available.by_ref().take(limit).collect();
        let next = available.next().and_then(|_| keys.last().cloned());
        Ok(ResourceKeyPage { keys, next })
    };
    let first = page(None, 64, &records, &fixture::english(records), &window).unwrap();
    assert_eq!(first.items.len(), LIST);
    let last = page(first.next.as_deref(), 64, &records, &fixture::english(records), &window).unwrap();
    assert_eq!(names(&last), [format!("jmdict:{}", 100 + LIST)]);
    assert_eq!(last.next, None);
}

#[test]
fn a_character_only_list_reaches_the_character_without_word_entries() {
    let records = |key: &str| {
        if key != "metadata" {
            return lookup(key);
        }
        let mut data = lookup(key)?.unwrap().as_ref().clone();
        data["entries"] = json!(0);
        data["characterSchema"]["characters"] = json!(1);
        Ok(Some(Rc::new(data)))
    };
    let window = |prefix: &str, _: Option<&str>, _: usize| {
        let keys = if prefix == "character/" {
            vec!["character/20000".into()]
        } else {
            vec![]
        };
        Ok(ResourceKeyPage { keys, next: None })
    };
    let first = page(None, 64, &records, &fixture::english(records), &window).unwrap();
    assert_eq!(first.total, Some(1));
    let mut ids = names(&first);
    let last;
    if let Some(next) = first.next.as_deref() {
        last = page(Some(next), 64, &records, &fixture::english(records), &window).unwrap();
        assert!(last.next.is_none());
        ids.extend(names(&last));
    }
    assert_eq!(ids, ["kanjidic:20000"]);
}

#[test]
fn a_word_has_neighbours_that_are_never_knowledge() {
    let page = links(json!({"of": "around", "item": "jmdict:1", "after": null}));
    assert_eq!(names(&page), ["jmdict:2", "jmdict:3", "kanjidic:6a4b"]);
    // 嘴 is usually くちばし. Here it is near because it can also be はし.
    assert!(page.bridges[1]
        .to
        .to_string()
        .starts_with("ja:heard/3/はし/"));
    let kinds: Vec<_> = page
        .bridges
        .iter()
        .map(|bridge| bridge.kind.as_str())
        .collect();
    assert_eq!(kinds, ["same-sound", "same-sound", "written-with"]);
    assert!(page
        .bridges
        .iter()
        .all(|bridge| bridge.helps.is_none() && bridge.confuses.is_none()));
}

#[test]
fn what_a_word_is_easily_taken_for_comes_first() {
    let first = links(json!({"of": "around", "item": "jmdict:2", "after": null}));
    let told = first.bridges.iter().filter_map(|bridge| {
        let likely = bridge.confuses?;
        Some((bridge.kind.as_str(), likely, bridge.to.to_string()))
    });
    let told: Vec<_> = told.collect();
    let kinds: Vec<_> = told
        .iter()
        .map(|(kind, likely, _)| (*kind, *likely))
        .collect();
    assert_eq!(kinds, [("same-sound", 0.27), ("looks-alike", 0.1)]);
    assert!(told[0].2.starts_with("ja:heard/1/"), "{told:?}");
    let rest = links(json!({"of": "around", "item": "jmdict:2", "after": REST}));
    assert!(rest.items.is_empty(), "each word is named once");
}

#[test]
fn what_does_not_fit_in_one_call_is_named() {
    let many: Vec<_> = (0..9)
        .map(|n| if n < 8 { "jmdict:1" } else { "jmdict:2" })
        .collect();
    let page = links(json!({"of": "items", "items": many, "seen": []}));
    assert_eq!(
        (page.items.len(), page.next.as_deref()),
        (8, Some("jmdict:2"))
    );
}

#[test]
fn the_app_accepts_the_whole_description() {
    let language = super::describe(&fixture::none()).unwrap();
    language.check().unwrap();
    language
        .catalog
        .unwrap()
        .validate("org.mlearn.japanese")
        .unwrap();
}

#[test]
fn a_voice_is_given_the_reading() {
    let page = links(json!({"of": "items", "items": ["jmdict:1"], "seen": []}));
    let language: Description = input(call("describe", Value::Null)).unwrap();
    let sounds = page.items[0].sounds(&language);
    assert_eq!(sounds.spoken.as_deref(), Some("はし"));
    assert_eq!((&sounds.shown, &sounds.reading), (&sounds.spoken, &sounds.spoken));
}

#[test]
fn a_list_keeps_the_same_of_an_item_as_its_full_entry_says() {
    let kept = |item: &mlearn_core::package::Item| {
        let summary = mlearn_core::ItemSummary::new(item, &super::describe(&fixture::none()).unwrap());
        let studied = (item.not_studied, item.per_million);
        (summary, item.main.clone(), item.listed.clone(), studied)
    };
    let (mut after, mut seen) = (None, 0);
    loop {
        let page = links(json!({"of": "page", "after": after, "limit": 32}));
        for brief in &page.items {
            let full = links(json!({"of": "items", "items": [brief.item], "seen": []}));
            assert_eq!(kept(brief), kept(&full.items[0]));
            seen += 1;
        }
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen, 5);
}

/// Otherwise one word that cannot be asked would stop a whole Word Sync.
#[test]
fn a_list_names_exactly_what_would_not_be_asked() {
    for (item, some) in [("jmdict:1", true), ("jmdict:3", false)] {
        let page = links(json!({"of": "items", "items": [item], "seen": []}));
        let item_page = &page.items[0];
        let unasked = &item_page.listed.as_ref().unwrap().unasked;
        let named: std::collections::BTreeSet<_> = unasked
            .iter()
            .map(|ability| item_page.main[ability].to_string())
            .collect();
        let asked: mlearn_core::package::AskPage = input(call(
            "ask",
            json!({"item": item, "own": null, "links": [], "options": null}),
        ))
        .unwrap();
        let left: std::collections::BTreeSet<_> =
            asked.left_out.iter().map(ToString::to_string).collect();
        assert_eq!(named, left, "{item}");
        assert_eq!(
            unasked.iter().any(|ability| ability.ends_with(":spelling")),
            some,
            "{item}"
        );
    }
}

/// A changed gloss or the learner's own words must not hide what was asked back then.
#[test]
fn a_question_says_what_its_links_mean_in_the_words_of_the_dictionary() {
    let own =
        json!({"id": "card", "form": "橋", "sound": "", "meaning": "my own words", "audio": null});
    let page: mlearn_core::package::AskPage = input(call(
        "ask",
        json!({"item": "jmdict:1", "own": own, "links": [], "options": null}),
    ))
    .unwrap();
    for question in &page.questions {
        for part in &question.parts {
            let link = question
                .links
                .iter()
                .find(|link| part.id.starts_with(&format!("{}>", link.link)));
            let ends = &link.expect("each asked link is explained").ends;
            let shown = |end: &mlearn_core::history::EndMeaning| end.shown[0].v != "my own words";
            assert!(ends.values().all(shown));
        }
    }
    let shown =
        |shown: &[mlearn_core::history::Shown]| shown.iter().any(|shown| shown.v == "my own words");
    assert!(page
        .questions
        .iter()
        .any(|one| shown(&one.answer) || shown(&one.cue)));
}
