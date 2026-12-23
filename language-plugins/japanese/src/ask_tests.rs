use super::*;
use mlearn_core::{
    history::{Got, Share, Shown},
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
            "senses": [{"pos": ["noun"], "glosses": [gloss]}]})
    };
    Ok(match key {
        "entry/1" => Some(word("jmdict:1", "橋", "はし", "bridge")),
        "entry/2" => Some(word("jmdict:2", "箸", "はし", "chopsticks")),
        "entry/3" => Some(word("jmdict:3", "ハシ箱", "はしばこ", "chopstick box")),
        "linguistic/3:橋はし" => Some(json!({"accent": [{"drop": 2, "pos": []}], "jlpt": []})),
        _ => None,
    }
    .map(Rc::new))
}

fn asked(request: Value) -> AskPage {
    let request: AskRequest = serde_json::from_value(request).unwrap();
    let page = ask(&request, &lookup).unwrap();
    page.check(&request).unwrap();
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
    assert_eq!(read.gives.get(&spelling), Some(&Share::All));
    let meaning = LinkEnd::parse(&parts(read)[0]).unwrap();
    assert_eq!(read.reveals.get(&meaning), Some(&Share::All));
    let left: Vec<_> = page.left_out.iter().map(ToString::to_string).collect();
    assert_eq!(left.len(), 2, "without a recording: {left:?}");
    assert!(
        left.iter().any(|link| link.starts_with("ja:heard/"))
            && left.iter().any(|link| link.ends_with(">tune"))
    );
}

#[test]
fn a_reading_that_stands_in_the_word_is_not_asked() {
    let own = json!({"id": "m1", "phrase": "ハシ", "reading": "はし", "meaning": "bridge", "audio": null});
    let page = asked(json!({"item": null, "own": own, "links": [], "options": null}));
    assert_eq!(parts(&page.questions[0]), ["ja:own/m1/written>sense"]);
    assert!(page
        .left_out
        .iter()
        .any(|link| link.to_string() == "ja:own/m1/reading>sound"));
}

#[test]
fn an_edited_card_keeps_its_links_and_a_recording_can_be_asked() {
    let card = |meaning: &str| {
        let own = json!({"id": "m1", "phrase": "橋", "reading": "はし", "meaning": meaning, "audio": "clip-1"});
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
    let own =
        json!({"id": "m1", "phrase": "橋", "reading": "", "meaning": "Bruecke", "audio": null});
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
        result.check(question).unwrap();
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
