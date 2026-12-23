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
#[path = "graph.rs"]
mod graph;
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
#[path = "review.rs"]
mod review;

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
        || metadata["schemaVersion"] != 4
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
    pos: Vec<String>,
}

fn compatible(pos: &[String], lexical: &[String]) -> bool {
    let Some(category) = pos.first().map(String::as_str) else {
        return false;
    };
    lexical.iter().any(|p| match category {
        "名詞" => p.contains("noun") || p.contains("numeric") || p.contains("counter"),
        "代名詞" => p.contains("pronoun"),
        "動詞" => p.contains("verb") && !p.contains("auxiliary"),
        // JMdict's taru and na categories also contain "adjective", but are not
        // Sudachi keiyoushi. Keep auxiliary adjectives without admitting them.
        "形容詞" => p.starts_with("adjective (keiyoushi)") || p == "auxiliary adjective",
        "形状詞" => p.contains("na-adjective") || p.contains("adjectival nouns"),
        "副詞" => p.contains("adverb"),
        "助詞" => p.contains("particle"),
        "助動詞" => p.contains("auxiliary"),
        // JMdict files some adnominals (同じ) as nouns acting prenominally.
        "連体詞" => p.contains("pre-noun adjectival") || p.contains("acting prenominally"),
        "接続詞" => p.contains("conjunction"),
        "感動詞" => p.contains("interjection"),
        "接頭辞" => p.contains("prefix"),
        "接尾辞" => p.contains("suffix") || p.contains("counter"),
        _ => false,
    })
}
fn candidates(
    token: &Token,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<String>, String> {
    Ok(found_entries(token, lookup)?
        .into_iter()
        .map(|(id, _)| id)
        .collect())
}

/// The entries a word can be, each with the reading it was found under.
fn found_entries(
    token: &Token,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<(String, String)>, String> {
    if token.oov {
        return Ok(vec![]);
    }
    let mut targets: Vec<(String, String)> = Vec::new();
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
                if reading_matches
                    && compatible(&token.pos, &candidate.pos)
                    && !targets.iter().any(|(id, _)| *id == candidate.id)
                {
                    targets.push((candidate.id, candidate.reading));
                }
            }
        }
    }
    if targets.len() > 128 {
        return Err("Too many lexical alternatives".into());
    }
    Ok(targets)
}

fn project(
    text: &str,
    tokens: Vec<Token>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<Value>, String> {
    let mut result = Vec::new();
    let mut cursor = 0;
    for token in tokens {
        // Sudachi's one-to-many normalization can emit zero-width expansions.
        // M01 exposes only positive top-level source spans. Do not attach the
        // expansion's lexical identity to unrelated original bytes.
        if token.start == token.end {
            continue;
        }
        if token.start < cursor || text.get(token.start..token.end) != Some(token.surface.as_str())
        {
            return Err("Analyzer returned invalid original source coordinates".into());
        }
        if token.start > cursor {
            result.push(json!({"start":cursor,"end":token.start,"text":&text[cursor..token.start],"targets":[]}));
        }
        let targets = candidates(&token, lookup)?;
        let presentation = presentation::token(&token, &targets, lookup)?;
        let mut value =
            json!({"start":token.start,"end":token.end,"text":token.surface,"targets":targets});
        if let Some(clean) = token.display_text {
            value["displayText"] = json!(clean);
        }
        value["nearbyMeaning"] = json!(
            !token.oov
                && matches!(
                    token.pos.first().map(String::as_str).unwrap_or(""),
                    "名詞" | "動詞" | "形容詞" | "形状詞" | "形容動詞" | "副詞"
                )
        );
        if let Some(presentation) = presentation {
            value["presentation"] = presentation;
        }
        result.push(value);
        cursor = token.end;
    }
    if cursor < text.len() {
        result.push(json!({"start":cursor,"end":text.len(),"text":&text[cursor..],"targets":[]}));
    }
    Ok(result)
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
    let canonical = review::canonical_capabilities(
        target,
        &entry.headword,
        reading.as_deref().unwrap_or(""),
        &definition,
        &supported,
    );
    Ok((
        json!({
            "targetId":entry.target_id,"headword":entry.headword,"reading":reading,"presentation":presentation,
            "partOfSpeech":if target == SOURCE_METADATA_TARGET { String::new() } else { parts.join("; ") },
            "definition":definition,"summary":summary,"senses":senses,
            "attribution":ATTRIBUTION,"capabilities":supported,
            "canonicalPracticeCapabilities":canonical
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
        "learning.probes.v1" => review::generate(call.input, &read_record),
        "learning.probes.v2" => review::generate_tasks(call.input, &read_record),
        "learning.validate.v1" => review::validate_task(call.input, &read_record),
        "language.describe.v1" => Ok(
            json!({"language":"ja","label":"Japanese","capabilities":capabilities(),"annotationCapability":format!("{PACKAGE}:meaning"),"attribution":format!("{ATTRIBUTION}\n{}\n{}", characters::ATTRIBUTION, characters::COMPONENT_ATTRIBUTION),
                "levelScales":level_scales(),"textColoring":text_coloring(),
                "catalog":catalog::description()}),
        ),
        "collection.targets.v1" => serde_json::to_value(catalog::page(
            call.input,
            &read_record,
            &|prefix, after, limit| {
                mlearn_language_sdk::resource_keys("lexicon.sqlite", prefix, after, limit)
            },
        )?)
        .map_err(|error| error.to_string()),
        "text.analyze.v1" => {
            let texts = call
                .input
                .get("texts")
                .and_then(Value::as_array)
                .ok_or("Expected texts batch")?;
            if texts.len() > 16 {
                return Err("Analysis batch exceeds 16 spans".into());
            }
            let mut bytes = 0;
            let mut count = 0;
            let mut batch = Vec::new();
            let cache = RefCell::new(BTreeMap::<String, Option<Rc<Value>>>::new());
            let lookup = |key: &str| {
                if let Some(value) = cache.borrow().get(key) {
                    return Ok(value.clone());
                }
                let value = read_record(key)?.map(Rc::new);
                if cache.borrow().len() < 128 {
                    cache.borrow_mut().insert(key.into(), value.clone());
                }
                Ok(value)
            };
            ENGINE.with(|owner| {
                let mut owner = owner.borrow_mut();
                let engine = owner.as_mut().ok_or("Japanese engine not initialized")?;
                for value in texts {
                    let text = value.as_str().ok_or("Batch contains non-text input")?;
                    bytes += text.len();
                    if text.len() > 2048 || bytes > 8192 {
                        return Err("Analysis exceeds 2048 bytes per span / 8192 per batch".into());
                    }
                    let tokens = engine.analyze(text).map_err(|e| e.to_string())?;
                    count += tokens.len();
                    if count > 512 {
                        return Err("Analysis batch exceeds 512 morphemes".into());
                    }
                    batch.push(project(text, tokens, &lookup)?);
                }
                Ok(Value::Array(batch.into_iter().map(Value::Array).collect()))
            })
        }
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
        "graph.neighborhood.v1" => {
            serde_json::to_value(graph::neighborhood(call.input, &read_record)?)
                .map_err(|error| error.to_string())
        }
        _ => Err("Unsupported Japanese capability".into()),
    }
}
mlearn_language_sdk::export_plugin!(handle, initialize);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adnominal_tokens_match_nouns_acting_prenominally() {
        // Given Sudachi's adnominal class for 同じ in 同じ道 and JMdict's prenominal sense.
        let pos = ["連体詞".to_owned(), "*".to_owned()];
        let lexical = ["noun or verb acting prenominally".to_owned()];
        // Then the dictionary entry is admitted for the token; unrelated classes are not.
        assert!(compatible(&pos, &lexical));
        assert!(!compatible(&pos, &["adverb (fukushi)".to_owned()]));
    }
    #[test]
    fn canonical_package_metadata_does_not_require_legacy_source_structures() {
        let metadata = json!({
            "schema":"org.mlearn.japanese.lexicon","schemaVersion":4,"valueCodec":"zlib-json-v1",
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
                {"id":"jmdict:1","reading":"せいぶつ","pos":["noun (common) (futsuumeishi)"]},
                {"id":"jmdict:2","reading":"せいぶつ","pos":["noun (common) (futsuumeishi)"]},
                {"id":"jmdict:3","reading":"なまもの","pos":["noun (common) (futsuumeishi)"]},
                {"id":"jmdict:4","reading":"せいぶつ","pos":["Godan verb"]}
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
                 "pos":["'taru' adjective","adverb taking the 'to' particle"]},
                {"id":"jmdict:2820690","reading":"いい",
                 "pos":["adjective (keiyoushi) - yoi/ii class"]}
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
                     "pos":["adjective (keiyoushi)","auxiliary adjective"]}
                ]),
                "form/ない" => json!([
                    {"id":"jmdict:1518450","reading":"ない","pos":["adjective (keiyoushi)"]},
                    {"id":"jmdict:1529520","reading":"ない",
                     "pos":["adjective (keiyoushi)","auxiliary adjective"]}
                ]),
                _ => panic!("Unexpected form lookup: {key}"),
            })))
        };
        assert_eq!(
            candidates(&negative, &lookup).unwrap(),
            ["jmdict:1529520", "jmdict:1518450"]
        );
    }
    #[test]
    fn katakana_dictionary_reading_preserves_half_width_source_association() {
        let token = Token {
            start: 0,
            end: 12,
            surface: "ｶﾞｯﾂ".into(),
            display_text: None,
            lemma: "ガッツ".into(),
            normalized: "ガッツ".into(),
            reading: "ガッツ".into(),
            pos: vec![
                "名詞".into(),
                "普通名詞".into(),
                "一般".into(),
                "*".into(),
                "*".into(),
                "*".into(),
            ],
            oov: false,
        };
        let lookup = |key: &str| {
            if key.starts_with("linguistic/") {
                return Ok(None);
            }
            if key == "entry/1040280" {
                return Ok(None);
            }
            assert_eq!(key, "form/ガッツ");
            Ok(Some(Rc::new(json!([{
                "id":"jmdict:1040280", "reading":"ガッツ",
                "pos":["noun (common) (futsuumeishi)"]
            }]))))
        };
        let result = project("ｶﾞｯﾂ", vec![token], &lookup).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["start"], 0);
        assert_eq!(result[0]["end"], 12);
        assert_eq!(result[0]["text"], "ｶﾞｯﾂ");
        assert_eq!(result[0]["targets"], json!(["jmdict:1040280"]));
        assert_eq!(result[0]["presentation"]["readings"][0]["text"], "がっつ");
    }
    #[test]
    fn zero_width_expansion_has_no_fabricated_source_association() {
        let mut first = token();
        first.surface = "㍿".into();
        first.end = 3;
        let mut expansion = token();
        expansion.surface.clear();
        expansion.start = 3;
        expansion.end = 3;
        let result = project("㍿", vec![first, expansion], &|_| Ok(None)).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["text"], "㍿");
        assert_eq!(result[0]["end"], 3);
        assert_eq!(result[0]["targets"], json!([]));
    }
}
