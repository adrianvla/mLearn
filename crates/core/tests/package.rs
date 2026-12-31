//! The five package calls with an invented signed language: no writing, two channels in time,
//! a sign made in two places at once and a mark that is only there because nothing moves.
use mlearn_core::history::{
    Event, KnowledgeState, Lineage, LinkEnd, Record, Refused, Standing, statements,
};
use mlearn_core::package::*;
use serde_json::{Value, json};

fn parsed<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("the shape of the contract")
}

fn language() -> Value {
    json!({
        "language": "x-tide", "label": "Tide", "attribution": "Invented",
        "channels": [
            {"id": "hands", "label": "Hands", "unit": "time"},
            {"id": "face", "label": "Face", "unit": "time"}],
        "kinds": [{"id": "means", "label": "Meaning", "ends": [
            {"end": "sign", "label": "The sign"}, {"end": "idea", "label": "What it means"}]}],
        "abilities": [
            {"id": "understand", "label": "Understand", "kind": "means", "end": "idea"},
            {"id": "sign", "label": "Sign", "kind": "means", "end": "sign"}],
        "situations": [
            {"id": "watch", "label": "Watch", "ways": [["understand"]]},
            {"id": "talk", "label": "Talk", "ways": [["understand", "sign"]]}]
    })
}

fn wave() -> Value {
    json!({"items": [{
        "item": "tide:wave", "label": "sign", "shown": [{"ch": "hands", "v": "clip:wave"}],
        "links": [{"link": "tide:wave=sea", "kind": "means", "ends": {
            "sign": {"dot": "tide:wave", "shown": [{"ch": "hands", "v": "clip:wave"}]},
            "idea": {"dot": "tide:sea", "shown": [{"ch": "hands", "v": "picture:sea"}]}}}],
        "main": {"understand": "tide:wave=sea>idea", "sign": "tide:wave=sea>sign"},
        "attribution": "Invented"}], "next": null})
}

fn question() -> Value {
    json!({"task": "wave?", "cue": [{"ch": "hands", "v": "clip:wave"}],
        "answer": [{"ch": "hands", "v": "picture:sea"}],
        "parts": [{"id": "idea", "label": "Meaning", "need": "tide:wave=sea>idea"}],
        "links": [{"link": "tide:wave=sea", "kind": "means", "ends": {
            "sign": {"dot": "tide:wave", "shown": [{"ch": "hands", "v": "clip:wave"}]},
            "idea": {"dot": "tide:sea", "shown": [{"ch": "hands", "v": "picture:sea"}]}}}],
        "scaffolds": [{"kind": "solution", "gives": {"tide:wave=sea>sign": "all"}}], "offered": [],
        "response": {"kind": "self_report"}, "attribution": "Invented", "limitations": "None"})
}

fn ask_everything() -> AskRequest {
    parsed(
        json!({"item": "tide:wave", "own": null, "links": ["tide:wave=sea>idea"], "options": null}),
    )
}

fn refused(result: Result<(), Refused>, why: &str) {
    assert_eq!(result.expect_err(why).to_string(), why);
}

#[test]
fn a_language_without_writing_goes_through_all_five_calls_into_a_state() {
    let language: Description = parsed(language());
    language.check().expect("a language");
    let page: LinksPage = parsed(wave());
    page.check(&language, false).expect("links");

    // One sign on the hands with a pause inside it, and a mark at a moment with no length.
    let request: ReadRequest = parsed(json!({"content": [
        {"ch": "hands", "v": "clip:story"}, {"ch": "face", "v": "clip:story"}]}));
    let read: ReadPage = parsed(json!({"found": [
        [{"items": [{"item": "tide:wave", "dots": ["tide:wave"]}], "places": [[0, 400], [900, 1200]]}],
        [{"items": [{"item": "tide:still", "dots": ["tide:still"]}], "places": [[400, 400]]}]]}));
    read.check(&language, &request).expect("what was there");

    let asked: AskPage = parsed(json!({"questions": [question()], "leftOut": []}));
    asked
        .check(&language, &ask_everything())
        .expect("a question");
    let result: CheckResult =
        parsed(json!({"parts": [{"id": "idea", "got": "right", "reason": "same"}]}));
    result.check(["idea"]).expect("a verdict");
    assert!(
        result.check(["idea", "sign"]).is_err(),
        "a part without a verdict"
    );

    let part = &asked.questions[0].parts[0];
    let answer = json!({"k": "answer/1", "environment": "review", "rel": {"tide": "1"}, "task": "wave?",
        "origin": {"by": "a", "c": 1, "t": 1_700_000_000_000_i64, "z": 0},
        "cue": asked.questions[0].cue, "scaffolds": [],
        "parts": [{"need": part.need, "got": result.parts[0].got, "judge": "check"}]});
    let record = Record {
        id: mlearn_core::history::EventId::of("test", &["wave"]),
        event: Event::parse(&answer.to_string()).expect("an answer"),
    };
    let state = |link: &str| {
        let link = LinkEnd::parse(link).expect("a link");
        Standing::of(&statements(
            &link,
            &Lineage::default(),
            std::slice::from_ref(&record),
        ))
        .state()
    };
    assert_eq!(state("tide:wave=sea>idea"), KnowledgeState::InferredKnown);
    assert_eq!(state("tide:wave=sea>sign"), KnowledgeState::Untracked);

    let definition = page.items[0].links[0].definition("tide", "1");
    let text = definition.to_text().expect("a definition");
    assert_eq!(
        Event::parse(&text).expect("the same definition"),
        definition
    );
}

#[test]
fn a_description_that_contradicts_itself_is_refused() {
    let broken = |change: fn(&mut Value)| {
        let mut value = language();
        change(&mut value);
        parsed::<Description>(value).check()
    };
    refused(
        broken(|l| l["abilities"][0]["end"] = json!("smell")),
        "an ability is an end of a declared kind",
    );
    refused(
        broken(|l| l["situations"][0]["ways"] = json!([["fly"]])),
        "a situation needs declared abilities",
    );
    refused(
        broken(|l| l["channels"][1]["id"] = json!("hands")),
        "every name in a description is given once",
    );
}

#[test]
fn links_that_do_not_fit_their_language_are_refused() {
    let language: Description = parsed(language());
    let broken = |change: fn(&mut Value)| {
        let mut value = wave();
        change(&mut value["items"][0]);
        parsed::<LinksPage>(value).check(&language, false)
    };
    refused(
        broken(|i| {
            i["links"][0]["ends"]
                .as_object_mut()
                .expect("ends")
                .remove("idea");
        }),
        "a link has exactly the ends of its kind",
    );
    refused(
        broken(|i| i["main"]["sign"] = json!("tide:other>sign")),
        "a main link belongs to its item and its ability",
    );
    refused(
        broken(|i| i["links"][0]["sameAs"] = json!(["tide:wave=sea"])),
        "a link is not its own older name",
    );
}

#[test]
fn a_frequency_is_a_possible_number_or_missing() {
    let language: Description = parsed(language());
    let with = |times: f64| {
        let mut value = wave();
        value["items"][0]["perMillion"] = json!(times);
        parsed::<LinksPage>(value).check(&language, false)
    };
    with(0.26).expect("a rare sign");
    for impossible in [0.0, -1.0, 1_000_001.0] {
        refused(
            with(impossible),
            "an item is met more than never and at most a million times in a million words",
        );
    }
}

#[test]
fn a_place_in_text_never_cuts_a_character() {
    let mut value = language();
    value["channels"][0] = json!({"id": "text", "label": "Text", "unit": "text"});
    let language: Description = parsed(value);
    let request: ReadRequest = parsed(json!({"content": [{"ch": "text", "v": "aé"}]}));
    let at = |from: u32, to: u32| {
        let page: ReadPage = parsed(json!({"found": [[{"items": [], "places": [[from, to]]}]]}));
        page.check(&language, &request)
    };
    at(1, 3).expect("the second character");
    refused(at(1, 2), "a place is a stretch of the content");
    refused(at(1, 9), "a place is a stretch of the content");
}

#[test]
fn a_question_never_gives_away_what_it_asks_and_nothing_is_dropped_silently() {
    let mut given = question();
    given["scaffolds"] = json!([{"kind": "cue", "gives": {"tide:wave=sea>idea": "all"}}]);
    let page: AskPage = parsed(json!({"questions": [given], "leftOut": []}));
    refused(
        page.check(&parsed(language()), &ask_everything()),
        "a question does not give away what it asks",
    );
    for kind in ["inspector", "picture"] {
        let mut other = question();
        other["scaffolds"] = json!([{"kind": kind, "gives": {}}]);
        let page: AskPage = parsed(json!({"questions": [other], "leftOut": []}));
        refused(
            page.check(&parsed(language()), &ask_everything()),
            "a question shows its cue and its solution",
        );
        let mut other = question();
        other["offered"] = json!([{"label": "Look", "scaffold": {"kind": kind, "gives": {}}}]);
        let page: AskPage = parsed(json!({"questions": [other], "leftOut": []}));
        refused(
            page.check(&parsed(language()), &ask_everything()),
            "an offered scaffold has the package's name",
        );
    }

    let page: AskPage = parsed(json!({"questions": [], "leftOut": []}));
    refused(
        page.check(&parsed(language()), &ask_everything()),
        "a link that cannot be asked is named as left out",
    );
    let page: AskPage = parsed(json!({"questions": [], "leftOut": ["tide:wave=sea>idea"]}));
    page.check(&parsed(language()), &ask_everything())
        .expect("said openly");
}

/// What a question says about its links is stored with the answer. If it could not be stored, the
/// learner would be stuck on that card.
#[test]
fn a_question_whose_answer_could_not_be_stored_is_refused() {
    let broken = |change: fn(&mut Value)| {
        let mut question = question();
        change(&mut question["links"][0]);
        let page: AskPage = parsed(json!({"questions": [question], "leftOut": []}));
        page.check(&parsed(language()), &ask_everything())
    };
    refused(
        broken(|link| link["kind"] = json!("other")),
        "a link has a declared kind",
    );
    refused(
        broken(|link| link["ends"]["idea"]["shown"] = json!([])),
        "an end can be shown",
    );
}

#[test]
fn only_the_list_may_name_a_main_link_without_explaining_it() {
    let mut value = wave();
    value["items"][0]["links"] = json!([]);
    value["total"] = json!(1);
    let page: LinksPage = parsed(value);
    page.check(&parsed(language()), true).expect("a list");
    refused(
        page.check(&parsed(language()), false),
        "a main link belongs to its item and its ability",
    );
}

#[test]
fn a_question_is_asked_in_one_writing() {
    let language: Description = parsed(language());
    let asked = |cue: Value| {
        let mut question = question();
        question["cue"] = cue;
        let page: AskPage = parsed(json!({"questions": [question], "leftOut": []}));
        page.check(&language, &ask_everything())
    };
    let part = |v: &str, writing: &str| json!({"ch": "hands", "v": v, "writing": writing});
    assert!(asked(json!([part("a", "zh-Hans"), part("b", "zh-Hans")])).is_ok());
    let mixed = asked(json!([part("a", "zh-Hans"), part("b", "zh-Hant")]));
    refused(mixed, "a question is in one writing");
}
