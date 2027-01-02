use super::super::meanings::fixture;
use super::*;
use mlearn_core::{
    history::{Got, ScaffoldKind, Share, Shown},
    package::{CheckRequest, Question},
    ResponseSpec,
};
use mlearn_language_sdk::{
    links::check,
    serde_json::{self, json},
};

fn text(shown: &[Shown]) -> String {
    let values: Vec<_> = shown.iter().map(|shown| shown.v.as_str()).collect();
    values.join("\n")
}

fn lookup(key: &str) -> Result<Option<Rc<Value>>, String> {
    let word = |id: &str, form: &str, sound: &str, gloss: &str| {
        json!({"targetId": id, "headword": form,
            "variants": [{"written": sound, "reading": sound}, {"written": form, "reading": sound}],
            "senses": [{"name": "only", "pos": ["noun"], "glosses": [gloss]}]})
    };
    Ok(match key {
        "entry/1" => Some(word("jmdict:1", "橋", "はし", "bridge")),
        "entry/2" => Some(word("jmdict:2", "箸", "はし", "chopsticks")),
        "entry/3" => Some(word("jmdict:3", "ハシ箱", "はしばこ", "chopstick box")),
        "entry/4" => Some(word("jmdict:4", "はし", "はし", "bridge")),
        "entry/5" => Some(json!({"targetId":"jmdict:5","headword":"ネコ",
            "variants":[{"written":"ネコ","reading":"ねこ"},{"written":"ネコ","reading":"ねご"}],
            "senses":[{"name": "only", "pos":["noun"],"glosses":["cat"]}]})),
        "entry/8" => Some(word("jmdict:8", "食べる", "たべる", "to eat")),
        "entry/10" => Some(json!({"targetId":"jmdict:10","headword":"魚",
            "variants":[{"written":"魚","reading":"うお"},{"written":"魚","reading":"さかな"}],
            "senses":[{"name": "only", "pos":["noun"],"glosses":["fish"]}]})),
        "form/魚" => Some(json!([
            {"id": "jmdict:10", "reading": "うお", "classes": ["名詞"]},
            {"id": "jmdict:10", "reading": "さかな", "classes": ["名詞"]}])),
        "form/食べる" => {
            Some(json!([{"id": "jmdict:8", "reading": "たべる", "classes": ["動詞"]}]))
        }
        "entry/6" => Some(word("jmdict:7", "猫", "ねこ", "cat")),
        "entry/9999999" => Some(word(
            "jmdict:9999999",
            "ＪＭｄｉｃｔ",
            "ジェイエムディクト",
            "metadata",
        )),
        "character/5b57" => Some(json!({"literal":"字","codepoint":"5b57","nameReadings":[],
            "groups":[{"readings":[{"text":"ジ","attributes":{"r_type":"ja_on"}}],
            "meanings":[{"text":"caractère","attributes":{"m_lang":"fr"}}]}]})),
        "character/20000" => {
            Some(json!({"literal":"𠀀","codepoint":"20000","groups":[],"nameReadings":[]}))
        }
        "linguistic/3:橋はし" => Some(json!({"accent": [{"drop": 2, "pos": []}], "jlpt": []})),
        _ => None,
    }
    .map(Rc::new))
}

/// The analyzer's answer for 食べた, alone and before another word.
fn analyze(text: &str) -> Result<Vec<Token>, String> {
    let token = |surface: &str, lemma: &str, pos: &str| Token {
        start: 0,
        end: surface.len(),
        surface: surface.into(),
        display_text: None,
        lemma: lemma.into(),
        normalized: lemma.into(),
        reading: "タベ".into(),
        pos: [pos, "一般", "*", "*", "下一段-バ行"]
            .map(String::from)
            .into(),
        oov: false,
    };
    let mut tokens = Vec::new();
    if text.starts_with("食べた") {
        tokens.push(token("食べ", "食べる", "動詞"));
        tokens.push(token("た", "た", "助動詞"));
    }
    if text.ends_with('人') {
        tokens.push(token("人", "人", "名詞"));
    }
    Ok(tokens)
}

fn asked(request: Value) -> AskPage {
    let request: AskRequest = serde_json::from_value(request).unwrap();
    let page = ask(&request, &mut analyze, &lookup, &fixture::english(lookup)).unwrap();
    page.check(&crate::plugin::calls::describe(&fixture::none()).unwrap(), &request)
        .unwrap();
    page
}

fn parts(question: &Question) -> Vec<String> {
    question.parts.iter().map(|part| part.id.clone()).collect()
}

#[test]
fn what_gives_another_part_away_is_another_question() {
    let page = asked(json!({"item": "jmdict:1", "own": null, "links": [], "options": null}));
    let [read, recall] = page.questions.as_slice() else {
        panic!("two questions")
    };
    assert_eq!(
        (text(&read.cue), text(&read.answer)),
        ("橋".into(), "bridge\nはし".into())
    );
    assert_eq!(
        (text(&recall.cue), text(&recall.answer)),
        ("bridge".into(), "橋\nはし".into())
    );
    // Reading the form gave the spelling away, and the answer shows the rest.
    let spelling = LinkEnd::parse(&parts(recall)[0]).unwrap();
    assert_eq!(read.given_away(&ScaffoldKind::Cue).get(&spelling), Some(&Share::All));
    let meaning = LinkEnd::parse(&parts(read)[0]).unwrap();
    assert_eq!(read.given_away(&ScaffoldKind::Solution).get(&meaning), Some(&Share::All));
    let left: Vec<_> = page.left_out.iter().map(ToString::to_string).collect();
    assert_eq!(left.len(), 2, "without a recording: {left:?}");
    assert!(
        left.iter().any(|link| link.starts_with("ja:heard/"))
            && left.iter().any(|link| link.ends_with(">tune"))
    );
}

#[test]
fn a_card_saved_in_another_form_tests_the_word_and_keeps_its_form() {
    let card = |phrase: &str| {
        let own = json!({"id": "m1", "form": phrase, "sound": "", "meaning": "ate", "audio": null});
        asked(json!({"item": "jmdict:8", "own": own, "links": []}))
    };
    let page = card("食べた");
    let meaning =
        |question: &&Question| parts(question).iter().any(|link| link.ends_with(">sense"));
    let question = page.questions.iter().find(meaning).unwrap();
    assert_eq!(text(&question.cue), "食べた");
    let own = |link: &String| link.contains("/own/") || link.contains(":own/");
    assert!(!parts(question).iter().any(own), "{:?}", parts(question));
    assert!(
        parts(question).iter().any(|link| link.contains("食べる")),
        "{:?}",
        parts(question)
    );
    let phrase = card("食べた人");
    assert_eq!(parts(&phrase.questions[0]), ["ja:own/m1/written>sense"]);
}

/// 魚 is read さかな and うお. Only the card says which of them it is about.
#[test]
fn a_card_asks_about_its_own_reading_and_about_no_other() {
    let sounds = |sound: &str| {
        let own =
            json!({"id": "m1", "form": "魚", "sound": sound, "meaning": "fish", "audio": "clip"});
        let page = asked(json!({"item": "jmdict:10", "own": own, "links": []}));
        let named = page.questions.iter().flat_map(|question| {
            let given = question.given_away(&ScaffoldKind::Cue).into_keys();
            let given = given.map(|link| link.to_string());
            parts(question).into_iter().chain(given.collect::<Vec<_>>())
        });
        let named = named.filter(|link| link.contains("reading/") || link.contains("heard/"));
        named.collect::<BTreeSet<_>>()
    };
    for (sound, is_read) in [("さかな", "さかな"), ("サカナ", "さかな"), ("うお", "うお")]
    {
        let named = sounds(sound);
        assert!(
            named.iter().any(|link| link.contains("heard/")),
            "{named:?}"
        );
        assert!(
            named.iter().any(|link| link.contains("reading/")),
            "{named:?}"
        );
        assert!(named.iter().all(|link| link.contains(is_read)), "{named:?}");
    }
    // The dictionary has no such reading of it, or nobody can tell which one is meant.
    for sound in ["ぎょ", "sakana"] {
        assert_eq!(sounds(sound), BTreeSet::new(), "{sound}");
    }
}

#[test]
fn a_reading_that_stands_in_the_word_is_not_asked() {
    for phrase in ["ハシ", "橋（はし）"] {
        let own = json!({"id": "m1", "form": phrase, "sound": "はし", "meaning": "bridge", "audio": null});
        let page = asked(json!({"item": null, "own": own, "links": [], "options": null}));
        assert_eq!(parts(&page.questions[0]), ["ja:own/m1/written>sense"]);
        assert!(page
            .left_out
            .iter()
            .any(|link| link.to_string() == "ja:own/m1/reading>sound"));
    }
}

#[test]
fn kana_words_do_not_test_visible_readings_even_with_an_alternative() {
    let kana = asked(json!({"item":"jmdict:4","links":[]}));
    assert_eq!(text(&kana.questions[0].cue), "はし");
    assert_eq!(text(&kana.questions[0].answer), "bridge");
    assert_eq!(kana.questions[0].parts.len(), 1);
    let visible = LinkEnd::parse("ja:reading/ネコ/ねこ>sound").unwrap();
    let page = asked(json!({"item":"jmdict:5","links":[]}));
    assert!(page.left_out.contains(&visible));
    assert_eq!(page.questions[0].given_away(&ScaffoldKind::Cue).get(&visible), Some(&Share::All));
    assert_eq!(text(&page.questions[0].answer), "cat");
}

#[test]
fn only_requested_links_are_tested_and_revealed() {
    let all = asked(json!({"item":"jmdict:1","links":[]}));
    let [meaning, reading]: [String; 2] = parts(&all.questions[0]).try_into().unwrap();
    let spelling = parts(&all.questions[1])[0].clone();
    let page = asked(json!({"item":"jmdict:1","links":[meaning, reading, spelling]}));
    let [read, recall] = page.questions.as_slice() else {
        panic!("two cues")
    };
    assert_eq!(parts(read), [meaning.clone(), reading.clone()]);
    assert_eq!(parts(recall), [spelling]);
    let subset = asked(json!({"item":"jmdict:1","links":[meaning]}));
    let [q] = subset.questions.as_slice() else {
        panic!("one cue")
    };
    assert_eq!(parts(q), [meaning]);
    assert_eq!(q.response, ResponseSpec::SelfReport);
    assert_eq!(text(&q.answer), "bridge");
    assert!(!q.given_away(&ScaffoldKind::Solution).contains_key(&LinkEnd::parse(&reading).unwrap()));
}

#[test]
fn character_questions_use_published_facts_even_with_authored_audio() {
    let own = json!({"id":"m","form":"字","sound":"じ","meaning":"letter","audio":"clip"});
    let page = asked(json!({"item":"kanjidic:5b57","own":own,"links":[]}));
    let [q] = page.questions.as_slice() else {
        panic!("only reading")
    };
    assert_eq!(parts(q), ["ja:reading/character-5b57/ジ>sound"]);
    assert_eq!(text(&q.cue), "字");
    assert_eq!(text(&q.answer), "ジ");
    assert_eq!(q.attribution, super::super::characters::ATTRIBUTION);
    let own = json!({"id":"m","form":"𠀀","sound":"じ","meaning":"letter","audio":"clip"});
    assert!(asked(json!({"item":"kanjidic:20000","own":own,"links":[]}))
        .questions
        .is_empty());
}

#[test]
fn metadata_and_unrelated_entries_cannot_supply_dictionary_questions() {
    assert!(asked(json!({"item":"jmdict:9999999","links":[]}))
        .questions
        .is_empty());
    for item in ["jmdict:6", "jmdict:9", "wordnet:cat"] {
        let request = serde_json::from_value(json!({"item":item,"links":[]})).unwrap();
        assert!(ask(&request, &mut analyze, &lookup, &fixture::english(lookup)).is_err());
    }
    let other = LinkEnd::parse("ja:reading/箸/はし>sound").unwrap();
    let page = asked(json!({"item":"jmdict:1","links":[other]}));
    assert!(page.questions.is_empty());
    assert_eq!(page.left_out, [other]);
}

#[test]
fn an_edited_card_keeps_its_links_and_a_recording_can_be_asked() {
    let card = |meaning: &str| {
        let own = json!({"id": "m1", "form": "橋", "sound": "はし", "meaning": meaning, "audio": "clip-1"});
        asked(json!({"item": null, "own": own, "links": [], "options": null}))
    };
    let (before, after) = (card("bridge"), card("a bridge"));
    let names = |page: &AskPage| page.questions.iter().flat_map(parts).collect::<Vec<_>>();
    assert_eq!(names(&before), names(&after));
    let heard = before
        .questions
        .iter()
        .find(|question| question.cue[0].ch == "sound")
        .unwrap();
    assert_eq!(
        (heard.cue[0].v.as_str(), parts(heard)),
        ("clip-1", vec!["ja:own/m1/heard>sense".to_owned()])
    );
}

#[test]
fn the_learners_words_replace_the_dictionary_and_the_link_stays_the_same() {
    let own = json!({"id": "m1", "form": "橋", "sound": "", "meaning": "Bruecke", "audio": null});
    let mine = asked(json!({"item": "jmdict:1", "own": own, "links": [], "options": null}));
    let plain = asked(json!({"item": "jmdict:1", "own": null, "links": [], "options": null}));
    assert_eq!(parts(&mine.questions[0]), parts(&plain.questions[0]));
    assert!(text(&mine.questions[0].answer).starts_with("Bruecke"));
}

#[test]
fn a_chosen_option_is_judged_by_the_package() {
    let all = asked(json!({"item": "jmdict:1", "own": null, "links": [], "options": null}));
    let spelling = parts(&all.questions[1])[0].clone();
    let page = asked(json!({"item": "jmdict:1", "own": null, "links": [spelling],
        "options": {"seed": 7, "others": ["jmdict:2", "jmdict:3"]}}));
    let question = &page.questions[0];
    let ResponseSpec::ChoiceId { options } = &question.response else {
        panic!("options")
    };
    let labels: BTreeSet<_> = options.iter().map(|option| option.label.as_str()).collect();
    assert_eq!(labels, BTreeSet::from(["橋", "箸", "ハシ箱"]));
    for (at, option) in options.iter().enumerate() {
        let response = json!({"chose": {"options": [], "chosen": at + 1}});
        let request = CheckRequest {
            task: question.task.clone(),
            response: serde_json::from_value(response).unwrap(),
        };
        let result = check(&request).unwrap();
        result
            .check(question.parts.iter().map(|part| part.id.as_str()))
            .unwrap();
        assert_eq!(
            result.parts[0].got,
            if option.label == "橋" {
                Got::Right
            } else {
                Got::Wrong
            }
        );
    }
}

#[test]
fn seeded_choices_put_the_answer_in_every_position() {
    let all = asked(json!({"item":"jmdict:1","links":[]}));
    let spelling = &all.questions[1].parts[0].id;
    let positions: BTreeSet<_> = (1..=40)
        .map(|seed| {
            let page = asked(json!({"item":"jmdict:1","links":[spelling],
            "options":{"seed":seed,"others":["jmdict:2","jmdict:3","jmdict:4"]}}));
            let ResponseSpec::ChoiceId { options } = &page.questions[0].response else {
                panic!("options")
            };
            options
                .iter()
                .position(|option| option.label == "橋")
                .unwrap()
        })
        .collect();
    assert_eq!(positions, BTreeSet::from([0, 1, 2, 3]));
}

/// A definition is never erased, so it holds nothing the learner wrote.
#[test]
fn a_saved_word_the_dictionary_no_longer_has_is_asked_as_the_learners_own_card() {
    let own =
        json!({"id": "m1", "form": "橋", "sound": "", "meaning": "what I noted", "audio": null});
    let page = asked(json!({"item": "jmdict:404", "own": own, "links": [], "options": null}));
    let shown = |shown: &[mlearn_core::history::Shown]| shown[0].v.clone();
    assert!(page
        .questions
        .iter()
        .any(|question| shown(&question.answer) == "what I noted"));
    for question in &page.questions {
        assert!(!question.links.is_empty());
        for link in &question.links {
            assert!(link.link.to_string().starts_with("ja:own/m1/"));
            assert!(link.ends.values().all(|end| shown(&end.shown) == "m1"));
        }
    }
}
