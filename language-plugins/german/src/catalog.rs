//! What lists of German words can be about.
use crate::{links, texts::Texts};
use mlearn_core::{Capability, CollectionDescription, LinguisticLabel};

/// The package itself, which the app wants in front of every name that a list uses.
pub const PACKAGE: &str = "org.mlearn.german";

/// What a list can have, with the name of its label.
const KINDS: [(&str, &str); 4] = [
    ("word", "end.word"),
    ("name", "class.name-other"),
    ("expression", "class.expression"),
    ("rule", "class.rule"),
];
const DICTIONARY: &str = "dictionary";

pub fn kind_id(kind: &str) -> String {
    format!("{PACKAGE}:{kind}")
}

pub fn dictionary_id() -> String {
    format!("{PACKAGE}:{DICTIONARY}")
}

pub fn description(texts: &Texts) -> Result<CollectionDescription, String> {
    let label = |id: String, name: &str, source: &str| LinguisticLabel {
        id,
        label: texts.say(name),
        color: None,
        attribution: texts.say(source),
    };
    let kinds = KINDS.map(|(kind, name)| {
        let source = if kind == "rule" {
            "source.rules"
        } else {
            "source.wiktionary"
        };
        label(kind_id(kind), name, source)
    });
    Ok(CollectionDescription {
        calibration_capabilities: Some(["meaning", "spelling"].map(links::ability_id).into()),
        capabilities: links::abilities(texts)?
            .into_iter()
            .map(|ability| Capability {
                id: ability.id,
                label: ability.label,
            })
            .collect(),
        kinds: kinds.into(),
        scopes: vec![label(dictionary_id(), "fact.pack", "source.wiktionary")],
        levels: Vec::new(),
        outcomes: None,
    })
}
