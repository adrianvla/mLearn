//! English package: UAX #29 spans, WordNet 3.0 exceptions and Morphy suffix rules.
//! Candidates are lexical senses, not a claim of contextual disambiguation.
use mlearn_core::{Capability, LexicalEntry};
use mlearn_language_sdk::{
    Call,
    serde_json::{self, Value, json},
};
mod calls;
mod catalog;
mod grammar;
mod links;
mod morphology;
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
fn read(key: &str) -> Result<Option<Value>, String> {
    mlearn_language_sdk::resource_get("lexicon.sqlite", key)?
        .map(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
        .transpose()
}
fn handle(call: Call) -> Result<Value, String> {
    if calls::NAMES.contains(&call.capability.as_str()) {
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            mlearn_language_sdk::resource_keys("lexicon.sqlite", prefix, after, limit)
        };
        return calls::handle(&call.capability, call.input, &read, &keys);
    }
    match call.capability.as_str() {
        "image.ocr.profile.v1" => Ok(ocr::profile()),
        "image.ocr.geometry.v1" => ocr::geometry(call.input),
        "image.ocr.recognition.v1" => ocr::recognition(call.input),
        "image.ocr.postprocess.v1" => ocr::postprocess(call.input),
        "language.describe.v1" => Ok(
            json!({"language":"en","label":"English — WordNet 3.0","capabilities":capabilities().into_iter().chain(grammar::capabilities()).collect::<Vec<_>>(),"annotationCapability":"org.mlearn.english:meaning","attribution":format!("Princeton WordNet 3.0. All senses are alternatives; no contextual sense disambiguation. {}",grammar::ATTRIBUTION),"catalog":catalog::description()}),
        ),
        "target.inspect.v1" => {
            let id = call
                .input
                .get("targetId")
                .and_then(Value::as_str)
                .ok_or("Expected targetId")?;
            serde_json::to_value(inspect(id, &read)?).map_err(|error| error.to_string())
        }
        _ => Err("Unsupported English capability".into()),
    }
}
fn inspect(
    id: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<LexicalEntry, String> {
    if id == grammar::TARGET {
        return Ok(grammar::entry());
    }
    let sense = validate_target(id, lookup)?;
    let headword = id.splitn(4, ':').nth(3).ok_or("Target lemma missing")?;
    let headword = headword.replace('_', " ");
    let definition = sense["definition"].as_str().ok_or("Invalid definition")?;
    Ok(LexicalEntry {
        target_id: id.into(),
        headword,
        reading: None,
        presentation: None,
        part_of_speech: sense["pos"].as_str().ok_or("Invalid sense")?.into(),
        definition: definition.into(),
        summary: None,
        senses: None,
        attribution: "Princeton WordNet 3.0".into(),
        capabilities: capabilities(),
    })
}
fn validate_target(
    id: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Value, String> {
    let parts: Vec<_> = id.splitn(4, ':').collect();
    if parts.len() != 4 || parts[0] != "wn30" {
        return Err("Unknown English target identity".into());
    }
    let known =
        lookup(&format!("lemma/{}", parts[3].to_lowercase()))?.ok_or("Target lemma missing")?;
    if !known
        .as_array()
        .is_some_and(|values| values.iter().any(|value| value.as_str() == Some(id)))
    {
        return Err("Target is not a declared lexical sense".into());
    }
    let sense = lookup(&format!("sense/{}:{}", parts[1], parts[2]))?.ok_or("Sense missing")?;
    if !sense["pos"].is_string() || !sense["definition"].is_string() {
        return Err("Invalid lexical sense".into());
    }
    Ok(sense)
}
mlearn_language_sdk::export_plugin!(handle);
#[cfg(test)]
mod tests {
    use super::*;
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
