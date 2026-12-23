//! Original mLearn instructional content, distributed under the repository LICENSE.
//! Reference facts are attributed separately; no curriculum or level is asserted.
use super::PACKAGE;
use super::links;
use mlearn_core::{
    Capability, ChoiceOption, CollectionTarget, GraphNeighborhood, GraphProperty, LexicalEntry,
    LexicalSense, LinguisticEntity, LinguisticLabel, ResponseSpec,
    history::{Dot, Got, LinkEnd, LinkUse, Need, Response, Share},
    package::{
        AskPage, AskRequest, AskedPart, CheckRequest, CheckResult, CheckedPart, Item, ItemLink,
        Listed, Question,
    },
};
use mlearn_language_sdk::{
    links::{self as shared, TEXT, end, shown},
    serde_json::json,
};
use std::collections::BTreeMap;

pub(super) const TARGET: &str = "org.mlearn.english:grammar/past-simple-negative";
pub(super) const ATTRIBUTION: &str = "Original mLearn instructional content (OmO, 2026-10-31); repository LICENSE. Not an external curriculum.";
pub(super) const LIMITATIONS: &str = "One finite cloze and one visible sentence contrast, not general grammaticality or competence. Excludes be, modals and negative questions. No official level or efficacy claim.";
const DETAIL: &str = "For an ordinary past event, use did not or didn't followed by the base verb. This unit excludes be, modals and negative questions.";
const FORMATION: &str = "subject + did not / didn't + base verb";
const REFERENCE: &str = "British Council LearnEnglish Teens, Past simple - irregular verbs; formation fact only, not source of the original examples or tasks. https://learnenglishteens.britishcouncil.org/grammar/a1-a2-grammar/past-simple-irregular-verbs";

pub(super) fn capabilities() -> Vec<Capability> {
    [
        ("grammar-form", "Grammar formation"),
        ("grammar-meaning", "Grammar contrast"),
        ("grammar-recall", "Grammar retrospective recall"),
    ]
    .into_iter()
    .map(|(id, label)| Capability {
        id: format!("{PACKAGE}:{id}"),
        label: label.into(),
    })
    .collect()
}

pub(super) fn kind() -> LinguisticLabel {
    LinguisticLabel {
        id: format!("{PACKAGE}:grammar"),
        label: "Grammar".into(),
        color: None,
        attribution: ATTRIBUTION.into(),
    }
}

pub(super) fn entry() -> LexicalEntry {
    LexicalEntry {
        target_id: TARGET.into(),
        headword: "Past simple negative".into(),
        reading: None,
        presentation: None,
        part_of_speech: "grammar construction".into(),
        definition: format!(
            "{DETAIL}\nFormation: {FORMATION}\nExamples: Mira did not fold the map yesterday. We didn't move the desk on Monday."
        ),
        summary: Some(DETAIL.into()),
        senses: None,
        attribution: ATTRIBUTION.into(),
        capabilities: capabilities(),
        canonical_practice_capabilities: Some(
            capabilities().into_iter().map(|value| value.id).collect(),
        ),
    }
}

pub(super) fn collection_target() -> CollectionTarget {
    CollectionTarget {
        calibration_capabilities: Some(
            capabilities()
                .into_iter()
                .map(|capability| capability.id)
                .collect(),
        ),
        summary: entry().into(),
        kind: kind().id,
        capabilities: capabilities().into_iter().map(|value| value.id).collect(),
        scopes: vec![],
        levels: vec![],
        extensions: BTreeMap::new(),
    }
}

pub(super) fn neighborhood(after: Option<&str>) -> Result<GraphNeighborhood, String> {
    if after.is_some() {
        return Err("Grammar neighborhood has no continuation cursor".into());
    }
    let properties = [
        ("detail", "Detail", json!(DETAIL), ATTRIBUTION),
        ("formation", "Formation", json!(FORMATION), ATTRIBUTION),
        (
            "examples",
            "Original examples",
            json!(["Mira did not fold the map yesterday.", "We didn't move the desk on Monday."]),
            ATTRIBUTION,
        ),
        ("limitations", "Finite scope", json!(LIMITATIONS), ATTRIBUTION),
        (
            "relationships",
            "Unresolved relationship",
            json!([{"relation":"contrast","concept":"affirmative past","status":"unresolved_no_target_identity"}]),
            ATTRIBUTION,
        ),
        ("formation-reference", "Formation reference", json!(REFERENCE), REFERENCE),
    ]
    .into_iter()
    .map(|(id, label, value, attribution)| GraphProperty {
        id: format!("{PACKAGE}:grammar-{id}"),
        label: label.into(),
        value,
        attribution: attribution.into(),
    })
    .collect();
    Ok(GraphNeighborhood {
        entity: LinguisticEntity {
            id: TARGET.into(),
            kind: kind(),
            label: entry().headword,
            target_id: Some(TARGET.into()),
            capabilities: capabilities(),
            properties,
            attribution: ATTRIBUTION.into(),
        },
        connections: vec![],
        next: None,
    })
}

/// The construction as one link: from its form to what it says.
fn unit() -> Result<ItemLink, String> {
    let parts = ["grammar", "past-simple-negative"];
    let dot = |end: &str| shared::dot(links::NAME, &[parts[0], parts[1], end]);
    let ends = [
        ("form", dot("form")?, shown(TEXT, FORMATION)),
        (
            "sense",
            dot("sense")?,
            shown(TEXT, "An ordinary past event did not happen"),
        ),
    ];
    shared::link(links::NAME, &parts, "grammar", ends, None)
}

pub(super) fn item() -> Result<Item, String> {
    let links = vec![unit()?];
    let main = shared::main_links(&links, &links::abilities()?);
    Ok(Item {
        item: Dot::parse(TARGET).map_err(|error| error.to_string())?,
        label: "grammar construction".into(),
        shown: shown(TEXT, "Past simple negative"),
        main: main.into_iter().collect(),
        links,
        more: false,
        listed: Some(Listed {
            kind: kind().id,
            scopes: Vec::new(),
            levels: Vec::new(),
        }),
        senses: vec![LexicalSense {
            heading: "Grammar".into(),
            labels: Vec::new(),
            definitions: vec![DETAIL.into()],
            notes: vec![
                format!("Formation: {FORMATION}"),
                "Mira did not fold the map yesterday.".into(),
                "We didn't move the desk on Monday.".into(),
                LIMITATIONS.into(),
            ],
        }],
        presentation: None,
        attribution: ATTRIBUTION.into(),
    })
}

fn task(name: &str) -> String {
    format!("{TARGET}/{name}")
}

/// Three questions about one link. Each cue gives the other end away.
pub(super) fn ask(request: &AskRequest) -> Result<AskPage, String> {
    if request.options.is_some() {
        return Err("The grammar unit has its own options".into());
    }
    let link = unit()?.link;
    let at = |name: &str| -> Result<LinkEnd, String> {
        Ok(LinkEnd {
            link: link.clone(),
            end: end(name)?,
        })
    };
    let (form, sense) = (at("form")?, at("sense")?);
    let both = || BTreeMap::from([(form.clone(), Share::All), (sense.clone(), Share::All)]);
    let option = |id: &str, label: &str| ChoiceOption {
        id: id.into(),
        label: label.into(),
    };
    let questions = [
        (
            "typed",
            &form,
            "Negative past formation",
            "Complete the negative past sentence with the missing words only: Mira ___ the map yesterday. (not / fold)",
            "did not fold / didn't fold",
            ResponseSpec::TypedText { max_bytes: 2048 },
        ),
        (
            "contrast",
            &sense,
            "Negative past contrast",
            "Choose the sentence saying the map-folding did not happen yesterday.",
            "Mira did not fold the map yesterday.",
            ResponseSpec::ChoiceId {
                options: vec![
                    option("1", "Mira did not fold the map yesterday."),
                    option("2", "Mira folded the map yesterday."),
                ],
            },
        ),
        (
            "recall",
            &form,
            "Construction recall",
            "Recall the construction for negating an ordinary past event, excluding be and modals.",
            "Use did not or didn't followed by the base verb.",
            ResponseSpec::SelfReport,
        ),
    ];
    let wanted = |link: &LinkEnd| request.links.is_empty() || request.links.contains(link);
    let asked = questions.into_iter().filter(|question| wanted(question.1));
    Ok(AskPage {
        questions: asked
            .map(|(name, link, label, cue, answer, response)| Question {
                task: task(name),
                cue: shown(TEXT, cue),
                answer: shown(TEXT, answer),
                parts: vec![AskedPart {
                    id: link.to_string(),
                    label: label.into(),
                    need: Need::Link(LinkUse {
                        of: link.clone(),
                        number: None,
                    }),
                }],
                gives: both()
                    .into_iter()
                    .filter(|(given, _)| given != link)
                    .collect(),
                reveals: both(),
                help: Vec::new(),
                response,
                attribution: ATTRIBUTION.into(),
                limitations: LIMITATIONS.into(),
            })
            .collect(),
        left_out: request
            .links
            .iter()
            .filter(|link| **link != form && **link != sense)
            .cloned()
            .collect(),
    })
}

/// `None`: not a question of this unit.
pub(super) fn check(request: &CheckRequest) -> Option<Result<CheckResult, String>> {
    let name = request.task.strip_prefix(TARGET)?.strip_prefix('/')?;
    let (asked, got, reason) = match (name, &request.response) {
        ("typed", Response::Made(made)) => {
            let text = made.iter().map(|part| part.v.as_str()).collect::<String>();
            let text = text.trim().to_ascii_lowercase();
            let (got, reason) = match text.as_str() {
                "did not fold" | "didn't fold" => (Got::Right, "right form"),
                "" => (Got::Wrong, "blank"),
                "did not folded" | "does not fold" => (Got::Wrong, "another form"),
                // Many other sentences are fine English. This unit cannot tell.
                _ => (Got::Unjudged, "not one of the known forms"),
            };
            ("form", got, reason)
        }
        ("contrast", Response::Chose { chosen, .. }) => match chosen.map(std::num::NonZeroU32::get)
        {
            Some(1) => ("sense", Got::Right, "right option"),
            Some(_) => ("sense", Got::Wrong, "another option"),
            None => ("sense", Got::Wrong, "no option"),
        },
        ("recall", _) => return Some(Err("The learner judges this question".into())),
        _ => return Some(Err("Not an answer to this question".into())),
    };
    Some(unit().map(|unit| CheckResult {
        parts: vec![CheckedPart {
            id: format!("{}>{asked}", unit.link),
            got,
            reason: reason.into(),
        }],
    }))
}
