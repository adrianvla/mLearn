use super::{
    super::{characters, hiragana, inspect_entry, PACKAGE},
    composition::{compose, Content},
};
use mlearn_core::LexicalEntry;
use mlearn_language_sdk::{
    learning::{
        tasks::{
            ChoiceOption, ChoiceRequest, PackageTask, ResponseSpec, TaskContract, TaskInput,
            TaskOutput, TaskResponse, ValidationInput, ValidationOutcome, ValidationOutput,
            ValidationResult,
        },
        KnowledgeKey, ReviewDirection,
    },
    serde_json::{self, Value},
};
use std::rc::Rc;

const CHOICE_VALIDATOR: &str = "written-form-choice";
const CHOICE_ROW: &str = "spelling";

fn lexical(
    target_id: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<LexicalEntry, String> {
    let value = if target_id.starts_with("kanjidic:") {
        characters::inspect(target_id, lookup)?
    } else {
        let sequence = target_id
            .strip_prefix("jmdict:")
            .filter(|seq| {
                !seq.is_empty() && seq.len() <= 10 && seq.bytes().all(|byte| byte.is_ascii_digit())
            })
            .ok_or("Unknown Japanese target identity")?;
        inspect_entry(
            target_id,
            lookup(&format!("entry/{sequence}"))?.ok_or("JMdict entry not found")?,
            &|key| lookup(key).map(|value| value.map(Rc::new)),
        )?
        .0
    };
    serde_json::from_value(value).map_err(|error| error.to_string())
}

// The task identity carries everything the validator needs to re-derive the answer.
fn choice_id(target: &str, choice: &ChoiceRequest) -> String {
    format!(
        "choice/{}/{target}/{}",
        choice.seed,
        choice.distractors.join("+")
    )
}

fn parse_choice_id(id: &str) -> Option<(String, ChoiceRequest)> {
    let mut parts = id.strip_prefix("choice/")?.splitn(3, '/');
    let seed = parts.next()?.parse().ok()?;
    let target = parts.next()?.to_owned();
    let distractors = parts.next()?.split('+').map(str::to_owned).collect();
    Some((target, ChoiceRequest { seed, distractors }))
}

/// Recognition of the written form, checked: the cue is the meaning and the options
/// are written forms of words from the same declared list.
fn choose(
    mut task: PackageTask,
    target: &str,
    choice: &ChoiceRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<PackageTask, String> {
    if task.probe.direction != ReviewDirection::Focused
        || task.probe.targets.iter().any(|row| row.id != CHOICE_ROW)
    {
        return Err("A checked choice covers written recognition only".into());
    }
    let mut labels = choice
        .distractors
        .iter()
        .map(|id| lexical(id, lookup).map(|entry| entry.headword))
        .collect::<Result<Vec<_>, _>>()?;
    labels.insert(
        choice.answer_position(target),
        lexical(target, lookup)?.headword,
    );
    task.probe.id = choice_id(target, choice);
    task.task.response_spec = ResponseSpec::ChoiceId {
        options: labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| ChoiceOption {
                id: (index + 1).to_string(),
                label,
            })
            .collect(),
    };
    task.task.validator_id = Some(CHOICE_VALIDATOR.into());
    task.task.limitations = "Choose the written form for the meaning. The other options are words from the same list; the package checks the choice. Recognizing a form among four is easier than recalling it.".into();
    task.task.validate().map_err(|error| error.to_string())?;
    Ok(task)
}

pub(crate) fn validate(
    value: Value,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Value, String> {
    let input: ValidationInput =
        serde_json::from_value(value).map_err(|error| error.to_string())?;
    input.validate(PACKAGE).map_err(|error| error.to_string())?;
    let (target, choice) = parse_choice_id(&input.task_id)
        .filter(|_| input.validator_id == CHOICE_VALIDATOR && input.task_revision == 1)
        .ok_or("Unknown Japanese checked task")?;
    // Re-derive the admitted options through generation rather than trusting the response.
    let request = TaskInput {
        contract_version: 2,
        package_id: PACKAGE.into(),
        package_revision: input.package_revision.clone(),
        target_id: target.clone(),
        eligible_keys: vec![KnowledgeKey {
            package_id: PACKAGE.into(),
            target_id: target.clone(),
            capability: format!("{PACKAGE}:{CHOICE_ROW}"),
        }],
        choice: Some(choice.clone()),
    };
    let generated: TaskOutput = serde_json::from_value(generate(
        serde_json::to_value(request).map_err(|error| error.to_string())?,
        lookup,
    )?)
    .map_err(|error| error.to_string())?;
    let [task] = generated.tasks.as_slice() else {
        return Err("Unknown Japanese checked task".into());
    };
    input
        .response
        .validate(&task.task.response_spec)
        .map_err(|error| error.to_string())?;
    let TaskResponse::ChoiceId { id } = &input.response else {
        return Err("A checked choice takes one option".into());
    };
    let (result, reason) = if *id == (choice.answer_position(&target) + 1).to_string() {
        (ValidationResult::Accepted, "choice_match")
    } else {
        (ValidationResult::Rejected, "choice_mismatch")
    };
    let output = ValidationOutput {
        contract_version: 1,
        task_id: input.task_id.clone(),
        task_revision: input.task_revision,
        validator_id: input.validator_id.clone(),
        outcomes: vec![ValidationOutcome {
            target_id: CHOICE_ROW.into(),
            result,
            reason: reason.into(),
        }],
    };
    output
        .validate(&input, &[CHOICE_ROW])
        .map_err(|error| error.to_string())?;
    serde_json::to_value(output).map_err(|error| error.to_string())
}

pub(crate) fn generate(
    value: Value,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Value, String> {
    let input: TaskInput = serde_json::from_value(value).map_err(|error| error.to_string())?;
    input.validate(PACKAGE).map_err(|error| error.to_string())?;
    let entry = lexical(&input.target_id, lookup)?;
    if input.eligible_keys.iter().any(|key| {
        !entry
            .capabilities
            .iter()
            .any(|capability| capability.id == key.capability)
            || key.capability == format!("{PACKAGE}:listening")
    }) {
        return Err(
            "Unsupported Japanese lexical direction; canonical tasks have no bound audio".into(),
        );
    }
    let mut tasks = Vec::new();
    let mut tested = std::collections::BTreeSet::new();
    for mut probe in compose(Content {
        target_id: Some(&entry.target_id),
        phrase: &entry.headword,
        reading: entry.reading.as_deref().unwrap_or(""),
        meaning: &entry.definition,
        media: &[],
        capabilities: Some(&entry.capabilities),
    }) {
        // Record the entire revealed answer before narrowing the tested rows.
        let answer_supplied = [
            (
                "spelling",
                !entry.headword.is_empty() && probe.answer.contains(&entry.headword),
            ),
            (
                "reading",
                entry.reading.as_ref().is_some_and(|reading| {
                    reading.split(" / ").any(|value| {
                        !value.trim().is_empty()
                            && hiragana(&probe.answer).contains(&hiragana(value))
                    })
                }),
            ),
            (
                "meaning",
                !entry.definition.trim().is_empty()
                    && probe.answer.contains(entry.definition.trim()),
            ),
        ]
        .into_iter()
        .filter(|(capability, present)| {
            *present
                && entry
                    .capabilities
                    .iter()
                    .any(|value| value.id == format!("{PACKAGE}:{capability}"))
        })
        .map(|(capability, _)| KnowledgeKey {
            package_id: PACKAGE.into(),
            target_id: entry.target_id.clone(),
            capability: format!("{PACKAGE}:{capability}"),
        })
        .collect();
        // Choose one suitable cue per admitted key without hiding answer disclosures.
        probe.targets.retain(|row| {
            row.key.as_ref().is_some_and(|key| {
                input.eligible_keys.contains(key) && tested.insert(key.capability.clone())
            })
        });
        if probe.targets.is_empty() {
            continue;
        }
        let task = TaskContract {
            revision: 1,
            response_spec: ResponseSpec::SelfReport,
            validator_id: None,
            answer_supplied,
            attribution: entry.attribution.clone(),
            limitations: "Dictionary associations, not contextual sense or reading disambiguation; alternative readings and restricted senses remain as published by inspection. Retrospective self-report only; no objective grading, handwriting, pronunciation assessment or bound audio. Written cues disclose the headword and any visible reading; focused cues disclose the definition. Answer disclosure includes untested associations shown on reveal.".into(),
        };
        task.validate().map_err(|error| error.to_string())?;
        tasks.push(PackageTask { probe, task });
    }
    if input.eligible_keys.iter().any(|key| {
        !tasks.iter().any(|task| {
            task.probe
                .targets
                .iter()
                .any(|row| row.key.as_ref() == Some(key))
        })
    }) {
        return Err(
            "Requested Japanese lexical direction is unavailable without disclosing its answer"
                .into(),
        );
    }
    if let Some(choice) = &input.choice {
        let [task] = <[PackageTask; 1]>::try_from(tasks)
            .map_err(|_| "A checked choice covers one task direction")?;
        tasks = vec![choose(task, &input.target_id, choice, lookup)?];
    }
    serde_json::to_value(TaskOutput {
        contract_version: 2,
        tasks,
    })
    .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "review_task_tests.rs"]
mod tests;
