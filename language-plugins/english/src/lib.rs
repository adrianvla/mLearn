//! English package: UAX #29 spans, WordNet 3.0 exceptions and Morphy suffix rules.
//! Candidates are lexical senses, not a claim of contextual disambiguation.
use mlearn_core::Capability;
use mlearn_language_sdk::{Call, Output, output};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
mod calls;
mod catalog;
mod grammar;
mod links;
mod morphology;
mod notes;
mod ocr;
const PACKAGE: &str = "org.mlearn.english";
const ATTRIBUTION: &str =
    "Princeton WordNet 3.0. The meanings of a word are listed, not told apart in a sentence.";
fn capabilities() -> Vec<Capability> {
    vec![
        Capability {
            id: "org.mlearn.english:spelling".into(),
            label: "Written recognition".into(),
        },
        Capability {
            id: "org.mlearn.english:meaning".into(),
            label: "Meaning".into(),
        },
        Capability {
            id: "org.mlearn.english:listening".into(),
            label: "Listening recognition".into(),
        },
    ]
}
/// Reads every record once during a call.
fn remembering() -> impl Fn(&str) -> Result<Option<calls::Record>, String> {
    let known = RefCell::new(BTreeMap::<String, Option<calls::Record>>::new());
    move |key| {
        if let Some(record) = known.borrow().get(key) {
            return Ok(record.clone());
        }
        let record = mlearn_language_sdk::resource_get("lexicon.sqlite", key)?.map(Rc::new);
        known.borrow_mut().insert(key.into(), record.clone());
        Ok(record)
    }
}
fn handle(call: Call) -> Result<Output, String> {
    if calls::NAMES.contains(&call.capability.as_str()) {
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            mlearn_language_sdk::resource_keys("lexicon.sqlite", prefix, after, limit)
        };
        return calls::handle(&call.capability, call.input, &remembering(), &keys);
    }
    let answer = match call.capability.as_str() {
        "image.ocr.profile.v1" => Ok(ocr::profile()),
        "image.ocr.geometry.v1" => ocr::geometry(call.input),
        "image.ocr.recognition.v1" => ocr::recognition(call.input),
        "image.ocr.postprocess.v1" => ocr::postprocess(call.input),
        _ => Err("Unsupported English capability".into()),
    }?;
    output(&answer)
}
mlearn_language_sdk::export_plugin!(handle);
#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::{Value, json};
    use morphology::candidates;
    use unicode_segmentation::UnicodeSegmentation;
    #[test]
    fn unsupported_script_is_not_reported_as_empty_english_analysis() {
        let result = handle(Call {
            capability: "read".into(),
            input: json!({"content":[{"ch":"text","v":"日本語"}]}),
        });
        assert!(result.unwrap_err().contains("English"));
    }
    #[test]
    fn unicode_spans_and_irregular_forms_resolve_without_claiming_a_sense() {
        let lookup = |k: &str| -> Result<Option<Value>, String> {
            Ok(match k {
                "exception/noun/children" => Some(json!(["child"])),
                "lemma/child" => Some(json!(["wn30:n:0001:child", "wn30:n:0002:child"])),
                "lemma/walk" => Some(json!(["wn30:v:0003:walk", "wn30:n:0004:walk"])),
                _ => None,
            })
        };
        assert_eq!(candidates("CHILDREN", &lookup).unwrap().len(), 2);
        assert_eq!(
            candidates("walked", &lookup).unwrap(),
            vec!["wn30:v:0003:walk"]
        );
        let text = "👩🏽‍💻 café children";
        let ranked = |k: &str| -> Result<Option<Value>, String> {
            Ok((k == "lemma/walk").then(|| {
                json!([
                    "wn30:v:01904930:walk",
                    "wn30:v:01113473:walk",
                    "wn30:n:00283568:walk"
                ])
            }))
        };
        assert_eq!(
            candidates("walked", &ranked).unwrap(),
            vec!["wn30:v:01904930:walk", "wn30:v:01113473:walk"],
            "the most frequent sense stays first"
        );
        for (offset, word) in text.unicode_word_indices() {
            assert_eq!(&text[offset..offset + word.len()], word);
        }
    }
}
