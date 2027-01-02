use super::*;
use mlearn_core::history::{Got, LinkEnd, ScaffoldKind, Share};
use mlearn_core::package::TypedPage;
use mlearn_language_sdk::serde_json::json;

#[path = "grammar_tests.rs"]
mod grammar_tests;

fn lookup(key: &str) -> Result<Option<Value>, String> {
    Ok(match key {
        "metadata" => Some(json!({"schemaVersion": 1, "entries": 5, "lemmas": 3})),
        "lemma/walk" => Some(json!(["wn30:n:0002:walk", "wn30:v:0001:walk"])),
        "frequency/walk" => Some(json!(312.0)),
        "alike/walk" => Some(json!([["step", 0.24], ["may", 0.2]])),
        "lemma/step" => Some(json!(["wn30:n:0005:step"])),
        "sense/n:0005" => {
            Some(json!({"pos": "noun", "means": "the act of taking a step", "words": ["step"]}))
        }
        "lemma/may" => Some(json!(["wn30:n:0003:May", "wn30:n:0004:may"])),
        "lemma/stroll" => Some(json!(["wn30:n:0002:stroll"])),
        "sense/n:0002" => Some(
            json!({"pos": "noun", "means": "the act of going on foot", "words": ["walk", "stroll"]}),
        ),
        "sense/v:0001" => Some(
            json!({"pos": "verb", "means": "use one's feet", "examples": [{"text": "Walk, don't run!", "at": {"walk": [[0, 4]]}}, {"text": "They strolled along", "at": {"stroll": [[5, 13]]}}], "words": ["walk", "stroll"]}),
        ),
        "sense/n:0003" => Some(json!({"pos": "noun", "means": "a month", "words": ["May"]})),
        "sense/n:0004" => Some(json!({"pos": "noun", "means": "a thorny shrub", "words": ["may"]})),
        _ => None,
    })
}

/// The same records as they are stored.
fn stored(
    lookup: impl Fn(&str) -> Result<Option<Value>, String>,
) -> impl Fn(&str) -> Result<Option<Record>, String> {
    move |key| Ok(lookup(key)?.map(|value| Rc::new(value.to_string().into_bytes())))
}

fn keys(prefix: &str, after: Option<&str>, _: usize) -> Result<ResourceKeyPage, String> {
    if prefix != "lemma/" {
        let all = ["lemma/may", "lemma/stroll", "lemma/walk"].into_iter();
        let left =
            all.filter(|key| key.starts_with(prefix) && after.is_none_or(|after| *key > after));
        return Ok(ResourceKeyPage {
            keys: left.map(String::from).collect(),
            next: None,
        });
    }
    let (keys, next) = match after {
        None => (vec!["lemma/may", "lemma/stroll"], Some("lemma/stroll")),
        Some("lemma/stroll") => (vec!["lemma/walk"], None),
        _ => return Err("Unexpected cursor".into()),
    };
    Ok(ResourceKeyPage {
        keys: keys.into_iter().map(String::from).collect(),
        next: next.map(String::from),
    })
}

fn call<T: DeserializeOwned>(name: &str, value: Value) -> T {
    serde_json::from_str(handle(name, value, &stored(lookup), &keys).unwrap().get()).unwrap()
}

fn found(value: Value) -> LinksPage {
    let language: Description = call("describe", Value::Null);
    language.check().unwrap();
    let in_list = value["of"] == "page";
    let page: LinksPage = call("links", value);
    page.check(&language, in_list).unwrap();
    page
}

fn asked(value: Value) -> AskPage {
    let page: AskPage = call("ask", value.clone());
    let language: Description = call("describe", Value::Null);
    page.check(&language, &input(value).unwrap()).unwrap();
    page
}

#[test]
fn a_word_is_one_item_and_every_meaning_has_its_own_links() {
    let page = found(json!({"of": "items", "items": ["wordnet:walk"], "seen": []}));
    let walking = &page.items[0].senses[1];
    assert_eq!(walking.texts, ["use one's feet"]);
    assert!(walking.notes.is_empty());
    assert_eq!(walking.examples[0].text, "Walk, don't run!");
    assert_eq!(walking.examples[0].word, [(0, 4)]);
    // "They strolled along" shows how to use "stroll".
    assert_eq!(walking.examples.len(), 1);
    let names: Vec<_> = page.items[0]
        .links
        .iter()
        .map(|link| link.link.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "en:written/walk/n0002",
            "en:heard/walk/n0002",
            "en:written/walk/v0001",
            "en:heard/walk/v0001"
        ]
    );
    let text = json!({"content": [{"ch": "text", "v": "We walked."}, {"ch": "text", "v": "walk"}]});
    let read: ReadPage = call("read", text);
    // "We" is a word too, without an entry.
    assert!(read.found[0][0].items.is_empty());
    assert_eq!(read.found[0][1].places, [(3, 9)]);
    assert_eq!(read.found[1][0].items.len(), 1);
}

#[test]
fn a_typed_text_is_every_word_it_is_a_form_of_or_a_few_close_ones() {
    let typed = |text: &str| -> (Vec<String>, Vec<String>) {
        let page: TypedPage = call("typed", json!({"text": text}));
        page.check().unwrap();
        let exact = page.exact.iter().map(|found| found.item.to_string());
        (
            exact.collect(),
            page.close.iter().map(ToString::to_string).collect(),
        )
    };
    let walk = vec!["wordnet:walk".to_owned()];
    assert_eq!(typed(" walked "), (walk.clone(), vec![]));
    assert_eq!(typed("wlak"), (vec![], walk));
    for nothing in ["the", "umbrella", "walk about", "日本語"] {
        assert_eq!(typed(nothing), (vec![], vec![]), "{nothing}");
    }
}

#[test]
fn a_word_without_an_entry_is_named_and_a_number_or_a_sign_is_not() {
    let text = json!({"content": [{"ch": "text", "v": "A flumperquill walked, 1999."}]});
    let read: ReadPage = call("read", text);
    let found = read.found[0].iter().filter(|found| found.items.is_empty());
    let places: Vec<_> = found.flat_map(|found| found.places.clone()).collect();
    assert!(places.contains(&(2, 14)), "{places:?}");
    assert!(places.iter().all(|(_, to)| *to <= 14), "{places:?}");
}

#[test]
fn a_capital_can_make_another_word() {
    let first = |seen: Value| {
        let page = found(json!({"of": "items", "items": ["wordnet:may"], "seen": seen}));
        page.items[0].links[0].link.to_string()
    };
    assert_eq!(first(json!([])), "en:written/May/n0003");
    assert_eq!(first(json!(["en:form/may"])), "en:written/may/n0004");
}

#[test]
fn an_example_sentence_does_not_give_the_word_away() {
    let spelling = "en:written/walk/v0001>form";
    let page =
        asked(json!({"item": "wordnet:walk", "own": null, "links": [spelling], "options": null}));
    assert_eq!(page.questions[0].cue[0].v, "use one's feet");
    let spelling = LinkEnd::parse(spelling).unwrap();
    assert!(
        !page.questions[0]
            .given_away(&ScaffoldKind::Cue)
            .contains_key(&spelling)
    );
}

#[test]
fn the_whole_list_and_the_neighbours_are_reached() {
    let (mut items, mut after) = (Vec::new(), Value::Null);
    loop {
        let page = found(json!({"of": "page", "after": after, "limit": 2}));
        assert!(page.items.len() <= 2);
        assert_eq!(page.total, Some(4));
        items.extend(page.items);
        let Some(next) = page.next else { break };
        after = json!(next);
    }
    assert_eq!(items[0].listed.as_ref().unwrap().kind, grammar::kind().id);
    let per_million: Vec<_> = items.iter().map(|item| item.per_million).collect();
    assert_eq!(per_million, [None, None, None, Some(312.0)]);
    let ids: Vec<_> = items.iter().map(|item| item.item.as_str()).collect();
    assert_eq!(
        ids,
        [
            grammar::TARGET,
            "wordnet:may",
            "wordnet:stroll",
            "wordnet:walk"
        ]
    );
    let walk = &items[3];
    assert_eq!(
        walk.listed.as_ref().unwrap().scopes,
        [catalog::scope_id("noun"), catalog::scope_id("verb")]
    );
    assert_eq!(walk.senses[0].texts, ["the act of going on foot"]);
    assert!(
        handle(
            "links",
            json!({"of":"page","after":"other/1","limit":2}),
            &stored(lookup),
            &keys
        )
        .is_err()
    );
    let near = found(json!({"of": "around", "item": "wordnet:walk", "after": null}));
    let shown = |confused: bool| {
        let bridges = near.bridges.iter();
        let bridges = bridges.filter(|bridge| bridge.confuses.is_some() == confused);
        bridges
            .map(|bridge| (bridge.from.to_string(), bridge.to.to_string()))
            .collect::<Vec<_>>()
    };
    let pair = |from: &str, to: &str| {
        (
            format!("en:written/{from}>sense"),
            format!("en:written/{to}>sense"),
        )
    };
    // Whichever meaning is on the card. A shared meaning is no mix-up.
    assert_eq!(
        shown(true),
        [
            pair("walk/n0002", "step/n0005"),
            pair("walk/v0001", "step/n0005"),
            pair("walk/n0002", "May/n0003"),
            pair("walk/v0001", "May/n0003"),
        ]
    );
    assert_eq!(shown(false), [pair("walk/n0002", "stroll/n0002")]);
    let after = json!({"of": "around", "item": "wordnet:walk", "after": "wordnet:a"});
    assert_eq!(found(after).items.len(), 1);
}

#[test]
fn requested_word_ends_are_asked_separately_without_giving_away_the_answer() {
    let meaning = "en:written/walk/n0002>sense";
    let spelling = "en:written/walk/n0002>form";
    let unavailable = ["en:heard/walk/n0002>sense", "en:written/May/n0003>form"];
    for (answer, given, cue, text) in [
        (meaning, spelling, "walk", "the act of going on foot"),
        (spelling, meaning, "the act of going on foot", "walk"),
    ] {
        let page =
            asked(json!({"item":"wordnet:walk","links":[answer, unavailable[0], unavailable[1]]}));
        let [q] = page.questions.as_slice() else {
            panic!("one direction")
        };
        assert_eq!(q.cue, shared::written("en", TEXT, cue));
        assert_eq!(q.answer, shared::written("en", TEXT, text));
        assert_eq!(q.parts.len(), 1);
        assert_eq!(q.parts[0].id, answer);
        assert_eq!(
            q.given_away(&ScaffoldKind::Cue)[&LinkEnd::parse(given).unwrap()],
            Share::All
        );
        assert_eq!(
            q.given_away(&ScaffoldKind::Solution)[&LinkEnd::parse(answer).unwrap()],
            Share::All
        );
        assert_eq!(q.response, mlearn_core::ResponseSpec::SelfReport);
        assert_eq!(q.attribution, "Princeton WordNet 3.0");
        assert_eq!(
            page.left_out,
            unavailable.map(|id| LinkEnd::parse(id).unwrap())
        );
    }
    for item in ["wordnet:absent", "jmdict:1"] {
        assert!(
            handle(
                "ask",
                json!({"item":item,"links":[]}),
                &stored(lookup),
                &keys
            )
            .is_err()
        );
    }
}

#[test]
fn written_answers_visible_in_dictionary_or_authored_cues_are_left_out() {
    let revealing = |key: &str| match key {
        "sense/n:0002" => Ok(Some(json!({"pos":"noun","means":"a WALK on foot"}))),
        _ => lookup(key),
    };
    let spelling = "en:written/walk/n0002>form";
    let request = json!({"item":"wordnet:walk","links":[spelling]});
    let page = handle("ask", request, &stored(revealing), &keys).unwrap();
    let page: AskPage = serde_json::from_str(page.get()).unwrap();
    assert!(page.questions.is_empty());
    assert_eq!(page.left_out, [LinkEnd::parse(spelling).unwrap()]);
    let own = json!({"id":"m1","form":"cat","sound":"","meaning":"a cat is a feline"});
    let local = asked(json!({"own":own,"links":[]}));
    assert!(
        local
            .left_out
            .contains(&LinkEnd::parse("en:own/m1/written>form").unwrap())
    );
}

#[test]
fn local_cards_use_only_their_own_links_and_explicit_recording() {
    for audio in [None, Some("clip")] {
        let own = json!({"id":"m1","form":"cat","sound":"","meaning":"a feline","audio":audio});
        let page = asked(json!({"own":own,"links":[]}));
        let parts: Vec<_> = page
            .questions
            .iter()
            .flat_map(|q| &q.parts)
            .map(|p| p.id.as_str())
            .collect();
        let mut expected = vec![
            "en:own/m1/written>sense",
            "en:own/m1/written>form",
            "en:own/m1/heard>sound",
        ];
        if audio.is_some() {
            expected.push("en:own/m1/heard>sense");
        }
        assert_eq!(parts, expected);
        let heard = page.questions.iter().find(|q| q.cue[0].ch == "sound");
        assert_eq!(heard.map(|q| q.cue[0].v.as_str()), audio);
    }
}

#[test]
fn a_card_saved_in_another_form_tests_the_word_and_keeps_its_form() {
    let card = |phrase: &str| {
        let own = json!({"id":"m1","form":phrase,"sound":"","meaning":"went on foot","audio":null});
        let page = asked(json!({"item":"wordnet:walk","own":own,"links":[]}));
        let first = &page.questions[0];
        (first.cue[0].v.clone(), first.parts[0].id.clone())
    };
    let (cue, tested) = card("walked");
    assert_eq!(cue, "walked");
    assert!(tested.starts_with("en:written/walk/"), "{tested}");
    let (_, tested) = card("stroll");
    assert_eq!(tested, "en:own/m1/written>sense");
}

#[test]
fn a_word_with_many_meanings_shows_the_frequent_ones_and_any_that_was_just_met() {
    let many = |key: &str| {
        Ok(match key.split_once('/') {
            Some(("lemma", _)) => {
                let senses = (0..30).map(|n| format!("wn30:v:{n:04}:break"));
                Some(json!(senses.collect::<Vec<_>>()))
            }
            _ => Some(json!({"pos": "verb", "means": key, "words": ["break"]})),
        })
    };
    let item = mlearn_core::history::Dot::parse("wordnet:break").unwrap();
    let first = |seen: &[mlearn_core::history::Dot]| {
        let item = links::inspect(&item, seen, &[], links::MEANINGS, &many).unwrap();
        assert!(item.more && item.senses.len() == 24);
        item.senses[0].texts[0].clone()
    };
    assert_eq!(first(&[]), "sense/v:0000");
    let met = mlearn_core::history::Dot::parse("en:sense/v0029").unwrap();
    assert_eq!(first(&[met]), "sense/v:0029");
}

#[test]
fn the_app_accepts_the_whole_description() {
    let language = super::describe().unwrap();
    language.check().unwrap();
    language
        .catalog
        .unwrap()
        .validate("org.mlearn.english")
        .unwrap();
}

#[test]
fn a_list_keeps_the_same_of_an_item_as_its_full_entry_says() {
    let kept = |item: &mlearn_core::package::Item| {
        let summary = mlearn_core::ItemSummary::new(item, &super::describe().unwrap());
        (summary, item.main.clone(), item.listed.clone())
    };
    let list = found(json!({"of": "page", "after": "lemma/stroll", "limit": 32}));
    let full = found(json!({"of": "items", "items": ["wordnet:walk"], "seen": []}));
    let (brief, full) = (&list.items[0], &full.items[0]);
    assert_eq!(kept(brief), kept(full));
    assert!(brief.links.len() < full.links.len() && brief.more);
}

/// Otherwise one word that cannot be asked would stop a whole Word Sync.
#[test]
fn a_list_names_exactly_what_would_not_be_asked() {
    for (item, some) in [("wordnet:walk", false), ("wordnet:step", true)] {
        let page = found(json!({"of": "items", "items": [item], "seen": []}));
        let item_page = &page.items[0];
        let unasked = &item_page.listed.as_ref().unwrap().unasked;
        let named: std::collections::BTreeSet<_> = unasked
            .iter()
            .map(|ability| item_page.main[ability].to_string())
            .collect();
        let asked: AskPage = call(
            "ask",
            json!({"item": item, "own": null, "links": [], "options": null}),
        );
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
    let own = json!({"id": "card", "form": "walk", "sound": "", "meaning": "my own words", "audio": null});
    let page: AskPage = call(
        "ask",
        json!({"item": "wordnet:walk", "own": own, "links": [], "options": null}),
    );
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
    assert!(
        page.questions
            .iter()
            .any(|one| shown(&one.answer) || shown(&one.cue))
    );
}

/// A definition is never erased, so it holds nothing the learner wrote.
#[test]
fn a_saved_word_the_dictionary_no_longer_has_is_asked_as_the_learners_own_card() {
    let own =
        json!({"id": "m1", "form": "gone", "sound": "", "meaning": "what I noted", "audio": null});
    let page = asked(json!({"item": "wordnet:gone", "own": own, "links": [], "options": null}));
    let shown = |shown: &[mlearn_core::history::Shown]| shown[0].v.clone();
    assert!(
        page.questions
            .iter()
            .any(|question| shown(&question.answer) == "what I noted")
    );
    for question in &page.questions {
        assert!(!question.links.is_empty());
        for link in &question.links {
            assert!(link.link.to_string().starts_with("en:own/m1/"));
            assert!(link.ends.values().all(|end| shown(&end.shown) == "m1"));
        }
    }
}
