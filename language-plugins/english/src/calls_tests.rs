use super::*;
use mlearn_core::history::{Got, LinkEnd, Share};
use mlearn_language_sdk::serde_json::json;

fn lookup(key: &str) -> Result<Option<Value>, String> {
    Ok(match key {
        "metadata" => Some(json!({"schemaVersion": 1, "entries": 5, "lemmas": 3})),
        "lemma/walk" => Some(json!(["wn30:n:0002:walk", "wn30:v:0001:walk"])),
        "lemma/may" => Some(json!(["wn30:n:0003:May", "wn30:n:0004:may"])),
        "lemma/stroll" => Some(json!(["wn30:n:0002:stroll"])),
        "sense/n:0002" => Some(
            json!({"pos": "noun", "definition": "the act of going on foot", "words": ["walk", "stroll"]}),
        ),
        "sense/v:0001" => Some(
            json!({"pos": "verb", "definition": "use one's feet; \"Walk, don't run!\"", "words": ["walk"]}),
        ),
        "sense/n:0003" => Some(json!({"pos": "noun", "definition": "a month", "words": ["May"]})),
        "sense/n:0004" => {
            Some(json!({"pos": "noun", "definition": "a thorny shrub", "words": ["may"]}))
        }
        _ => None,
    })
}

fn keys(_: &str, after: Option<&str>, _: usize) -> Result<ResourceKeyPage, String> {
    let (keys, next) = match after {
        None => (vec!["lemma/may", "lemma/stroll"], Some("lemma/stroll")),
        Some(_) => (vec!["lemma/walk"], None),
    };
    Ok(ResourceKeyPage {
        keys: keys.into_iter().map(String::from).collect(),
        next: next.map(String::from),
    })
}

fn call<T: DeserializeOwned>(name: &str, value: Value) -> T {
    input(handle(name, value, &lookup, &keys).unwrap()).unwrap()
}

fn found(value: Value) -> LinksPage {
    let language: Description = call("describe", Value::Null);
    language.check().unwrap();
    let page: LinksPage = call("links", value);
    page.check(&language).unwrap();
    page
}

fn asked(value: Value) -> AskPage {
    let page: AskPage = call("ask", value.clone());
    page.check(&input(value).unwrap()).unwrap();
    page
}

#[test]
fn a_word_is_one_item_and_every_meaning_has_its_own_links() {
    let page = found(json!({"of": "items", "items": ["wordnet:walk"], "seen": []}));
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
    assert_eq!(read.found[0][0].places, [(3, 9)]);
    assert_eq!(read.found[1][0].items.len(), 1);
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
    assert!(!page.questions[0].gives.contains_key(&spelling));
}

#[test]
fn the_whole_list_and_the_neighbours_are_reached() {
    let first = found(json!({"of": "page", "after": null, "limit": 8}));
    let second = found(json!({"of": "page", "after": first.next, "limit": 8}));
    assert_eq!((first.total, second.next), (Some(4), None));
    assert_eq!(first.items.len() + second.items.len(), 4);
    let near = found(json!({"of": "around", "item": "wordnet:walk", "after": null}));
    assert_eq!(near.items[0].item.as_str(), "wordnet:stroll");
    assert_eq!(
        near.bridges[0].to.to_string(),
        "en:written/stroll/n0002>sense"
    );
}

#[test]
fn the_grammar_unit_judges_what_it_can_and_nothing_else() {
    let page = asked(json!({"item": grammar::TARGET, "own": null, "links": [], "options": null}));
    let [typed, contrast, recall] = page.questions.as_slice() else {
        panic!("three questions")
    };
    let form = LinkEnd::parse("en:grammar/past-simple-negative>form").unwrap();
    assert_eq!(contrast.gives.get(&form), Some(&Share::All));
    let judged = |task: &str, response: Value| -> Got {
        let result: mlearn_core::package::CheckResult =
            call("check", json!({"task": task, "response": response}));
        result.parts[0].got
    };
    let made = |text: &str| json!({"made": [{"ch": "text", "v": text}]});
    assert_eq!(judged(&typed.task, made(" Didn't fold\n")), Got::Right);
    assert_eq!(judged(&typed.task, made("did not folded")), Got::Wrong);
    assert_eq!(judged(&typed.task, made("refused to fold")), Got::Unjudged);
    assert_eq!(judged(&typed.task, json!({"made": []})), Got::Wrong);
    let chose = |at: u32| json!({"chose": {"options": [], "chosen": at}});
    assert_eq!(judged(&contrast.task, chose(1)), Got::Right);
    assert_eq!(judged(&contrast.task, chose(2)), Got::Wrong);
    let recall = json!({"task": recall.task, "response": made("did not + verb")});
    assert!(handle("check", recall, &lookup, &keys).is_err());
}

#[test]
fn a_word_with_many_meanings_shows_the_frequent_ones_and_any_that_was_just_met() {
    let many = |key: &str| {
        Ok(match key.split_once('/') {
            Some(("lemma", _)) => {
                let senses = (0..30).map(|n| format!("wn30:v:{n:04}:break"));
                Some(json!(senses.collect::<Vec<_>>()))
            }
            _ => Some(json!({"pos": "verb", "definition": key, "words": ["break"]})),
        })
    };
    let item = mlearn_core::history::Dot::parse("wordnet:break").unwrap();
    let first = |seen: &[mlearn_core::history::Dot]| {
        let item = links::inspect(&item, seen, &many).unwrap();
        assert!(item.more && item.senses.len() == 24);
        item.senses[0].definitions[0].clone()
    };
    assert_eq!(first(&[]), "sense/v:0000");
    let met = mlearn_core::history::Dot::parse("en:sense/v0029").unwrap();
    assert_eq!(first(&[met]), "sense/v:0029");
}
