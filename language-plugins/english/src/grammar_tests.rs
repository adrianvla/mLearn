use super::*;
use mlearn_core::{ResponseSpec, history::ScaffoldKind, package::Question};

#[test]
fn the_grammar_unit_judges_what_it_can_and_nothing_else() {
    let page = asked(json!({"item": grammar::TARGET, "own": null, "links": [], "options": null}));
    let [typed, contrast, recall] = page.questions.as_slice() else {
        panic!("three questions")
    };
    let form = LinkEnd::parse("en:grammar/past-simple-negative>form").unwrap();
    assert_eq!(
        contrast.given_away(&ScaffoldKind::Cue).get(&form),
        Some(&Share::All)
    );
    let judged = |question: &Question, response: Value| -> Got {
        let result: mlearn_core::package::CheckResult = call(
            "check",
            json!({"task": question.task, "response": response}),
        );
        result
            .check(question.parts.iter().map(|p| p.id.as_str()))
            .unwrap();
        result.parts[0].got
    };
    let made = |text: &str| json!({"made": [{"ch": "text", "v": text}]});
    assert_eq!(typed.response, ResponseSpec::TypedText { max_bytes: 2048 });
    for (raw, expected) in [
        (" Didn't fold\n", Got::Right),
        (" DID NOT FOLD \r\n", Got::Right),
        ("\u{a0}did not fold", Got::Right),
        ("did not folded", Got::Wrong),
        ("does not fold", Got::Wrong),
        ("", Got::Wrong),
        ("refused to fold", Got::Unjudged),
        ("never folded", Got::Unjudged),
        ("did  not fold", Got::Unjudged),
        ("didn’t fold", Got::Unjudged),
    ] {
        assert_eq!(judged(typed, made(raw)), expected, "{raw:?}");
    }
    assert_eq!(judged(typed, json!({"made": []})), Got::Wrong);
    let chose = |at: u32| json!({"chose": {"options": [], "chosen": at}});
    assert_eq!(judged(contrast, chose(1)), Got::Right);
    assert_eq!(judged(contrast, chose(2)), Got::Wrong);
    let sense = LinkEnd::parse("en:grammar/past-simple-negative>sense").unwrap();
    assert_eq!(contrast.stands_for, [("1".to_owned(), sense)].into());
    assert_eq!(recall.response, ResponseSpec::SelfReport);
    for (task, response) in [
        (recall.task.as_str(), made("did not + verb")),
        (typed.task.as_str(), chose(1)),
        (contrast.task.as_str(), made("negative")),
        (
            "org.mlearn.english:grammar/unknown/typed",
            made("did not fold"),
        ),
    ] {
        assert!(
            handle(
                "check",
                json!({"task":task,"response":response}),
                &stored(lookup),
                &keys
            )
            .is_err()
        );
    }
}

#[test]
fn grammar_tests_only_the_requested_end_and_reveals_both_ends() {
    let item = grammar::item().unwrap();
    for (ability, count) in [
        ("org.mlearn.english:grammar-form", 2),
        ("org.mlearn.english:grammar-meaning", 1),
    ] {
        let link = &item.main[ability];
        let foreign = LinkEnd::parse("en:written/walk/n0002>sense").unwrap();
        let page = asked(json!({"item":grammar::TARGET,"links":[link, foreign]}));
        assert_eq!(page.left_out, [foreign]);
        assert_eq!(page.questions.len(), count);
        for q in page.questions {
            let [part] = q.parts.as_slice() else {
                panic!("one grammar part")
            };
            assert_eq!(part.id, link.to_string());
            assert_eq!(part.ability.as_deref(), Some(ability));
            assert!(!q.given_away(&ScaffoldKind::Cue).contains_key(link));
            for end in item.main.values() {
                assert_eq!(
                    q.given_away(&ScaffoldKind::Solution).get(end),
                    Some(&Share::All)
                );
            }
        }
    }
}

fn dispatch(capability: &str, input: Value) -> Result<Value, String> {
    let answer = crate::handle(mlearn_language_sdk::Call {
        capability: capability.into(),
        input,
    })
    .map_err(|error| error.to_string())?;
    serde_json::from_str(answer.get()).map_err(|error| error.to_string())
}

#[test]
fn the_grammar_unit_belongs_to_a_described_kind() {
    let catalog = crate::catalog::description().unwrap();
    catalog.validate(crate::PACKAGE).unwrap();
    assert!(
        catalog
            .kinds
            .iter()
            .any(|kind| kind.id == grammar::kind().id)
    );
}

/// Whoever understands thousands of words has to be able to say so first.
#[test]
fn word_sync_begins_with_what_a_word_means() {
    let asked = crate::catalog::description()
        .unwrap()
        .word_sync_abilities
        .unwrap();
    assert_eq!(asked[0], "org.mlearn.english:meaning");
}

#[test]
fn an_unknown_grammar_unit_is_an_error() {
    let unknown = "org.mlearn.english:grammar/affirmative-past";
    assert!(dispatch("ask", json!({"item":unknown,"links":[]})).is_err());
}
