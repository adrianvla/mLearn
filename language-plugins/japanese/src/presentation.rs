use super::{hiragana, parts, DictionaryEntry, FoundEntry, Title, PACKAGE};
use crate::Token;
use mlearn_core::InlineLevel;
use mlearn_language_sdk::serde_json::{self, json, Value};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The label of a meaning that is usually written in kana. The entry has a property with the same
/// label, and that one has the colour.
pub(super) const KANA: &str = "kana";
const DICTIONARY_SOURCE: &str = "JMdict / EDRDG; CC-BY-SA-4.0";
const READING_SOURCE: &str = "SudachiDict Small 20260116; Apache-2.0";
const PITCH_SOURCE: &str = "Uros Ozvatic / Kanjium; CC-BY-SA-4.0";
pub(super) const LEVEL_SOURCE: &str =
    "Reference JLPT vocabulary list, 1788f9c7; not an official syllabus";

pub(super) fn vocabulary_level(level: u32) -> InlineLevel {
    InlineLevel {
        scale_id: format!("{PACKAGE}:jlpt-vocabulary"),
        level: format!("N{level}"),
        label: format!("JLPT N{level}"),
        rank: level,
        attribution: LEVEL_SOURCE.into(),
    }
}

// Package-owned linguistic.v1 records. Compact wire keys are defined here,
// independently of the source-bank structures understood only by conversion.
#[derive(Deserialize, Serialize)]
struct Accent {
    #[serde(rename = "drop")]
    drop_after_mora: u32,
    #[serde(rename = "pos")]
    part_of_speech: Vec<String>,
}
#[derive(Default, Deserialize, Serialize)]
struct Supplemental {
    #[serde(rename = "accent")]
    pronunciations: Vec<Accent>,
    #[serde(rename = "jlpt")]
    vocabulary_levels: Vec<u32>,
}
fn key(written: &str, reading: &str) -> String {
    format!(
        "linguistic/{}:{written}{}",
        written.len(),
        hiragana(reading)
    )
}

fn morae(reading: &str) -> Vec<String> {
    let mut units: Vec<String> = Vec::new();
    for character in reading.chars() {
        // Small vowels/glides and combining voicing marks extend a mora; small
        // tsu, syllabic n and the long-vowel mark each retain their own timing.
        if matches!(
            character,
            'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' | '\u{3099}' | '\u{309a}'
        ) && !units.is_empty()
        {
            if let Some(last) = units.last_mut() {
                last.push(character);
            }
        } else {
            units.push(character.to_string());
        }
    }
    units
}

/// After which mora the melody falls, for each melody the source gives, and whether it is one of
/// these tags. 0: it never falls.
pub(super) fn drops(
    written: &str,
    reading: &str,
    tags: &BTreeSet<&str>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<(u32, bool)>, String> {
    let Some(value) = lookup(&key(written, reading))? else {
        return Ok(Vec::new());
    };
    let supplemental = Supplemental::deserialize(value.as_ref()).map_err(|e| e.to_string())?;
    let length = morae(reading).len();
    let drops = supplemental
        .pronunciations
        .iter()
        .filter(|accent| accent.drop_after_mora as usize <= length)
        .map(|accent| {
            let mut own = accent.part_of_speech.iter();
            let fits = own.any(|tag| tags.contains(tag.as_str()));
            (accent.drop_after_mora, fits)
        });
    Ok(drops.collect())
}

/// The reading with its fall marked, or with a line at the end if it never falls.
pub(super) fn marked(reading: &str, drop: u32) -> String {
    let mut units = morae(reading);
    match drop {
        0 => units.push("‾".into()),
        drop => units.insert((drop as usize).min(units.len()), "ꜜ".into()),
    }
    units.concat()
}

fn contour(written: &str, reading: &str, accent: &Accent) -> Option<Value> {
    let mut units = morae(reading);
    if units.is_empty() || units.len() > 64 || accent.drop_after_mora as usize > units.len() {
        return None;
    }
    let (category, color) = match accent.drop_after_mora {
        0 => ("Heiban", "#00b84a"),
        1 => ("Atamadaka", "#ffa500"),
        position if position as usize == units.len() => ("Odaka", "#ff0000"),
        _ => ("Nakadaka", "#00aaff"),
    };
    // A word in kana is its own reading, so it keeps its letters: テスト, not てすと. Its records and
    // its name go by the hiragana.
    let shown = if hiragana(written) == reading {
        written
    } else {
        reading
    };
    let mut letters = shown.chars();
    for unit in &mut units {
        *unit = letters.by_ref().take(unit.chars().count()).collect();
    }
    let points = units
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let high = match accent.drop_after_mora {
                0 => index > 0,
                1 => index == 0,
                position => index > 0 && index < position as usize,
            };
            json!({"text":text,"height":if high {1.0} else {0.0}})
        })
        .collect::<Vec<_>>();
    let identity = format!(
        "{written}\0{reading}\0{}\0{}",
        accent.drop_after_mora,
        accent.part_of_speech.join(",")
    );
    let mut value = json!({
        "id":format!("{PACKAGE}:pitch:{:x}",Sha256::digest(identity)),
        "reading":shown,"followingHeight":if accent.drop_after_mora==0 {1.0} else {0.0},
        "label":format!("{category} [{}]{}",accent.drop_after_mora,
            if accent.part_of_speech.is_empty(){String::new()}else{format!(" · {}",accent.part_of_speech.join(", "))}),
        "color":color,"attribution":PITCH_SOURCE,
    });
    value["units"] = Value::Array(points);
    Some(value)
}

/// v2's part-of-speech palette (language-overrides/ja.metadata.json) over Sudachi's
/// top-level category. Symbols stay uncolored.
fn part_of_speech(category: &str) -> Option<Value> {
    let slug = parts::class(category)?;
    let (label, color) = match slug {
        "noun" => ("Noun", "#ebccfd"),
        "pronoun" => ("Pronoun", "#f1ccfd"),
        "verb" => ("Verb", "#d6cefd"),
        "adjective" => ("Adjective", "#def6ff"),
        "adjectival-noun" => ("Adjectival noun", "#def6ff"),
        "prenominal" => ("Prenominal", "#def6ff"),
        "adverb" => ("Adverb", "#b8cdf5"),
        "particle" => ("Particle", "#f5d7b8"),
        "auxiliary-verb" => ("Auxiliary verb", "#ffefd1"),
        "suffix" => ("Suffix", "#aac8c4"),
        "interjection" => ("Interjection", "#eacbcb"),
        _ => return None,
    };
    Some(
        json!({"id":format!("{PACKAGE}:part-of-speech:{slug}"),"label":label,"color":color,"attribution":READING_SOURCE}),
    )
}

fn build(
    written: &str,
    readings: BTreeSet<String>,
    ruby: Option<(&str, &str)>,
    tag: Option<&str>,
    property: Option<Value>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Option<Value>, BTreeSet<u32>), String> {
    let mut contours = BTreeMap::new();
    let mut levels = BTreeSet::new();
    for reading in readings {
        let Some(value) = lookup(&key(written, &reading))? else {
            continue;
        };
        let supplemental = Supplemental::deserialize(value.as_ref()).map_err(|e| e.to_string())?;
        levels.extend(supplemental.vocabulary_levels);
        for accent in supplemental.pronunciations {
            if tag.is_some_and(|tag| {
                !accent.part_of_speech.is_empty()
                    && !accent.part_of_speech.iter().any(|value| value == tag)
            }) {
                continue;
            }
            if let Some(value) = contour(written, &reading, &accent) {
                contours.insert(
                    (
                        reading.clone(),
                        accent.drop_after_mora,
                        accent.part_of_speech.clone(),
                    ),
                    value,
                );
            }
        }
    }
    if ruby.is_none() && levels.is_empty() && contours.is_empty() && property.is_none() {
        return Ok((None, levels));
    }
    if levels.iter().any(|level| !(1..=5).contains(level)) {
        return Err("Invalid vocabulary level".into());
    }
    // v2's five declared JLPT levels rank hardest -> easiest as 1 -> 5.
    // Multiple source memberships retain all labels; inline stars show the hardest.
    let inline_levels = levels.first().map(|level| vocabulary_level(*level));
    let labels = levels.iter().copied().map(|level| {
        // Package-owned level display, measured from the reference label palette.
        let color = match level {
            1 => "#FF3C59", 2 => "#3C91FF", 3 => "#42D631",
            4 => "#FF8D3C", 5 => "#FF3CAA",
            _ => return Err("Invalid vocabulary level".into()),
        };
        Ok(json!({"id":format!("{PACKAGE}:jlpt-vocabulary:N{level}"),"label":format!("JLPT N{level}"),
            "color":color,"attribution":LEVEL_SOURCE}))
    }).collect::<Result<Vec<_>, String>>()?;
    let readings = ruby
        .map(|(text, attribution)| {
            vec![json!({
                "start":0,"end":written.len(),"text":text,"attribution":attribution
            })]
        })
        .unwrap_or_default();
    let mut value = json!({});
    value["readings"] = Value::Array(readings);
    value["labels"] = Value::Array(labels);
    value["contours"] = Value::Array(contours.into_values().collect());
    if let Some(level) = inline_levels {
        value["levels"] = json!([level]);
    }
    if let Some(property) = property {
        value["properties"] = json!([property]);
    }
    Ok((Some(value), levels))
}

/// Ruby is a guide to Japanese script; Latin words, digits and symbols keep their own spelling.
fn has_japanese(written: &str) -> bool {
    written.chars().any(|c| {
        matches!(c, '\u{3005}' | '\u{3006}' | '\u{3007}' | '\u{20000}'..='\u{2ffff}' | '\u{3041}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}')
    })
}

pub(super) fn token(
    token: &Token,
    entries: &[FoundEntry],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Option<Value>, String> {
    let written = token.display_text.as_ref().unwrap_or(&token.surface);
    let reading = hiragana(&token.reading);
    let category = token.pos.first().map(String::as_str).unwrap_or("");
    let ruby = (!token.oov
        && !written.chars().all(char::is_whitespace)
        && has_japanese(written)
        // Sudachi's キゴウ class reading names the symbol, not its pronunciation.
        && !matches!(category, "補助記号" | "記号")
        && !reading.is_empty()
        && reading != "*"
        && reading != hiragana(written))
    .then_some((reading.as_str(), READING_SOURCE));
    let standalone = !token.oov
        && (*written == token.lemma || token.pos.get(4).is_some_and(|part| part == "*"))
        && !matches!(category, "助詞" | "助動詞" | "補助記号" | "記号" | "空白");
    let property = (!token.oov).then(|| part_of_speech(category)).flatten();
    if ruby.is_none() && !standalone && property.is_none() {
        return Ok(None);
    }
    // Never lend a lemma's accent to an inflected surface or a coincidentally
    // spelled auxiliary. Surface ruby still comes from actual morphological work.
    let readings = if standalone {
        BTreeSet::from([reading.clone()])
    } else {
        BTreeSet::new()
    };
    let tag = match category {
        "名詞" => Some("n"),
        "代名詞" => Some("pn"),
        "副詞" => Some("adv"),
        "形状詞" => Some("adj-na"),
        "感動詞" => Some("int"),
        _ => Some(""),
    };
    let lookup_surface = |requested: &str| {
        let value = lookup(requested)?;
        // A non-inflecting kana spelling can name the same dictionary form
        // (つまり / 詰まり). Join its actual morphological reading, not a lemma's
        // different pronunciation, and never apply this to inflected surfaces.
        if value.is_some() || !standalone {
            return Ok(value);
        }
        let mut forms = BTreeSet::new();
        if *written != token.lemma {
            forms.insert(token.lemma.clone());
        }
        // Sudachi can retain kana even when JMdict has an equivalent written
        // form. Only admitted lexical alternatives and their restricted pairs
        // establish that join; matching a reading alone across words does not.
        // The first of them is the entry the word is shown as; a level or melody of another word
        // read the same way is not this word's.
        let shown = entries
            .iter()
            .find(|entry| hiragana(&entry.reading) == reading);
        for entry in shown {
            let others = entry.spelled.iter().filter(|form| *form != written);
            forms.extend(others.cloned());
        }
        let mut pronunciations = Vec::new();
        let mut levels = BTreeSet::new();
        for form in forms {
            let Some(value) = lookup(&key(&form, &reading))? else {
                continue;
            };
            let supplemental =
                Supplemental::deserialize(value.as_ref()).map_err(|e| e.to_string())?;
            levels.extend(supplemental.vocabulary_levels);
            pronunciations.extend(supplemental.pronunciations);
        }
        if pronunciations.is_empty() && levels.is_empty() {
            return Ok(None);
        }
        serde_json::to_value(Supplemental {
            pronunciations,
            vocabulary_levels: levels.into_iter().collect(),
        })
        .map(|value| Some(Rc::new(value)))
        .map_err(|e| e.to_string())
    };
    let (mut value, _) = build(written, readings, ruby, tag, property, &lookup_surface)?;
    // Automatic presentation still addresses raw token bytes. Only the explicit
    // notation edit (never width/case normalization) can supply a different base.
    if let (Some(clean), Some(value), Some(_)) = (&token.display_text, &mut value, ruby) {
        value["readings"][0]["base"] = json!(clean);
        value["readings"][0]["end"] = json!(token.surface.len());
    }
    Ok(value)
}

/// The melodies and levels of a reading, of the usual spelling first. A spelling can have none of
/// its own, such as つまり for 詰まり or いる for 居る: then the entry's other spellings with this reading tell.
fn supplemental(
    title: &Title,
    entry: &DictionaryEntry,
    reading: &str,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Supplemental, String> {
    let mut forms = vec![title.usual.as_str()];
    if title.form != title.usual {
        forms.push(&title.form);
    }
    let same = entry
        .variants
        .iter()
        .map(|variant| variant.written.as_str());
    forms.extend(same.filter(|form| *form != title.usual && *form != title.form));
    let mut out = Supplemental::default();
    for form in forms {
        let is_read_so = |variant: &super::DictionaryVariant| {
            variant.written == form && hiragana(&variant.reading) == reading
        };
        if !entry.variants.iter().any(is_read_so) {
            continue;
        }
        let Some(value) = lookup(&key(form, reading))? else {
            continue;
        };
        let found = Supplemental::deserialize(value.as_ref()).map_err(|e| e.to_string())?;
        if out.pronunciations.is_empty() {
            out.pronunciations = found.pronunciations;
        }
        if out.vocabulary_levels.is_empty() {
            out.vocabulary_levels = found.vocabulary_levels;
        }
        if !out.pronunciations.is_empty() && !out.vocabulary_levels.is_empty() {
            break;
        }
    }
    // A record can hold the melodies of other words with this spelling and reading. Where the
    // tags do not tell which one is meant, all of them stay.
    let all = parts::classes(&entry.senses);
    for tags in [parts::melody_tags(all), parts::melody_tags(title.class)] {
        let fits = |accent: &Accent| {
            let mut own = accent.part_of_speech.iter();
            accent.part_of_speech.is_empty() || own.any(|tag| tags.contains(tag.as_str()))
        };
        if out.pronunciations.iter().any(fits) {
            out.pronunciations.retain(fits);
        }
    }
    Ok(out)
}

pub(super) fn entry(
    title: &Title,
    entry: &DictionaryEntry,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Option<Value>, BTreeSet<u32>), String> {
    let written = title.form.as_str();
    let is_known = |form: &str| entry.variants.iter().any(|variant| variant.written == form);
    // A spelling the dictionary does not have is read as it was met.
    let spelling = if is_known(written) {
        written
    } else {
        &title.usual
    };
    let mut readings = entry
        .variants
        .iter()
        .filter(|variant| variant.written == spelling)
        .map(|variant| hiragana(&variant.reading))
        .collect::<BTreeSet<_>>();
    if spelling != written
        && readings
            .iter()
            .any(|reading| title.sounds.contains(reading))
    {
        readings.retain(|reading| title.sounds.contains(reading));
    }
    let mut records = BTreeMap::new();
    for reading in &readings {
        let record = supplemental(title, entry, reading, lookup)?;
        let record = serde_json::to_value(record).map_err(|error| error.to_string())?;
        records.insert(key(written, reading), Rc::new(record));
    }
    let property = entry.senses.iter().any(|sense| sense.kana).then(|| {
        json!({"id":format!("{PACKAGE}:usage:kana"),"label":KANA,"color":"#ff453a",
            "attribution":DICTIONARY_SOURCE})
    });
    // A dictionary entry can have multiple legitimate readings. Do not pretend
    // that its first alternative is a contextually selected pronunciation.
    let ruby = (readings.len() == 1)
        .then(|| readings.first().map(String::as_str))
        .flatten()
        .filter(|reading| *reading != hiragana(written));
    build(
        written,
        readings.clone(),
        ruby.map(|reading| (reading, DICTIONARY_SOURCE)),
        None,
        property,
        &|requested| Ok(records.get(requested).cloned()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn symbol_dictionary_readings_are_not_spoken_ruby() {
        let symbol = Token {
            start: 0,
            end: 3,
            surface: "（".into(),
            display_text: None,
            lemma: "（".into(),
            normalized: "(".into(),
            reading: "キゴウ".into(),
            pos: vec!["補助記号".into(), "括弧開".into()],
            oov: false,
        };
        let value = token(&symbol, &[], &|_| panic!("Symbols have no lexical lookup")).unwrap();
        assert!(value.is_none());
        let space = Token {
            surface: "　".into(),
            pos: vec!["空白".into()],
            ..symbol
        };
        assert!(
            token(&space, &[], &|_| panic!("Whitespace has no lexical lookup"))
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn particles_carry_only_their_part_of_speech_for_coloring() {
        let particle = Token {
            start: 0,
            end: 3,
            surface: "は".into(),
            display_text: None,
            lemma: "は".into(),
            normalized: "は".into(),
            reading: "ワ".into(),
            pos: vec!["助詞".into(), "係助詞".into()],
            oov: false,
        };
        let value = token(&particle, &[], &|_| Ok(None)).unwrap().unwrap();
        assert_eq!(
            value["properties"],
            json!([{"id":"org.mlearn.japanese:part-of-speech:particle","label":"Particle",
                "color":"#f5d7b8","attribution":READING_SOURCE}])
        );
        assert_eq!(value["labels"], json!([]));
        assert_eq!(value["contours"], json!([]));
        let unknown = Token {
            oov: true,
            ..particle
        };
        assert!(token(&unknown, &[], &|_| Ok(None)).unwrap().is_none());
    }
    #[test]
    fn a_word_in_katakana_keeps_its_letters_and_its_name() {
        let accent = Accent {
            drop_after_mora: 1,
            part_of_speech: vec![],
        };
        let shown = |written: &str, reading: &str| {
            let value = contour(written, reading, &accent).unwrap();
            let units = value["units"].as_array().unwrap().iter();
            let units = units.map(|unit| unit["text"].as_str().unwrap().to_owned());
            (value["reading"].clone(), units.collect::<Vec<_>>())
        };
        assert_eq!(
            shown("チェック", "ちぇっく"),
            (
                json!("チェック"),
                ["チェ", "ッ", "ク"].map(String::from).to_vec()
            )
        );
        // Other spellings show how they sound.
        assert_eq!(shown("ゐる", "いる").0, "いる");
        assert_eq!(shown("橋", "はし").0, "はし");
        let id = format!(
            "{PACKAGE}:pitch:{:x}",
            Sha256::digest("チェック\0ちぇっく\01\0")
        );
        assert_eq!(contour("チェック", "ちぇっく", &accent).unwrap()["id"], id);
    }
    #[test]
    fn contours_preserve_morae_variants_and_following_context() {
        assert_eq!(morae("きょう"), ["きょ", "う"]);
        assert_eq!(morae("がっこう"), ["が", "っ", "こ", "う"]);
        let flat = contour(
            "今日",
            "きょう",
            &Accent {
                drop_after_mora: 0,
                part_of_speech: vec![],
            },
        )
        .unwrap();
        let tail = contour(
            "今日",
            "きょう",
            &Accent {
                drop_after_mora: 2,
                part_of_speech: vec![],
            },
        )
        .unwrap();
        assert_eq!(flat["units"], tail["units"]);
        assert_ne!(flat["followingHeight"], tail["followingHeight"]);
        let value = build(
            "今日",
            BTreeSet::from(["きょう".into()]),
            None,
            None,
            None,
            &|_| {
                Ok(Some(Rc::new(json!({
                    "accent":[{"drop":0,"pos":[]},{"drop":1,"pos":[]}],"jlpt":[3]
                }))))
            },
        )
        .unwrap()
        .0
        .unwrap();
        assert_eq!(value["contours"].as_array().unwrap().len(), 2);
        assert_eq!(value["labels"][0]["label"], "JLPT N3");
        assert_eq!(
            value["levels"][0],
            json!({
                "scaleId":"org.mlearn.japanese:jlpt-vocabulary","level":"N3",
                "label":"JLPT N3","rank":3,"attribution":LEVEL_SOURCE
            })
        );
    }
    #[test]
    fn non_japanese_words_get_no_kana_ruby() {
        // Given Latin-script words inside Japanese text that Sudachi reads as loanwords, and a digit.
        let token = |surface: &str, reading: &str| Token {
            start: 0,
            end: surface.len(),
            surface: surface.into(),
            display_text: None,
            lemma: surface.into(),
            normalized: reading.into(),
            reading: reading.into(),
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
        let readings = |token: &Token| {
            super::token(token, &[], &|_| Ok(None))
                .unwrap()
                .and_then(|value| value["readings"].as_array().map(Vec::len))
                .unwrap_or(0)
        };
        // Then kana ruby is drawn only over Japanese script, never over Latin letters or digits.
        for (surface, reading) in [
            ("small", "スモール"),
            ("café", "カフェ"),
            ("ＳＭＡＬＬ", "スモール"),
        ] {
            assert_eq!(readings(&token(surface, reading)), 0, "{surface}");
        }
        assert_eq!(readings(&token("3", "サン")), 0);
        assert!(readings(&token("東京", "トウキョウ")) > 0);
    }
    #[test]
    fn inflected_surface_ruby_does_not_borrow_lemma_accent() {
        let token = Token {
            start: 0,
            end: 6,
            surface: "食べ".into(),
            display_text: None,
            lemma: "食べる".into(),
            normalized: "食べる".into(),
            reading: "タベ".into(),
            pos: vec![
                "動詞".into(),
                "一般".into(),
                "*".into(),
                "*".into(),
                "下一段".into(),
            ],
            oov: false,
        };
        let value = super::token(&token, &[], &|_| {
            panic!("Inflection must not request a lemma's pitch")
        })
        .unwrap()
        .unwrap();
        assert_eq!(value["readings"][0]["text"], "たべ");
        assert_eq!(value["readings"][0]["end"], 6);
        assert_eq!(value["contours"], json!([]));
        let annotated = Token {
            surface: "食(た)べ".into(),
            display_text: Some("食べ".into()),
            end: "食(た)べ".len(),
            ..token
        };
        let display = super::token(&annotated, &[], &|_| {
            panic!("Inflection must not request lemma pitch")
        })
        .unwrap()
        .unwrap();
        assert_eq!(display["readings"][0]["base"], "食べ");
        assert_eq!(display["readings"][0]["end"], annotated.surface.len());
    }
    #[test]
    fn restricted_written_readings_never_inherit_each_others_metadata() {
        let source = json!({"targetId": "jmdict:1", "headword": "生物", "senses": [],
            "variants": [{"written": "生物", "reading": "せいぶつ"},
                {"written": "生き物", "reading": "いきもの"}]});
        let title = Title {
            form: "生物".into(),
            usual: "生物".into(),
            class: None,
            sounds: BTreeSet::new(),
        };
        let source = DictionaryEntry::deserialize(&source).unwrap();
        let value = entry(&title, &source, &|requested| {
            assert_eq!(requested, key("生物", "せいぶつ"));
            Ok(None)
        })
        .unwrap()
        .0
        .unwrap();
        assert_eq!(value["readings"][0]["text"], "せいぶつ");
        assert_eq!(value["contours"], json!([]));
    }
    #[test]
    fn noninflecting_kana_alias_uses_its_verified_dictionary_form_and_reading() {
        let token = Token {
            start: 0,
            end: 9,
            surface: "つまり".into(),
            display_text: None,
            lemma: "つまり".into(),
            normalized: "詰まり".into(),
            reading: "ツマリ".into(),
            pos: vec![
                "副詞".into(),
                "*".into(),
                "*".into(),
                "*".into(),
                "*".into(),
            ],
            oov: false,
        };
        let found = |reading: &str, spelled: &[&str]| FoundEntry {
            id: "jmdict:1".into(),
            reading: reading.into(),
            spelled: spelled.iter().map(ToString::to_string).collect(),
            has_form: true,
            classes: Vec::new(),
        };
        let entries = [
            found("つまり", &["つまり", "詰まり"]),
            found("べつご", &["別語"]),
        ];
        let value = super::token(&token, &entries, &|requested| {
            if requested == key("つまり", "つまり") {
                return Ok(None);
            }
            assert_eq!(requested, key("詰まり", "つまり"));
            Ok(Some(Rc::new(json!({
                "accent":[{"drop":1,"pos":["adv"]},{"drop":3,"pos":["n"]}],
                "jlpt":[3]
            }))))
        })
        .unwrap()
        .unwrap();
        assert_eq!(value["labels"][0]["label"], "JLPT N3");
        assert_eq!(value["readings"], json!([]));
        assert_eq!(value["contours"].as_array().unwrap().len(), 1);
        assert_eq!(value["contours"][0]["reading"], "つまり");
    }
    #[test]
    fn a_kana_word_shows_the_level_and_melody_of_its_first_entry_only() {
        let token = Token {
            start: 0,
            end: 6,
            surface: "いる".into(),
            display_text: None,
            lemma: "いる".into(),
            normalized: "居る".into(),
            reading: "イル".into(),
            pos: ["動詞", "非自立可能", "*", "*", "*"]
                .map(String::from)
                .to_vec(),
            oov: false,
        };
        let found = |id: &str, spelled: &str| FoundEntry {
            id: id.into(),
            reading: "いる".into(),
            spelled: vec![spelled.into()],
            has_form: true,
            classes: Vec::new(),
        };
        let entries = [found("jmdict:1", "居る"), found("jmdict:2", "射る")];
        let value = super::token(&token, &entries, &|requested| {
            Ok(if requested == key("居る", "いる") {
                Some(Rc::new(json!({"accent":[{"drop":0,"pos":[]}],"jlpt":[5]})))
            } else if requested == key("射る", "いる") {
                Some(Rc::new(json!({"accent":[{"drop":1,"pos":[]}],"jlpt":[1]})))
            } else {
                None
            })
        })
        .unwrap()
        .unwrap();
        let labels = value["labels"].as_array().unwrap().iter();
        assert_eq!(
            labels.map(|label| &label["label"]).collect::<Vec<_>>(),
            ["JLPT N5"]
        );
        assert_eq!(value["contours"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn an_entry_usually_in_kana_has_the_level_and_melody_of_its_own_other_spelling() {
        let source = json!({"targetId": "jmdict:1", "headword": "居る", "senses": [],
            "variants": [{"written": "居る", "reading": "いる"}, {"written": "いる", "reading": "いる"},
                {"written": "居る", "reading": "おる"}]});
        let title = Title {
            form: "いる".into(),
            usual: "いる".into(),
            class: None,
            sounds: BTreeSet::new(),
        };
        let source = DictionaryEntry::deserialize(&source).unwrap();
        let value = entry(&title, &source, &|requested| {
            Ok((requested == key("居る", "いる"))
                .then(|| Rc::new(json!({"accent":[{"drop":0,"pos":[]}],"jlpt":[5]}))))
        })
        .unwrap()
        .0
        .unwrap();
        assert_eq!(value["labels"][0]["label"], "JLPT N5");
        assert_eq!(value["contours"].as_array().unwrap().len(), 1);
    }
}
