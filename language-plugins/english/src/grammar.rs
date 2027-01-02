//! Original mLearn instructional content, distributed under the repository LICENSE.
//! Reference facts are attributed separately; no curriculum or level is asserted.
use super::PACKAGE;
use super::links::{self, WRITING};
use mlearn_core::{
    ChoiceOption, Example, LinguisticLabel, Meaning, ResponseSpec,
    history::{Dot, Got, LinkEnd, LinkUse, Need, Response, Scaffold, ScaffoldKind, Share},
    package::{
        AskPage, AskRequest, AskedPart, CheckRequest, CheckResult, CheckedPart, Fact, Item,
        ItemLink, Listed, Question, QuestionLimit,
    },
};
use mlearn_language_sdk::links::{self as shared, TEXT, end, written};
use std::collections::BTreeMap;

pub(super) const TARGET: &str = "org.mlearn.english:grammar/past-simple-negative";
pub(super) const ATTRIBUTION: &str = "Original mLearn instructional content (OmO, 2026-10-31); repository LICENSE. Not an external curriculum.";
const LIMITATIONS: &str = "One finite cloze and one visible sentence contrast, not general grammaticality or competence. Excludes be, modals and negative questions. No official level or efficacy claim.";
const DETAIL: &str = "For an ordinary past event, use did not or didn't followed by the base verb. This unit excludes be, modals and negative questions.";
const FORMATION: &str = "subject + did not / didn't + base verb";
const REFERENCE: &str = "British Council LearnEnglish Teens, Past simple - irregular verbs; formation fact only, not source of the original examples or tasks. https://learnenglishteens.britishcouncil.org/grammar/a1-a2-grammar/past-simple-irregular-verbs";

pub(super) fn kind() -> LinguisticLabel {
    LinguisticLabel {
        id: format!("{PACKAGE}:grammar"),
        label: "Grammar".into(),
        color: None,
        attribution: ATTRIBUTION.into(),
    }
}

fn example(text: &str, construction: (u32, u32)) -> Example {
    Example {
        text: text.to_owned(),
        word: vec![construction],
        means: None,
        by: None,
    }
}

/// The construction as one link: from its form to what it says.
fn unit() -> Result<ItemLink, String> {
    let parts = ["grammar", "past-simple-negative"];
    let dot = |end: &str| shared::dot(links::NAME, &[parts[0], parts[1], end]);
    let ends = [
        ("form", dot("form")?, written(WRITING, TEXT, FORMATION)),
        (
            "sense",
            dot("sense")?,
            written(WRITING, TEXT, "An ordinary past event did not happen"),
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
        shown: written(WRITING, TEXT, "Past simple negative"),
        main: main.into_iter().collect(),
        links,
        more: false,
        listed: Some(Listed {
            kind: kind().id,
            scopes: Vec::new(),
            levels: Vec::new(),
            unasked: Vec::new(),
        }),
        senses: vec![Meaning {
            dot: shared::dot(links::NAME, &["grammar", "past-simple-negative", "sense"])?,
            heading: "Grammar".into(),
            labels: Vec::new(),
            texts: vec![DETAIL.into()],
            examples: vec![
                example("Mira did not fold the map yesterday.", (5, 17)),
                example("We didn't move the desk on Monday.", (3, 14)),
            ],
            notes: vec![format!("Formation: {FORMATION}"), LIMITATIONS.into()],
            language: WRITING.to_owned(),
            from: None,
        }],
        presentation: None,
        facts: vec![Fact {
            label: "Formation reference".into(),
            values: vec![REFERENCE.into()],
            attribution: REFERENCE.into(),
        }],
        not_studied: false,
        per_million: None,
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
    let unit = unit()?;
    let link = unit.link.clone();
    let at = |name: &str| -> Result<LinkEnd, String> {
        Ok(LinkEnd {
            link: link.clone(),
            end: end(name)?,
        })
    };
    let (form, sense) = (at("form")?, at("sense")?);
    let abilities = links::abilities()?;
    let both = || BTreeMap::from([(form.clone(), Share::All), (sense.clone(), Share::All)]);
    let option = |id: &str, label: &str| ChoiceOption {
        id: id.into(),
        label: label.into(),
        writing: shared::writing(WRITING).ok(),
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
                cue: written(WRITING, TEXT, cue),
                answer: written(WRITING, TEXT, answer),
                parts: vec![AskedPart {
                    id: link.to_string(),
                    label: label.into(),
                    ability: abilities
                        .iter()
                        .find(|ability| ability.kind == "grammar" && ability.end == link.end)
                        .map(|ability| ability.id.clone()),
                    need: Need::Link(LinkUse {
                        of: link.clone(),
                        number: None,
                    }),
                }],
                links: vec![unit.clone()],
                scaffolds: vec![
                    Scaffold {
                        kind: ScaffoldKind::Cue,
                        gives: both()
                            .into_iter()
                            .filter(|(given, _)| given != link)
                            .collect(),
                    },
                    Scaffold {
                        kind: ScaffoldKind::Solution,
                        gives: both(),
                    },
                ],
                offered: Vec::new(),
                // The other sentence is wrong and belongs to nothing else that is asked.
                stands_for: match &response {
                    ResponseSpec::ChoiceId { .. } => [("1".into(), link.clone())].into(),
                    ResponseSpec::SelfReport | ResponseSpec::TypedText { .. } => BTreeMap::new(),
                },
                response,
                attribution: ATTRIBUTION.into(),
                limit: QuestionLimit::OneExample,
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
    let (asked, got) = match (name, &request.response) {
        ("typed", Response::Made(made)) => {
            let text = made.iter().map(|part| part.v.as_str()).collect::<String>();
            let text = text.trim().to_ascii_lowercase();
            let got = match text.as_str() {
                "did not fold" | "didn't fold" => Got::Right,
                "" | "did not folded" | "does not fold" => Got::Wrong,
                // Many other sentences are fine English. This unit cannot tell.
                _ => Got::Unjudged,
            };
            ("form", got)
        }
        ("contrast", Response::Chose { chosen, .. }) => match chosen.map(std::num::NonZeroU32::get)
        {
            Some(1) => ("sense", Got::Right),
            _ => ("sense", Got::Wrong),
        },
        ("recall", _) => return Some(Err("The learner judges this question".into())),
        _ => return Some(Err("Not an answer to this question".into())),
    };
    Some(unit().map(|unit| CheckResult {
        parts: vec![CheckedPart {
            id: format!("{}>{asked}", unit.link),
            got,
        }],
    }))
}
