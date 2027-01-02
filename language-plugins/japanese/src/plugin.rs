use crate::{JapaneseEngine, Token, DICTIONARY_BYTES};
use mlearn_core::{LinguisticPresentation, Meaning};
use mlearn_language_sdk::{
    output,
    packs::{PackFiles, Packs, Slot},
    serde_json::{self, json, Value},
    Call, CallError, Output,
};
use meanings::{Meanings, Said};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::OnceLock,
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
#[path = "meanings.rs"]
mod meanings;
#[path = "notes.rs"]
mod notes;
#[path = "ocr.rs"]
mod ocr;
#[path = "outcome.rs"]
mod outcome;
#[path = "parts.rs"]
mod parts;
#[path = "presentation.rs"]
mod presentation;
#[path = "read.rs"]
mod read;
#[path = "typed.rs"]
mod typed;

thread_local! {
    static ENGINE: RefCell<Option<JapaneseEngine>> = const { RefCell::new(None) };
}
const PACKAGE: &str = "org.mlearn.japanese";
// The pinned publisher's creation-date record is source information, not vocabulary.
const SOURCE_METADATA_TARGET: &str = "jmdict:9999999";
const ATTRIBUTION: &str = concat!(
    "JMdict (2026-10-17), James William Breen / EDRDG, CC-BY-SA-4.0. https://www.edrdg.org/edrdg/licence.html\n",
    "Pitch: Uros Ozvatic / Kanjium, repackaged by toasted-nutbread; CC-BY-SA-4.0. https://github.com/mifunetoshiro/kanjium ; https://creativecommons.org/licenses/by-sa/4.0/\n",
    "Word counts: four years of the Mainichi Shimbun, counted by Alexandre Girardi; public domain. https://github.com/stephenmk/wordfreq\n",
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
    validate_lexicon_metadata(&parse(&metadata)?)?;
    packs();
    ENGINE.with(|owner| *owner.borrow_mut() = Some(engine));
    Ok(())
}
fn validate_lexicon_metadata(metadata: &Value) -> Result<(), String> {
    if metadata["schema"] != "org.mlearn.japanese.lexicon"
        || metadata["schemaVersion"] != 6
        || metadata["valueCodec"] != "json-or-zlib-v1"
        || metadata["linguisticSchema"]["id"] != "org.mlearn.japanese.linguistic"
        || metadata["linguisticSchema"]["version"] != 1
    {
        return Err("JMdict data is incompatible with this package".into());
    }
    characters::count(metadata).map(|_| ())
}
/// The text of a record. Only long records are packed. Packed data starts with an x, and no JSON value
/// does.
fn unpack(bytes: Vec<u8>) -> Result<String, String> {
    let bytes = if bytes.first() == Some(&b'x') {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes, 65536)
            .map_err(|e| format!("Invalid compressed lexical record: {e:?}"))?
    } else {
        bytes
    };
    String::from_utf8(bytes).map_err(|e| e.to_string())
}
/// What was chosen when the guest started. It lives as long as its files do.
static PACKS: OnceLock<Packs> = OnceLock::new();

struct Host;

impl PackFiles for Host {
    fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String> {
        mlearn_language_sdk::resource_get(slot.name(), key)
    }
}

fn packs() -> &'static Packs {
    PACKS.get_or_init(|| meanings::open(&Host))
}

fn read_record(key: &str) -> Result<Option<String>, String> {
    let record = mlearn_language_sdk::resource_get("lexicon.sqlite", key)?;
    record.map(unpack).transpose()
}
fn parse(record: &str) -> Result<Value, String> {
    serde_json::from_str(record).map_err(|e| e.to_string())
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
    /// The dictionary has the spelling of the text.
    has_form: bool,
    /// The classes of the text analyzer it can be.
    classes: Vec<String>,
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
                let has_form = form == token.lemma;
                match targets.iter_mut().find(|found| found.id == candidate.id) {
                    Some(found) => {
                        found.has_form |= has_form;
                        if found.reading == candidate.reading {
                            found.spelled.append(&mut spelled);
                        }
                    }
                    None => targets.push(FoundEntry {
                        id: candidate.id,
                        reading: candidate.reading,
                        spelled,
                        has_form,
                        classes: candidate.classes,
                    }),
                }
            }
        }
    }
    if targets.len() > 128 {
        return Err("Too many lexical alternatives".into());
    }
    // The analyzer also tells apart particles that are written the same: て in 食べて joins, and is not
    // the て that quotes somebody.
    let kind = token.pos.get(1);
    targets.sort_by_key(|found| !kind.is_some_and(|kind| found.classes.contains(kind)));
    Ok(targets)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictionaryEntry {
    /// The prepared dictionary calls it so.
    #[serde(rename = "targetId")]
    item_id: String,
    headword: String,
    variants: Vec<DictionaryVariant>,
    senses: Vec<DictionarySense>,
    /// Rare, outdated, irregular and search-only forms.
    #[serde(default)]
    rare: Vec<String>,
    /// How often it is met in a newspaper, in times per million words. Missing: it could not be told
    /// from other entries, or was not there. That does not mean that it is rare.
    #[serde(default)]
    per_million: Option<f64>,
}
#[derive(Deserialize)]
struct DictionaryVariant {
    written: String,
    reading: String,
}
#[derive(Clone, Default, Deserialize)]
struct DictionarySense {
    /// What this meaning is called for ever. It stays when its glosses are corrected.
    name: String,
    pos: Vec<String>,
    /// Only these written forms have this meaning. Empty: all of them.
    #[serde(default)]
    forms: Vec<String>,
    #[serde(default)]
    readings: Vec<String>,
    /// In kanji it is written like this and never with the other spellings.
    #[serde(default)]
    only: Option<String>,
    /// This meaning is usually written in kana.
    #[serde(default)]
    kana: bool,
    #[serde(default)]
    usage: Vec<String>,
    /// Language and word it was borrowed from. The word may be empty.
    #[serde(default)]
    origin: Vec<(String, String)>,
}

/// How an entry is called: by the form that was met, or as it usually is.
struct Title {
    form: String,
    usual: String,
    /// The class the word had in the text, if the text says so.
    class: Option<&'static str>,
    /// The sounds that were met.
    sounds: BTreeSet<String>,
}

/// What an item shows besides its links.
struct Page {
    headword: String,
    label: String,
    senses: Vec<Meaning>,
    presentation: Option<LinguisticPresentation>,
}

fn page(
    entry: DictionaryEntry,
    said: Vec<Said>,
    title: Title,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    meanings: &Meanings<'_>,
) -> Result<(Page, BTreeSet<u32>), String> {
    let about_the_file = entry.item_id == SOURCE_METADATA_TARGET;
    let (presentation, levels) = if about_the_file {
        (None, BTreeSet::new())
    } else {
        presentation::entry(&title, &entry, lookup)?
    };
    let label = meanings.parts(entry.senses.iter().flat_map(|sense| &sense.pos)).join("; ");
    let owner = entry.item_id.trim_start_matches("jmdict:");
    let senses = said
        .into_iter()
        .map(|said| {
            let dot = said.dot(owner)?;
            let sense = said.sense;
            let mut labels = meanings.parts(&sense.pos);
            let heading = said.group.unwrap_or_else(|| labels.join(", "));
            labels.extend(said.labels);
            if sense.kana {
                labels.push(meanings.say("usage.kana", presentation::KANA));
            }
            let mut notes = Vec::new();
            if !sense.forms.is_empty() {
                notes.push(meanings.fill("note.forms", &[&sense.forms.join(", ")]));
            }
            if !sense.readings.is_empty() {
                notes.push(meanings.fill("note.readings", &[&sense.readings.join(", ")]));
            }
            notes.extend(sense.usage.iter().map(|phrase| meanings.usage(phrase)));
            notes.extend(said.notes);
            let origins = sense.origin.iter().filter(|(_, word)| !word.is_empty());
            notes.extend(origins.map(|(language, word)| meanings.fill("note.from", &[word, language])));
            Ok(Meaning {
                dot,
                heading,
                labels,
                texts: said.texts,
                examples: said.examples,
                notes,
                language: said.language,
                from: said.from,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let presentation = presentation.map(serde_json::from_value).transpose();
    let page = Page {
        headword: title.form,
        label: if about_the_file { String::new() } else { label },
        senses,
        presentation: presentation.map_err(|error| error.to_string())?,
    };
    Ok((page, levels))
}

fn validate_entry(target: &str, value: &Value) -> Result<DictionaryEntry, String> {
    let entry = DictionaryEntry::deserialize(value).map_err(|e| e.to_string())?;
    if entry.item_id != target || entry.senses.is_empty() {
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

/// Reads everything once during a call.
fn remembering<T>(
    read: impl Fn(&str) -> Result<Option<T>, String>,
) -> impl Fn(&str) -> Result<Option<Rc<T>>, String> {
    let cache = RefCell::new(BTreeMap::<String, Option<Rc<T>>>::new());
    move |key: &str| {
        if let Some(value) = cache.borrow().get(key) {
            return Ok(value.clone());
        }
        let value = read(key)?.map(Rc::new);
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

fn has_word(surface: &str, classes: &[&str]) -> Result<bool, String> {
    ENGINE.with(|owner| {
        let owner = owner.borrow();
        let engine = owner.as_ref().ok_or("Japanese engine not initialized")?;
        let found = engine.has_word(surface, classes);
        found.map_err(|error| error.to_string())
    })
}

fn handle(call: Call) -> Result<Output, CallError> {
    if calls::NAMES.contains(&call.capability.as_str()) {
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            mlearn_language_sdk::resource_keys("lexicon.sqlite", prefix, after, limit)
        };
        let mut analyze = analyze;
        let lookup = remembering(|key| {
            let record = read_record(key)?;
            record.map(|record| parse(&record)).transpose()
        });
        return calls::handle(
            &call.capability,
            call.input,
            &mut analyze,
            &has_word,
            &lookup,
            &Meanings::new(packs(), &Host),
            &keys,
        );
    }
    let answer = match call.capability.as_str() {
        "image.ocr.profile.v1" => Ok(ocr::profile()),
        "image.ocr.geometry.v1" => ocr::geometry(call.input),
        "image.ocr.recognition.v1" => ocr::recognition(call.input),
        "image.ocr.postprocess.v1" => ocr::postprocess(call.input),
        _ => Err("Unsupported Japanese capability".into()),
    }?;
    Ok(output(&answer)?)
}
mlearn_language_sdk::export_plugin!(handle, initialize);

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_core::history::Dot;

    fn candidates(
        token: &Token,
        lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    ) -> Result<Vec<String>, String> {
        Ok(found_entries(token, lookup)?
            .into_iter()
            .map(|found| found.id)
            .collect())
    }

    /// What the English pack says about this entry.
    fn said(source: Value) -> Vec<Said> {
        let target = source["targetId"].as_str().unwrap();
        let (item, entry) = (Dot::parse(target).unwrap(), validate_entry(target, &source).unwrap());
        let meanings = meanings::fixture::english(move |_| Ok(Some(Rc::new(source.clone()))));
        meanings.find(&item, &entry.senses).unwrap().said
    }

    fn title(form: &str) -> Title {
        Title {
            form: form.into(),
            usual: form.into(),
            class: None,
            sounds: BTreeSet::new(),
        }
    }

    #[test]
    fn canonical_package_metadata_does_not_require_legacy_source_structures() {
        let metadata = json!({
            "schema":"org.mlearn.japanese.lexicon","schemaVersion":6,"valueCodec":"json-or-zlib-v1",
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
    fn publisher_creation_metadata_is_browsable_without_lexical_learning_abilities() {
        // Given the publisher's source-metadata identity, not a learner vocabulary item.
        let target = "jmdict:9999999";
        let source = json!({
            "targetId":target,"headword":"ＪＭｄｉｃｔ",
            "variants":[{"written":"ＪＭｄｉｃｔ","reading":"ジェイエムディクト"}],
            "senses":[{"name":"only","pos":["unclassified"],"forms":[],"readings":[],
                "glosses":["Dictionary creation metadata"]}]
        });

        // When the existing Inspector projects its actual source entry.
        let entry = validate_entry(target, &source).unwrap();
        let (page, levels) = page(entry, said(source), title("ＪＭｄｉｃｔ"), &|_| Ok(None), &meanings::fixture::none()).unwrap();

        // Then metadata is retained without manufacturing lexical knowledge or levels.
        assert_eq!(page.presentation, None);
        assert_eq!(page.label, "");
        assert!(levels.is_empty());
        assert_eq!(page.senses[0].texts, ["Dictionary creation metadata"]);
    }

    #[test]
    fn lexical_codec_round_trips_and_rejects_corruption_or_expansion_overflow() {
        let record = json!({"meaning":["one; complete gloss"],"reading":"ご",
            "org.example:future":{"schemaVersion":7,"data":{"opaque":["unfamiliar",{"relation":"A→B"}]}}});
        let decode_record = |bytes: &[u8]| parse(&unpack(bytes.to_vec())?);
        let compressed =
            miniz_oxide::deflate::compress_to_vec_zlib(record.to_string().as_bytes(), 9);
        assert_eq!(decode_record(&compressed).unwrap(), record);
        assert_eq!(
            decode_record(record.to_string().as_bytes()).unwrap(),
            record
        );
        assert!(decode_record(b"x not packed").is_err());
        assert!(decode_record(b"not a zlib value").is_err());
        let valid_but_oversized = json!("x".repeat(65536)).to_string();
        let compressed =
            miniz_oxide::deflate::compress_to_vec_zlib(valid_but_oversized.as_bytes(), 9);
        assert!(decode_record(&compressed).is_err());
    }
    #[test]
    fn native_calls_do_not_fake_host_resources() {
        assert!(initialize().is_err());
        assert!(handle(Call {
            capability: "describe".into(),
            input: json!({})
        })
        .is_ok());
    }
    #[test]
    fn dictionary_projection_preserves_gloss_boundaries_and_restrictions() {
        let source = json!({
            "targetId":"jmdict:1","headword":"語","variants":[{"written":"語","reading":"ご"}],
            "senses":[
                {"name":"one","pos":["noun (common) (futsuumeishi)"],"forms":["語"],"readings":[],
                 "glosses":["a gloss; including punctuation","another gloss"]},
                {"name":"two","pos":["expression"],"forms":[],"readings":["ご"],
                 "glosses":["a separate sense"]}
            ]
        });
        let entry = validate_entry("jmdict:1", &source).unwrap();
        let said = said(source.clone());
        let (page, levels) = page(entry, said, title("語"), &|_| Ok(None), &meanings::fixture::none()).unwrap();
        assert!(levels.is_empty());
        assert_eq!(
            page.senses[0].texts,
            ["a gloss; including punctuation", "another gloss"]
        );
        assert_eq!(page.senses[1].texts, ["a separate sense"]);
        assert_eq!(page.senses[0].labels, ["noun"]);
        assert_eq!(page.senses[0].heading, "noun");
        assert_eq!(page.senses[0].notes, ["Written forms: 語"]);
        assert_eq!(page.senses[1].notes, ["Readings: ご"]);
        assert!(validate_entry("jmdict:2", &source).is_err());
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
    fn a_joining_particle_is_not_the_one_that_quotes() {
        let joining = Token {
            surface: "て".into(),
            lemma: "て".into(),
            normalized: "て".into(),
            reading: "テ".into(),
            pos: vec!["助詞".into(), "接続助詞".into()],
            ..token()
        };
        let lookup = |_: &str| {
            Ok(Some(Rc::new(json!([
                {"id":"jmdict:2086960","reading":"て","classes":["助詞"]},
                {"id":"jmdict:2654270","reading":"て","classes":["助詞","接続詞","接続助詞"]}
            ]))))
        };
        assert_eq!(
            candidates(&joining, &lookup).unwrap(),
            ["jmdict:2654270", "jmdict:2086960"]
        );
        let quoting = Token {
            pos: vec!["助詞".into(), "副助詞".into()],
            ..joining
        };
        assert_eq!(
            candidates(&quoting, &lookup).unwrap(),
            ["jmdict:2086960", "jmdict:2654270"]
        );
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
