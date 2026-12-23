use crate::{JapaneseEngine, Token, DICTIONARY_BYTES};
use mlearn_core::Capability;
use mlearn_language_sdk::{
    serde_json::{self, json, Value},
    Call,
};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
#[path = "ask.rs"]
mod ask;
#[path = "calls.rs"]
mod calls;
#[path = "catalog.rs"]
mod catalog;
#[path = "characters.rs"]
mod characters;
#[path = "links.rs"]
mod links;
#[path = "ocr.rs"]
mod ocr;
#[path = "outcome.rs"]
mod outcome;
#[path = "presentation.rs"]
mod presentation;
#[path = "read.rs"]
mod read;

thread_local! {
    static ENGINE: RefCell<Option<JapaneseEngine>> = const { RefCell::new(None) };
}
const PACKAGE: &str = "org.mlearn.japanese";
// The pinned publisher's creation-date record is source information, not vocabulary.
const SOURCE_METADATA_TARGET: &str = "jmdict:9999999";
const ATTRIBUTION: &str = concat!(
    "JMdict (2026-10-17), James William Breen / EDRDG, CC-BY-SA-4.0. https://www.edrdg.org/edrdg/licence.html\n",
    "Pitch: Uros Ozvatic / Kanjium, repackaged by toasted-nutbread; CC-BY-SA-4.0. https://github.com/mifunetoshiro/kanjium ; https://creativecommons.org/licenses/by-sa/4.0/\n",
    "JLPT vocabulary list: mLearn reference 1788f9c7. Not an official syllabus."
);

fn initialize() -> Result<(), String> {
    let bytes = mlearn_language_sdk::read_resource(
        "sudachi.dic",
        DICTIONARY_BYTES,
        "34bdc3d279530567399874e62d7f98ea327c536dd7029a3dfdf5c694db1942c7",
    )?;
    let engine =
        JapaneseEngine::from_verified_dictionary_bytes(bytes).map_err(|e| e.to_string())?;
    let metadata = read_record("metadata")?.ok_or("JMdict metadata missing")?;
    validate_lexicon_metadata(&metadata)?;
    ENGINE.with(|owner| *owner.borrow_mut() = Some(engine));
    Ok(())
}
fn validate_lexicon_metadata(metadata: &Value) -> Result<(), String> {
    if metadata["schema"] != "org.mlearn.japanese.lexicon"
        || metadata["schemaVersion"] != 5
        || metadata["valueCodec"] != "zlib-json-v1"
        || metadata["linguisticSchema"]["id"] != "org.mlearn.japanese.linguistic"
        || metadata["linguisticSchema"]["version"] != 1
    {
        return Err("JMdict data is incompatible with this package".into());
    }
    characters::count(metadata).map(|_| ())
}
fn capabilities() -> Vec<Capability> {
    [
        ("spelling", "Written recognition"),
        ("meaning", "Meaning"),
        ("reading", "Reading"),
        ("listening", "Listening recognition"),
    ]
    .into_iter()
    .map(|(id, label)| Capability {
        id: format!("{PACKAGE}:{id}"),
        label: label.into(),
    })
    .collect()
}
fn dictionary_capabilities(target: &str) -> Vec<Capability> {
    if target == SOURCE_METADATA_TARGET {
        Vec::new()
    } else {
        capabilities()
    }
}

fn read_record(key: &str) -> Result<Option<Value>, String> {
    mlearn_language_sdk::resource_get("lexicon.sqlite", key)?
        .map(|bytes| {
            if key == "metadata" {
                return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
            }
            decode_record(&bytes)
        })
        .transpose()
}
fn decode_record(bytes: &[u8]) -> Result<Value, String> {
    let decoded = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, 65536)
        .map_err(|e| format!("Invalid compressed lexical record: {e:?}"))?;
    serde_json::from_slice(&decoded).map_err(|e| e.to_string())
}
fn hiragana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{30a1}'..='\u{30f6}' => char::from_u32(u32::from(c) - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}
#[derive(Deserialize)]
struct Candidate {
    id: String,
    reading: String,
    /// The classes of the text analyzer it can be.
    classes: Vec<String>,
    /// If this spelling has no pitch or level of its own: the ones with this reading that do.
    #[serde(default)]
    others: Vec<String>,
}

/// An entry a word can be.
struct FoundEntry {
    id: String,
    /// The reading it was found under.
    reading: String,
    /// Its spellings with that reading that can have a pitch or a level.
    spelled: Vec<String>,
}

fn found_entries(
    token: &Token,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<FoundEntry>, String> {
    if token.oov {
        return Ok(vec![]);
    }
    let mut targets: Vec<FoundEntry> = Vec::new();
    // Prefer the tokenizer's normalized spelling over same-reading homographs
    // from the dictionary form. Keep every alternative as a separate identity.
    for (index, form) in [token.normalized.as_str(), token.lemma.as_str()]
        .into_iter()
        .enumerate()
    {
        if index == 1 && token.lemma == token.normalized {
            continue;
        }
        if form.len() + 5 > 256 {
            continue;
        }
        if let Some(value) = lookup(&format!("form/{form}"))? {
            let values =
                Vec::<Candidate>::deserialize(value.as_ref()).map_err(|e| e.to_string())?;
            if values.len() > 128 {
                return Err("JMdict candidate set exceeds its bound".into());
            }
            for candidate in values {
                // An inflected surface reading is not a lemma reading. Preserve
                // reading ambiguity there instead of forcing an invented reading.
                let uninflected = token.display_text.as_ref().unwrap_or(&token.surface)
                    == &token.lemma
                    || token.pos.get(4).is_some_and(|p| p == "*");
                let reading_matches =
                    !uninflected || hiragana(&token.reading) == hiragana(&candidate.reading);
                let category = token.pos.first();
                if !reading_matches
                    || !category.is_some_and(|category| candidate.classes.contains(category))
                {
                    continue;
                }
                let mut spelled = candidate.others;
                spelled.push(form.to_owned());
                match targets.iter_mut().find(|found| found.id == candidate.id) {
                    Some(found) if found.reading == candidate.reading => {
                        found.spelled.append(&mut spelled);
                    }
                    Some(_) => {}
                    None => targets.push(FoundEntry {
                        id: candidate.id,
                        reading: candidate.reading,
                        spelled,
                    }),
                }
            }
        }
    }
    if targets.len() > 128 {
        return Err("Too many lexical alternatives".into());
    }
    Ok(targets)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictionaryEntry {
    target_id: String,
    headword: String,
    variants: Vec<DictionaryVariant>,
    senses: Vec<DictionarySense>,
    /// Rare, outdated, irregular and search-only forms.
    #[serde(default)]
    rare: Vec<String>,
}
#[derive(Deserialize)]
struct DictionaryVariant {
    written: String,
    reading: String,
}
#[derive(Deserialize)]
struct DictionarySense {
    pos: Vec<String>,
    /// Only these written forms have this meaning. Empty: all of them.
    #[serde(default)]
    forms: Vec<String>,
    #[serde(default)]
    readings: Vec<String>,
    glosses: Vec<String>,
    /// This meaning is usually written in kana.
    #[serde(default)]
    kana: bool,
    #[serde(default)]
    usage: Vec<String>,
    #[serde(default)]
    notes: Vec<String>,
    /// Language and word it was borrowed from. The word may be empty.
    #[serde(default)]
    origin: Vec<(String, String)>,
}

fn inspect_entry(
    target: &str,
    value: Value,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Value, BTreeSet<u32>), String> {
    let entry = validate_entry(target, value)?;
    let (presentation, levels) = if target == SOURCE_METADATA_TARGET {
        (None, BTreeSet::new())
    } else {
        presentation::entry(&entry.headword, &entry.variants, lookup)?
    };
    let readings = entry
        .variants
        .iter()
        .filter(|variant| variant.written == entry.headword)
        .map(|variant| variant.reading.as_str())
        .collect::<BTreeSet<_>>();
    let reading =
        (!readings.is_empty()).then(|| readings.into_iter().collect::<Vec<_>>().join(" / "));
    let summary = entry.senses[0]
        .glosses
        .iter()
        .take(3)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("; ");
    // Preserve the complete target.inspect.v1 field for existing consumers.
    // The short nearby meaning is an additive field, not lost dictionary data.
    let definition = entry
        .senses
        .iter()
        .map(|sense| {
            let restrictions = sense
                .forms
                .iter()
                .chain(&sense.readings)
                .map(String::as_str)
                .collect::<Vec<_>>();
            let glosses = sense.glosses.join("; ");
            if restrictions.is_empty() {
                glosses
            } else {
                format!("[{}] {glosses}", restrictions.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut parts = Vec::new();
    let senses = entry
        .senses
        .into_iter()
        .map(|sense| {
            for part in &sense.pos {
                if !parts.contains(part) {
                    parts.push(part.clone());
                }
            }
            // JMdict owns these labels. Keep the full taxonomy while presenting its
            // short English heading; no shared UI knows Japanese POS conventions.
            let heading = sense
                .pos
                .iter()
                .map(|part| {
                    part.split_once(" (")
                        .map_or(part.as_str(), |(label, _)| label)
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut notes = Vec::new();
            if !sense.forms.is_empty() {
                notes.push(format!("Written forms: {}", sense.forms.join(", ")));
            }
            if !sense.readings.is_empty() {
                notes.push(format!("Readings: {}", sense.readings.join(", ")));
            }
            if sense.kana {
                notes.push("Usually written in kana".to_owned());
            }
            notes.extend(sense.usage);
            notes.extend(sense.notes);
            let origins = sense.origin.iter().filter(|(_, word)| !word.is_empty());
            notes.extend(origins.map(|(language, word)| format!("From {word} ({language})")));
            json!({"heading":heading,"labels":sense.pos,"definitions":sense.glosses,"notes":notes})
        })
        .collect::<Vec<_>>();
    let supported = dictionary_capabilities(target);
    Ok((
        json!({
            "targetId":entry.target_id,"headword":entry.headword,"reading":reading,"presentation":presentation,
            "partOfSpeech":if target == SOURCE_METADATA_TARGET { String::new() } else { parts.join("; ") },
            "definition":definition,"summary":summary,"senses":senses,
            "attribution":ATTRIBUTION,"capabilities":supported
        }),
        levels,
    ))
}

fn validate_entry(target: &str, value: Value) -> Result<DictionaryEntry, String> {
    let entry: DictionaryEntry = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if entry.target_id != target
        || entry.senses.is_empty()
        || entry.senses.iter().any(|sense| sense.glosses.is_empty())
    {
        return Err("JMdict entry identity or senses are invalid".into());
    }
    Ok(entry)
}

fn level_scales() -> Value {
    json!([{"id":format!("{PACKAGE}:jlpt-vocabulary"),"label":"JLPT vocabulary","attribution":"Reference JLPT vocabulary list, 1788f9c7; not an official syllabus"}])
}

/// v2's coloured prosody: the melody colour blended with the part-of-speech colour, faded 82%
/// toward plain text once the learner has shown the word, kept at 40% ink.
fn text_coloring() -> Value {
    json!({"layers":[{"property":"contour","weight":1.0},
        {"property":format!("property:{PACKAGE}:part-of-speech"),"weight":0.5}],"knownFade":0.82,"ink":0.4})
}

/// Looks every record up once during a call.
fn remembering() -> impl Fn(&str) -> Result<Option<Rc<Value>>, String> {
    let cache = RefCell::new(BTreeMap::<String, Option<Rc<Value>>>::new());
    move |key: &str| {
        if let Some(value) = cache.borrow().get(key) {
            return Ok(value.clone());
        }
        let value = read_record(key)?.map(Rc::new);
        if cache.borrow().len() < 128 {
            cache.borrow_mut().insert(key.into(), value.clone());
        }
        Ok(value)
    }
}

fn analyze(text: &str) -> Result<Vec<Token>, String> {
    ENGINE.with(|owner| {
        let mut owner = owner.borrow_mut();
        let engine = owner.as_mut().ok_or("Japanese engine not initialized")?;
        engine.analyze(text).map_err(|error| error.to_string())
    })
}

fn handle(call: Call) -> Result<Value, String> {
    if calls::NAMES.contains(&call.capability.as_str()) {
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            mlearn_language_sdk::resource_keys("lexicon.sqlite", prefix, after, limit)
        };
        let (mut analyze, lookup) = (analyze, remembering());
        return calls::handle(&call.capability, call.input, &mut analyze, &lookup, &keys);
    }
    match call.capability.as_str() {
        "image.ocr.profile.v1" => Ok(ocr::profile()),
        "image.ocr.geometry.v1" => ocr::geometry(call.input),
        "image.ocr.recognition.v1" => ocr::recognition(call.input),
        "image.ocr.postprocess.v1" => ocr::postprocess(call.input),
        "language.describe.v1" => Ok(
            json!({"language":"ja","label":"Japanese","capabilities":capabilities(),"annotationCapability":format!("{PACKAGE}:meaning"),"attribution":format!("{ATTRIBUTION}\n{}\n{}", characters::ATTRIBUTION, characters::COMPONENT_ATTRIBUTION),
                "levelScales":level_scales(),"textColoring":text_coloring(),
                "catalog":catalog::description()}),
        ),
        "target.inspect.v1" => {
            let target = call
                .input
                .get("targetId")
                .and_then(Value::as_str)
                .ok_or("Expected targetId")?;
            if target.starts_with("kanjidic:") {
                return characters::inspect(target, &read_record);
            }
            let seq = target
                .strip_prefix("jmdict:")
                .filter(|s| !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()))
                .ok_or("Unknown Japanese target identity")?;
            let entry = read_record(&format!("entry/{seq}"))?.ok_or("JMdict entry not found")?;
            inspect_entry(target, entry, &|key| {
                read_record(key).map(|value| value.map(Rc::new))
            })
            .map(|(entry, _)| entry)
        }
        _ => Err("Unsupported Japanese capability".into()),
    }
}
mlearn_language_sdk::export_plugin!(handle, initialize);

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates(
        token: &Token,
        lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    ) -> Result<Vec<String>, String> {
        Ok(found_entries(token, lookup)?
            .into_iter()
            .map(|found| found.id)
            .collect())
    }

    #[test]
    fn canonical_package_metadata_does_not_require_legacy_source_structures() {
        let metadata = json!({
            "schema":"org.mlearn.japanese.lexicon","schemaVersion":5,"valueCodec":"zlib-json-v1",
            "linguisticSchema":{"id":"org.mlearn.japanese.linguistic","version":1},
            "characterSchema":{"id":"org.mlearn.japanese.characters","version":1,"characters":0}
        });
        assert!(validate_lexicon_metadata(&metadata).is_ok());
        let mut incompatible = metadata.clone();
        incompatible["linguisticSchema"]["version"] = json!(2);
        assert!(validate_lexicon_metadata(&incompatible).is_err());
        let mut incompatible = metadata.clone();
        incompatible["characterSchema"]["version"] = json!(2);
        assert!(validate_lexicon_metadata(&incompatible).is_err());
        let mut incompatible = metadata.clone();
        incompatible["characterSchema"]["characters"] = json!(-1);
        assert!(validate_lexicon_metadata(&incompatible).is_err());
        let mut incompatible = metadata;
        incompatible["schema"] = json!("other.package.lexicon");
        assert!(validate_lexicon_metadata(&incompatible).is_err());
    }
    #[test]
    fn publisher_creation_metadata_is_browsable_without_lexical_learning_capabilities() {
        // Given the publisher's source-metadata identity, not a learner vocabulary item.
        let target = "jmdict:9999999";
        let source = json!({
            "targetId":target,"headword":"ＪＭｄｉｃｔ",
            "variants":[{"written":"ＪＭｄｉｃｔ","reading":"ジェイエムディクト"}],
            "senses":[{"pos":["unclassified"],"forms":[],"readings":[],
                "glosses":["Dictionary creation metadata"]}]
        });

        // When the existing Inspector projects its actual source entry.
        let (entry, levels) = inspect_entry(target, source, &|_| Ok(None)).unwrap();

        // Then metadata is retained without manufacturing lexical knowledge or levels.
        assert_eq!(entry["targetId"], target);
        assert_eq!(entry["capabilities"], json!([]));
        assert_eq!(entry["presentation"], Value::Null);
        assert_eq!(entry["partOfSpeech"], "");
        assert!(levels.is_empty());
        assert!(!entry["definition"].as_str().unwrap().is_empty());
    }

    #[test]
    fn lexical_codec_round_trips_and_rejects_corruption_or_expansion_overflow() {
        let record = json!({"meaning":["one; complete gloss"],"reading":"ご",
            "org.example:future":{"schemaVersion":7,"data":{"opaque":["unfamiliar",{"relation":"A→B"}]}}});
        let compressed =
            miniz_oxide::deflate::compress_to_vec_zlib(record.to_string().as_bytes(), 9);
        assert_eq!(decode_record(&compressed).unwrap(), record);
        assert!(decode_record(b"not a zlib value").is_err());
        let valid_but_oversized = json!("x".repeat(65536)).to_string();
        let compressed =
            miniz_oxide::deflate::compress_to_vec_zlib(valid_but_oversized.as_bytes(), 9);
        assert!(decode_record(&compressed).is_err());
    }
    #[test]
    fn native_calls_do_not_fake_host_resources() {
        assert!(initialize().is_err());
        assert_eq!(
            handle(Call {
                capability: "language.describe.v1".into(),
                input: Value::Null
            })
            .unwrap()["language"],
            "ja"
        );
    }
    #[test]
    fn dictionary_projection_preserves_gloss_boundaries_and_restrictions() {
        let source = json!({
            "targetId":"jmdict:1","headword":"語","variants":[{"written":"語","reading":"ご"}],
            "senses":[
                {"pos":["noun (common) (futsuumeishi)"],"forms":["語"],"readings":[],
                 "glosses":["a gloss; including punctuation","another gloss"]},
                {"pos":["expression"],"forms":[],"readings":["ご"],
                 "glosses":["a separate sense"]}
            ]
        });
        let (entry, levels) = inspect_entry("jmdict:1", source.clone(), &|_| Ok(None)).unwrap();
        assert!(levels.is_empty());
        assert_eq!(
            entry["senses"][0]["definitions"],
            source["senses"][0]["glosses"]
        );
        assert_eq!(
            entry["senses"][1]["definitions"],
            source["senses"][1]["glosses"]
        );
        assert!(
            entry["definition"]
                .as_str()
                .unwrap()
                .contains("a separate sense"),
            "ABI-v1 consumers must still receive the complete definition"
        );
        assert!(!entry["summary"]
            .as_str()
            .unwrap()
            .contains("a separate sense"));
        assert_eq!(entry["senses"][0]["labels"], source["senses"][0]["pos"]);
        assert_eq!(entry["senses"][0]["heading"], "noun");
        assert!(!entry["senses"][0]["notes"].as_array().unwrap().is_empty());
        assert!(!entry["senses"][1]["notes"].as_array().unwrap().is_empty());
        assert!(inspect_entry("jmdict:2", source, &|_| Ok(None)).is_err());
    }
    fn token() -> Token {
        Token {
            start: 0,
            end: 6,
            surface: "生物".into(),
            display_text: None,
            lemma: "生物".into(),
            normalized: "生物".into(),
            reading: "セイブツ".into(),
            pos: vec!["名詞".into()],
            oov: false,
        }
    }
    #[test]
    fn reading_and_pos_restrict_candidates_without_collapsing_entries() {
        let lookup = |_: &str| {
            Ok(Some(Rc::new(json!([
                {"id":"jmdict:1","reading":"せいぶつ","classes":["名詞"]},
                {"id":"jmdict:2","reading":"せいぶつ","classes":["名詞"]},
                {"id":"jmdict:3","reading":"なまもの","classes":["名詞"]},
                {"id":"jmdict:4","reading":"せいぶつ","classes":["動詞"]}
            ]))))
        };
        assert_eq!(
            candidates(&token(), &lookup).unwrap(),
            ["jmdict:1", "jmdict:2"]
        );
        let mut oov = token();
        oov.oov = true;
        assert!(candidates(&oov, &lookup).unwrap().is_empty());
    }
    #[test]
    fn keiyoushi_excludes_same_reading_taru_homographs() {
        let adjective = Token {
            surface: "いい".into(),
            display_text: None,
            lemma: "いい".into(),
            normalized: "良い".into(),
            reading: "イイ".into(),
            pos: vec!["形容詞".into(), "非自立可能".into()],
            ..token()
        };
        let lookup = |_: &str| {
            Ok(Some(Rc::new(json!([
                {"id":"jmdict:2571360","reading":"いい",
                 "classes":["副詞"]},
                {"id":"jmdict:2820690","reading":"いい",
                 "classes":["形容詞"]}
            ]))))
        };
        assert_eq!(candidates(&adjective, &lookup).unwrap(), ["jmdict:2820690"]);
    }
    #[test]
    fn normalized_spelling_precedes_homographs_without_losing_alternatives() {
        let negative = Token {
            surface: "ない".into(),
            display_text: None,
            lemma: "ない".into(),
            normalized: "無い".into(),
            reading: "ナイ".into(),
            pos: vec!["形容詞".into(), "非自立可能".into()],
            ..token()
        };
        let lookup = |key: &str| {
            Ok(Some(Rc::new(match key {
                "form/無い" => json!([
                    {"id":"jmdict:1529520","reading":"ない",
                     "classes":["形容詞"]}
                ]),
                "form/ない" => json!([
                    {"id":"jmdict:1518450","reading":"ない","classes":["形容詞"]},
                    {"id":"jmdict:1529520","reading":"ない",
                     "classes":["形容詞"]}
                ]),
                _ => panic!("Unexpected form lookup: {key}"),
            })))
        };
        assert_eq!(
            candidates(&negative, &lookup).unwrap(),
            ["jmdict:1529520", "jmdict:1518450"]
        );
    }
}
