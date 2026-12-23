use super::{PACKAGE, capabilities, grammar};
use mlearn_core::{CollectionDescription, LinguisticLabel};

pub(super) fn scope_id(pos: &str) -> String {
    format!("{PACKAGE}:part-of-speech:{pos}")
}

pub(super) fn description() -> CollectionDescription {
    CollectionDescription {
        calibration_capabilities: Some(
            ["spelling", "grammar-form", "grammar-meaning"]
                .map(|id| format!("{PACKAGE}:{id}"))
                .into(),
        ),
        capabilities: capabilities()
            .into_iter()
            .chain(grammar::capabilities())
            .collect(),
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
    }
}
