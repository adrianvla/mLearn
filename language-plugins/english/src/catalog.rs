use super::{PACKAGE, grammar, links};
use mlearn_core::{CollectionDescription, LinguisticLabel};

pub(super) fn scope_id(pos: &str) -> String {
    format!("{PACKAGE}:part-of-speech:{pos}")
}

pub(super) fn description() -> Result<CollectionDescription, String> {
    Ok(CollectionDescription {
        word_sync_abilities: Some(
            ["meaning", "spelling", "grammar-form", "grammar-meaning"]
                .map(|id| format!("{PACKAGE}:{id}"))
                .into(),
        ),
        abilities: links::abilities()?,
        kinds: vec![
            LinguisticLabel {
                id: format!("{PACKAGE}:word"),
                label: "Word".into(),
                color: None,
                attribution: "Princeton WordNet 3.0".into(),
            },
            LinguisticLabel {
                id: format!("{PACKAGE}:lexical-sense"),
                label: "Lexical sense".into(),
                color: None,
                attribution: "Princeton WordNet 3.0".into(),
            },
            grammar::kind(),
        ],
        scopes: [
            ("noun", "Nouns"),
            ("verb", "Verbs"),
            ("adj", "Adjectives"),
            ("adv", "Adverbs"),
        ]
        .into_iter()
        .map(|(pos, label)| LinguisticLabel {
            id: scope_id(pos),
            label: label.into(),
            color: None,
            attribution: "Princeton WordNet 3.0".into(),
        })
        .collect(),
        levels: vec![],
        outcomes: None,
    })
}
