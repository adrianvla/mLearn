//! Package task and executed-validation wire contracts; no linguistic grading in core.
use crate::history::{Choice, LinkEnd, Response, Shown, WritingTag};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    num::NonZeroU32,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskError {
    Contract,
    Response,
}

impl fmt::Display for TaskError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Contract => "Unsupported or invalid learning task contract",
            Self::Response => "Response does not match the admitted learning task",
        })
    }
}

impl std::error::Error for TaskError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ChoiceOption {
    pub id: String,
    pub label: String,
    /// The writing of the label. Missing: the package claims none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub writing: Option<WritingTag>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ResponseSpec {
    SelfReport,
    TypedText {
        #[serde(rename = "maxBytes")]
        max_bytes: u32,
    },
    ChoiceId {
        options: Vec<ChoiceOption>,
    },
}

impl ResponseSpec {
    /// Check the bounded response shape without deciding linguistic correctness.
    ///
    /// # Errors
    /// Returns [`TaskError::Contract`] for an unusable response specification.
    pub fn validate(&self) -> Result<(), TaskError> {
        let valid = match self {
            Self::SelfReport => true,
            Self::TypedText { max_bytes } => (1..=2048).contains(max_bytes),
            Self::ChoiceId { options } => {
                let mut ids = BTreeSet::new();
                (2..=8).contains(&options.len())
                    && options.iter().all(|option| {
                        bounded(&option.id, 256)
                            && bounded(&option.label, 2048)
                            && ids.insert(&option.id)
                    })
            }
        };
        valid.then_some(()).ok_or(TaskError::Contract)
    }

    #[must_use]
    pub fn has_option(&self, id: &str) -> bool {
        match self {
            Self::ChoiceId { options } => options.iter().any(|option| option.id == id),
            Self::SelfReport | Self::TypedText { .. } => false,
        }
    }
}

/// Raw learner input. Normalization and correctness belong to the selected package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TaskResponse {
    TypedText { text: String },
    ChoiceId { id: String },
}

impl TaskResponse {
    /// Accept only input supported by the immutable admitted response specification.
    ///
    /// # Errors
    /// Returns an error for malformed specifications, mismatched kinds or out-of-bound input.
    pub fn validate(&self, specification: &ResponseSpec) -> Result<(), TaskError> {
        specification.validate()?;
        let valid = match (self, specification) {
            (Self::TypedText { text }, ResponseSpec::TypedText { max_bytes }) => {
                u32::try_from(text.len()).is_ok_and(|bytes| bytes <= *max_bytes)
            }
            (Self::ChoiceId { id }, ResponseSpec::ChoiceId { .. }) => specification.has_option(id),
            (Self::TypedText { .. }, ResponseSpec::SelfReport | ResponseSpec::ChoiceId { .. })
            | (Self::ChoiceId { .. }, ResponseSpec::SelfReport | ResponseSpec::TypedText { .. }) => {
                false
            }
        };
        valid.then_some(()).ok_or(TaskError::Response)
    }

    /// The same response as the history keeps it and as the package judges it.
    #[must_use]
    pub fn given(&self, task: &TaskContract) -> Option<Response> {
        let text = |value: &str| Shown {
            ch: "text".into(),
            v: value.into(),
            span: None,
            writing: None,
        };
        match (self, &task.response_spec) {
            (Self::TypedText { text: typed }, _) => {
                let made = Some(typed).filter(|typed| !typed.is_empty());
                Some(Response::Made(made.map(|typed| text(typed)).into_iter().collect()))
            }
            (Self::ChoiceId { id }, ResponseSpec::ChoiceId { options }) => {
                let at = options.iter().position(|option| option.id == *id)?;
                Some(Response::Chose {
                    options: options
                        .iter()
                        .map(|option| Choice {
                            shown: Shown {
                                writing: option.writing.clone(),
                                ..text(&option.label)
                            },
                            link: task.stands_for.get(&option.id).cloned(),
                        })
                        .collect(),
                    chosen: NonZeroU32::new(u32::try_from(at).ok()? + 1),
                })
            }
            (Self::ChoiceId { .. }, _) => None,
        }
    }
}

/// Answer-bearing rules remain private to the package, not in this descriptor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct TaskContract {
    pub response_spec: ResponseSpec,
    /// The package's own name for the question. Its check takes it back.
    pub question: String,
    /// Knowledge disclosed by revealing the answer, including related task directions.
    pub solution_gives_away: Vec<LinkEnd>,
    /// The link each option belongs to, by the name of the option. It is never shown with the
    /// question, because it tells which option is right.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "typescript", ts(skip))]
    pub stands_for: BTreeMap<String, LinkEnd>,
    pub attribution: String,
    pub limitations: String,
}

impl TaskContract {
    /// Check what the app keeps of a package question.
    ///
    /// # Errors
    /// Returns [`TaskError::Contract`] for a missing, misleading or unbounded descriptor.
    pub fn validate(&self) -> Result<(), TaskError> {
        self.response_spec.validate()?;
        let mut disclosed = BTreeSet::new();
        let disclosure_valid = self.solution_gives_away.len() <= 512
            && self.solution_gives_away.iter().all(|link| disclosed.insert(link));
        (bounded(&self.question, 16_384)
            && disclosure_valid
            && self.stands_for.keys().all(|id| self.response_spec.has_option(id))
            && bounded(&self.attribution, 4096)
            && bounded(&self.limitations, 4096))
        .then_some(())
        .ok_or(TaskError::Contract)
    }
}

/// A checked choice task for one target: its alternatives come from the same
/// declared list, and the seed fixes the option order for this attempt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ChoiceRequest {
    pub seed: u32,
    pub distractors: Vec<String>,
}

/// Platform-independent seeded mixing (FNV-1a salt, splitmix64 finalizer), so a
/// choice draw and its option order replay exactly on every host.
#[must_use]
pub fn choice_mix(seed: u32, salt: &str, step: u64) -> u64 {
    let salt = salt.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
    });
    let mut z = (u64::from(seed) ^ salt)
        .wrapping_add(step)
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn bounded(value: &str, maximum: usize) -> bool {
    !value.is_empty() && value.len() <= maximum
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn historical_submit_bytes_remain_unchanged_without_a_capture() {
        // Given the original machine-consumed command used by durable receipt hashes.
        let original = r#"{"kind":"submit","mutation":{"commandId":"c","sessionId":"s","expectedRevision":1},"response":{"encounterId":"e","grades":[{"targetId":"answer","quality":"fluent","way":"remembered","easy":false}]}}"#;
        // When the extended protocol parses and reserializes historical self-report.
        let command: crate::ReviewCommand = serde_json::from_str(original).unwrap();
        let restored = serde_json::to_string(&command).unwrap();
        // Then absent capture metadata cannot invalidate previously committed retries.
        assert_eq!(restored, original);
    }

    #[test]
    fn responses_preserve_raw_utf8_and_enforce_the_admitted_shape() {
        // Given raw input at the byte limit and a two-option task.
        let raw = format!("{}\u{e9}", " \u{e9}".repeat(682));
        let response = TaskResponse::TypedText { text: raw.clone() };
        let choices = ResponseSpec::ChoiceId {
            options: vec![
                ChoiceOption {
                    id: "a".into(),
                    label: "First".into(),
                    writing: None,
                },
                ChoiceOption {
                    id: "b".into(),
                    label: "Second".into(),
                    writing: None,
                },
            ],
        };
        // When parsing and checking actual learner input.
        let restored: TaskResponse =
            serde_json::from_value(serde_json::to_value(&response).unwrap()).unwrap();
        let valid = restored.validate(&ResponseSpec::TypedText { max_bytes: 2048 });
        let wrong_kind = restored.validate(&choices);
        let unknown_choice = TaskResponse::ChoiceId { id: "other".into() }.validate(&choices);
        let oversized = TaskResponse::TypedText {
            text: format!("{raw}x"),
        }
        .validate(&ResponseSpec::TypedText { max_bytes: 2048 });
        // Then no normalization or unsupported answer can cross the boundary.
        assert_eq!(restored, TaskResponse::TypedText { text: raw });
        assert!(valid.is_ok());
        assert_eq!(wrong_kind, Err(TaskError::Response));
        assert_eq!(unknown_choice, Err(TaskError::Response));
        assert_eq!(oversized, Err(TaskError::Response));
        assert!(
            serde_json::from_value::<TaskResponse>(json!({
                "kind":"typed_text","text":"answer","accepted":true
            }))
            .is_err(),
            "Learner responses cannot supply validator outcomes"
        );
    }

    #[test]
    fn answer_disclosure_is_required_bounded_and_unique() {
        // Given a self-report task with explicit answer disclosure.
        let key = json!("pkg:grammar/one>form");
        let valid = json!({
            "responseSpec":{"kind":"self_report"},"question":"one",
            "solutionGivesAway":[key.clone()],
            "attribution":"Original package content","limitations":"Self-report only"
        });
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("solutionGivesAway");
        let mut duplicate = valid.clone();
        duplicate["solutionGivesAway"] = json!([key.clone(), key.clone()]);
        let mut oversized = valid.clone();
        oversized["solutionGivesAway"] = json!(vec![key; 65]);
        let mut empty_identity = valid.clone();
        empty_identity["solutionGivesAway"][0] = json!("pkg:grammar/one");
        // When admitting wire descriptors.
        let accepted: Vec<_> = [valid, missing, duplicate, oversized, empty_identity]
            .into_iter()
            .map(|value| {
                serde_json::from_value::<TaskContract>(value)
                    .is_ok_and(|task| task.validate().is_ok())
            })
            .collect();
        // Then missing metadata cannot silently imply independent recall.
        assert_eq!(accepted, vec![true, false, false, false, false]);
    }
}
