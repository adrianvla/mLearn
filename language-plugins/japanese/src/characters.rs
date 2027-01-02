use super::links::CharacterFacts;
use mlearn_core::package::Fact;
use mlearn_language_sdk::serde_json::{self, Value};
use serde::Deserialize;
use std::collections::BTreeMap;

pub(super) const ATTRIBUTION: &str =
    "KANJIDIC2 (2026-301, 2026-10-28), James William Breen / EDRDG, CC-BY-SA-4.0. https://www.edrdg.org/edrdg/licence.html";
pub(super) const COMPONENT_ATTRIBUTION: &str =
    "KRADFILE (0c5487c1de77), Michael Raine / James William Breen / EDRDG, CC-BY-SA-4.0. https://www.edrdg.org/edrdg/licence.html";

pub(super) fn count(metadata: &Value) -> Result<u32, String> {
    let schema = &metadata["characterSchema"];
    if schema["id"] != "org.mlearn.japanese.characters" || schema["version"] != 1 {
        return Err("Character data is incompatible with this package".into());
    }
    schema["characters"]
        .as_u64()
        .and_then(|count| u32::try_from(count).ok())
        .filter(|count| *count <= 1_000_000)
        .ok_or_else(|| "Invalid character target count".into())
}

#[derive(Deserialize)]
struct SourceValue {
    text: String,
    attributes: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Group {
    /// What its meaning is called for ever. Missing: it has none in English.
    #[serde(default)]
    name: String,
    readings: Vec<SourceValue>,
    meanings: Vec<SourceValue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Character {
    literal: String,
    codepoint: String,
    groups: Vec<Group>,
    name_readings: Vec<String>,
    #[serde(default)]
    stroke_counts: Vec<u32>,
    grade: Option<u32>,
    frequency: Option<u32>,
    legacy_jlpt: Option<u32>,
    #[serde(default)]
    radicals: Vec<SourceValue>,
    #[serde(default)]
    variants: Vec<SourceValue>,
    components: Option<Vec<String>>,
}

/// What a dictionary of characters tells beside sounds and meanings.
fn facts(character: &Character) -> Vec<Fact> {
    let of = |values: &[SourceValue], attribute: &str, wanted: &str| -> Vec<String> {
        let mut found = values.iter().collect::<Vec<_>>();
        found.retain(|value| {
            value
                .attributes
                .get(attribute)
                .is_some_and(|kind| kind == wanted)
        });
        found.into_iter().map(|value| value.text.clone()).collect()
    };
    let one = |value: Option<u32>| value.map(|value| value.to_string()).into_iter().collect();
    let variants = of(&character.variants, "var_type", "ucs");
    let variants = variants
        .iter()
        .filter_map(|code| u32::from_str_radix(code, 16).ok());
    let variants = variants.filter_map(char::from_u32).map(String::from);
    [
        (
            "Strokes",
            character.stroke_counts.iter().map(u32::to_string).collect(),
        ),
        ("School grade", one(character.grade)),
        ("Frequency rank", one(character.frequency)),
        ("JLPT (pre-2010)", one(character.legacy_jlpt)),
        (
            "Radical number",
            of(&character.radicals, "rad_type", "classical"),
        ),
        ("Variants", variants.collect()),
        ("Parts", character.components.clone().unwrap_or_default()),
    ]
    .into_iter()
    .filter(|(_, values): &(_, Vec<String>)| !values.is_empty())
    .map(|(label, values)| Fact {
        label: label.into(),
        values,
        attribution: if label == "Parts" {
            COMPONENT_ATTRIBUTION
        } else {
            ATTRIBUTION
        }
        .into(),
    })
    .collect()
}

fn load(
    target: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Character, String> {
    let codepoint = target
        .strip_prefix("kanjidic:")
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 6
                && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        .ok_or("Unknown Japanese character identity")?;
    let character: Character = serde_json::from_value(
        lookup(&format!("character/{codepoint}"))?.ok_or("Character source is unavailable")?,
    )
    .map_err(|error| error.to_string())?;
    let mut literal = character.literal.chars();
    let scalar = literal.next().ok_or("Character source has no literal")?;
    if literal.next().is_some()
        || character.codepoint != codepoint
        || format!("{:x}", u32::from(scalar)) != codepoint
    {
        return Err("Character source identity disagrees with its literal".into());
    }
    Ok(character)
}

/// What the links of a character are made from, and the facts to show.
pub(super) fn links(
    target: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<(CharacterFacts, Vec<Fact>), String> {
    let character = load(target, lookup)?;
    let told = facts(&character);
    let facts = CharacterFacts {
        readings: readings(&character)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        meanings: meanings(&character)
            .into_iter()
            .map(|(name, group)| {
                (
                    name.to_owned(),
                    group.into_iter().map(str::to_owned).collect(),
                )
            })
            .collect(),
        literal: character.literal,
        codepoint: character.codepoint,
    };
    Ok((facts, told))
}

fn readings(character: &Character) -> Vec<&str> {
    let mut readings = Vec::new();
    for reading in character.groups.iter().flat_map(|group| &group.readings) {
        if matches!(
            reading.attributes.get("r_type").map(String::as_str),
            Some("ja_on" | "ja_kun")
        ) && !readings.contains(&reading.text.as_str())
        {
            readings.push(reading.text.as_str());
        }
    }
    for reading in &character.name_readings {
        if !readings.contains(&reading.as_str()) {
            readings.push(reading.as_str());
        }
    }
    readings
}

/// English meanings in the groups of the source.
fn meanings(character: &Character) -> Vec<(&str, Vec<&str>)> {
    character
        .groups
        .iter()
        .map(|group| {
            let said = group
                .meanings
                .iter()
                .filter(|meaning| {
                    meaning
                        .attributes
                        .get("m_lang")
                        .is_none_or(|language| language == "en")
                })
                .map(|meaning| meaning.text.as_str())
                .collect::<Vec<_>>();
            (group.name.as_str(), said)
        })
        .filter(|(name, group)| !name.is_empty() && !group.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn source() -> Value {
        json!({
            "literal":"橋","codepoint":"6a4b",
            "groups":[{
                "name":"brdg","readings":[
                    {"text":"キョウ","attributes":{"r_type":"ja_on"}},
                    {"text":"はし","attributes":{"r_type":"ja_kun"}},
                    {"text":"qiao2","attributes":{"r_type":"pinyin"}}
                ],
                "meanings":[
                    {"text":"bridge","attributes":{}},
                    {"text":"pont","attributes":{"m_lang":"fr"}}
                ]
            }],
            "nameReadings":["はせ"]
        })
    }

    #[test]
    fn japanese_source_associations_exclude_foreign_readings_and_audio_abilities() {
        // Given source-owned Japanese associations and separately tagged foreign facts.
        let lookup = |key: &str| Ok((key == "character/6a4b").then(source));
        // When inspecting the canonical character rather than a dictionary word.
        let (facts, _) = links("kanjidic:6a4b", &lookup).unwrap();
        // Then only attested Japanese associations create learning entry points.
        assert_eq!(facts.literal, "橋");
        assert_eq!(facts.readings, ["キョウ", "はし", "はせ"]);
        assert_eq!(
            facts.meanings,
            [("brdg".to_owned(), vec!["bridge".to_owned()])]
        );
    }

    #[test]
    fn supplementary_metadata_only_character_has_no_implicit_learning_keys() {
        // Given an attested supplementary scalar without supported associations.
        let source = json!({
            "literal":"𠀀","codepoint":"20000","groups":[],"nameReadings":[],
            "strokeCounts":[2],"components":null
        });
        // When the Inspector opens its separate canonical source identity.
        let (facts, _) = links("kanjidic:20000", &|_| Ok(Some(source.clone()))).unwrap();
        // Then absence stays unavailable, not an invented reading or word ability.
        assert_eq!(facts.literal, "𠀀");
        assert!(facts.readings.is_empty() && facts.meanings.is_empty());
    }

    #[test]
    fn character_lookup_rejects_noncanonical_and_cross_source_identity() {
        // Given an authenticated record addressed through a mismatching key.
        let lookup = |_: &str| Ok(Some(source()));
        // When validating requested identities against the actual literal and UCS.
        let results = [
            "jmdict:6a4b",
            "kanjidic:6A4B",
            "kanjidic:06a4b",
            "kanjidic:6a4c",
        ]
        .map(|target| links(target, &lookup));
        // Then aliases never bind the character's learner state.
        assert!(results.into_iter().all(|result| result.is_err()));
    }
}
