use super::{capabilities, characters, presentation, ATTRIBUTION, PACKAGE};
use mlearn_core::{CollectionDescription, LinguisticLabel};

pub(super) fn description() -> CollectionDescription {
    CollectionDescription {
        calibration_capabilities: Some(vec![
            format!("{PACKAGE}:reading"),
            format!("{PACKAGE}:spelling"),
        ]),
        capabilities: capabilities(),
        kinds: vec![
            LinguisticLabel {
                id: format!("{PACKAGE}:dictionary-entry"),
                label: "Dictionary entry".into(),
                color: None,
                attribution: ATTRIBUTION.into(),
            },
            LinguisticLabel {
                id: format!("{PACKAGE}:character"),
                label: "Character".into(),
                color: None,
                attribution: characters::ATTRIBUTION.into(),
            },
            LinguisticLabel {
                id: format!("{PACKAGE}:source-metadata"),
                label: "Source metadata".into(),
                color: None,
                attribution: ATTRIBUTION.into(),
            },
        ],
        scopes: vec![
            LinguisticLabel {
                id: format!("{PACKAGE}:jmdict"),
                label: "JMdict".into(),
                color: None,
                attribution: ATTRIBUTION.into(),
            },
            LinguisticLabel {
                id: format!("{PACKAGE}:kanjidic"),
                label: "KANJIDIC2".into(),
                color: None,
                attribution: characters::ATTRIBUTION.into(),
            },
        ],
        levels: (1..=5).map(presentation::vocabulary_level).collect(),
        outcomes: Some(vec![super::outcome::reference_vocabulary()]),
    }
}
