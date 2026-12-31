//! An invented signed language, compiled as a package, through the real host.
use mlearn_core::history::{
    Event, EventId, Got, KnowledgeState, Lineage, LinkEnd, Record, Standing, statements,
};
use mlearn_core::package::*;
use mlearn_language_host::{AssetMap, CompiledPlugin};
use serde_json::{Value, json};

struct Tide(CompiledPlugin);

impl Tide {
    fn open() -> Self {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = root.join("target/wasm32-unknown-unknown/release/mlearn_example_tide.wasm");
        let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
        Self(CompiledPlugin::new(&code, AssetMap::new()).expect("a package"))
    }
    fn call<T: serde::de::DeserializeOwned>(&self, call: &str, input: Value) -> T {
        let answer = self.0.invoke(call, input).expect("an answer");
        serde_json::from_value(answer).expect("the shape of the contract")
    }
}

#[test]
fn a_language_without_writing_works_through_the_real_host() {
    let tide = Tide::open();
    let language: Description = tide.call("describe", Value::Null);
    language.check().expect("a language");
    let list: LinksPage = tide.call("links", json!({"of": "page", "after": null, "limit": 64}));
    list.check(&language, true).expect("signs");
    assert_eq!((list.items.len(), list.total), (3, Some(3)));

    // "boat" is made in two halves around "wave"; then the hands stop, and "wave" comes again.
    let hands = "boat- 0 300, wave 300 500, -boat 500 800, wave 900 1100";
    let content = json!({"content": [{"ch": "hands", "v": hands}]});
    let read: ReadPage = tide.call("read", content.clone());
    let request = serde_json::from_value(content).expect("content");
    read.check(&language, &request).expect("what was there");
    let found: Vec<_> = read.found[0]
        .iter()
        .map(|found| (found.items[0].item.to_string(), found.places.clone()))
        .collect();
    let sign = |name: &str| format!("tide:sign/{name}");
    assert_eq!(
        found,
        [
            (sign("boat"), vec![(0, 300), (500, 800)]),
            (sign("wave"), vec![(300, 500)]),
            (sign("still"), vec![(900, 900)]),
            (sign("wave"), vec![(900, 1100)]),
        ]
    );

    // A question with options, answered rightly, becomes "Known?" for understanding only.
    let understand = "tide:means/wave>idea";
    let ask = json!({"item": sign("wave"), "own": null, "links": [understand],
        "options": {"seed": 3, "others": [sign("boat"), sign("still")]}});
    let page: AskPage = tide.call("ask", ask.clone());
    let request = serde_json::from_value(ask).expect("a request");
    page.check(&language, &request).expect("a question");
    let question = &page.questions[0];
    assert_eq!(
        (question.cue[0].ch.as_str(), question.answer[0].ch.as_str()),
        ("hands", "picture")
    );
    let mut right = 0;
    for chosen in 1..=3 {
        let response = json!({"chose": {"options": [], "chosen": chosen}});
        let input = json!({"task": question.task, "response": response});
        let result: CheckResult = tide.call("check", input);
        result
            .check(question.parts.iter().map(|part| part.id.as_str()))
            .expect("a verdict");
        if result.parts[0].got != Got::Right {
            continue;
        }
        right += 1;
        let answer = json!({"k": "answer/1", "environment": "review", "rel": {"tide": "1"}, "task": question.task,
            "origin": {"by": "a", "c": 1, "t": 1_700_000_000_000_i64, "z": 0}, "cue": question.cue, "scaffolds": [],
            "parts": [{"need": question.parts[0].need, "got": result.parts[0].got, "judge": "check"}]});
        let record = [Record {
            id: EventId::of("test", &["wave"]),
            event: Event::parse(&answer.to_string()).expect("an answer"),
        }];
        let state = |link: &str| {
            let link = LinkEnd::parse(link).expect("a link");
            Standing::of(&statements(&link, &Lineage::default(), &record)).state()
        };
        assert_eq!(state(understand), KnowledgeState::InferredKnown);
        assert_eq!(state("tide:means/wave>sign"), KnowledgeState::Untracked);
    }
    assert_eq!(right, 1);
}
