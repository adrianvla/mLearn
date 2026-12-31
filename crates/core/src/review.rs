//! Native-owned Review admission, exposure and retrospective self-report.
use crate::{
    AuthoredMediaId, CollectionSelectionId, KnowledgeKey, MaterialId, SourceAnchor,
    history::{LinkEnd, WritingTag},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

macro_rules! identity {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(transparent)]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name(pub String);
    };
}
identity!(ReviewSessionId);
identity!(ReviewEncounterId);
identity!(ReviewWorkId);
identity!(ReviewCaptureId);

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AttemptQuality {
    Missed,
    Struggled,
    Fluent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ResponseMethod {
    Remembered,
    WorkedOut,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewDirection {
    Written,
    Focused,
    Audio,
}

record!(ReviewTarget {
    id: String,
    label: String,
    mnemonic: Option<String>,
    /// What this part tests, and the ability that link stands for, if it stands for one.
    link: LinkEnd,
    ability: Option<String>
});

record!(
    /// A stretch of a text, in bytes, that is in a writing the package named.
    Written {
        from: u32,
        to: u32,
        writing: WritingTag,
    }
);

record!(ReviewProbe {
    id: String,
    contract_version: u32,
    direction: ReviewDirection,
    cue: String,
    /// The writing of the cue. Missing: nobody claims any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    cue_writing: Option<WritingTag>,
    answer: String,
    /// The parts of the answer in a named writing. The rest, such as a meaning, claims none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<Written>>"))]
    answer_writing: Vec<Written>,
    targets: Vec<ReviewTarget>,
    supplied: Vec<LinkEnd>,
    required_media: Option<AuthoredMediaId>
});

impl ReviewProbe {
    /// Whether it can be asked fairly: whole, within bounds, and testing nothing it gives away.
    #[must_use]
    pub fn is_fair(&self) -> bool {
        if self.contract_version != 1
            || self.id.is_empty()
            || self.id.len() > 256
            || self.cue.is_empty()
            || self.cue.len() > 16_384
            || self.answer.is_empty()
            || self.answer.len() > 16_384
            || self.targets.is_empty()
            || self.targets.len() > 32
            || self.supplied.len() > 512
            || self
                .answer_writing
                .iter()
                .any(|part| self.answer.get(part.from as usize..part.to as usize).is_none())
        {
            return false;
        }
        match self.direction {
            ReviewDirection::Audio if self.required_media.is_none() => return false,
            ReviewDirection::Written | ReviewDirection::Focused
                if self.required_media.is_some() =>
            {
                return false;
            }
            _ => {}
        }
        if self
            .required_media
            .as_ref()
            .is_some_and(|id| id.0.is_empty())
        {
            return false;
        }
        let mut row_ids = BTreeSet::new();
        let mut tested = BTreeSet::new();
        for target in &self.targets {
            if target.id.is_empty()
                || target.id.len() > 256
                || target.label.is_empty()
                || target.label.len() > 256
                || !row_ids.insert(&target.id)
            {
                return false;
            }
            if !tested.insert(&target.link)
                || self.supplied.contains(&target.link)
                || target.ability.as_ref().is_some_and(String::is_empty)
            {
                return false;
            }
        }
        true
    }
}

record!(AuthoredPracticePreview {
    material_id: MaterialId,
    material_revision: u32,
    package_revision: String,
    fingerprint: String,
    probes: Vec<ReviewProbe>
});

/// Bind authoring admission to the package's exact private probe projection.
/// Only the digest, never these answers, belongs in an active session's mode.
pub fn authored_probe_fingerprint(probes: &[ReviewProbe]) -> Result<String, serde_json::Error> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(probes)?)))
}

/// An authored revision and a canonical package target have different identities.
/// Flattening retains the existing Material wire shape and persisted admissions.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewSubject {
    Material {
        #[serde(rename = "materialId")]
        material_id: MaterialId,
        #[serde(rename = "materialRevision")]
        material_revision: u32,
    },
    Target {
        #[serde(rename = "targetId")]
        target_id: String,
    },
}

impl ReviewSubject {
    #[must_use]
    pub fn material(&self) -> Option<(&MaterialId, u32)> {
        match self {
            Self::Material {
                material_id,
                material_revision,
            } => Some((material_id, *material_revision)),
            Self::Target { .. } => None,
        }
    }
}

// Private resumable content. Never returned as the question projection.
record!(ReviewAdmission {
    work_id: ReviewWorkId,
    #[serde(flatten)]
    #[cfg_attr(feature = "typescript", ts(flatten))]
    subject: ReviewSubject,
    package_id: String,
    package_version: String,
    package_revision: String,
    /// The item of the package it asks about, if it is about one.
    item: Option<String>,
    probe: ReviewProbe,
    source: Option<SourceAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    task: Option<crate::TaskContract>,
    /// What the links it asks about mean, for the history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(skip))]
    meant: Vec<crate::history::Event>
});

impl ReviewAdmission {
    /// The name the predictor, Progress and assignments still use for what a part tests.
    #[must_use]
    pub fn listed_key(&self, target: &ReviewTarget) -> Option<KnowledgeKey> {
        let item = match &self.subject {
            ReviewSubject::Target { target_id } => Some(target_id),
            ReviewSubject::Material { .. } => self.item.as_ref(),
        };
        Some(KnowledgeKey {
            package_id: self.package_id.clone(),
            target_id: item?.clone(),
            capability: target.ability.clone()?,
        })
    }
}

// The question projection never contains validator rules or results.
record!(ReviewTask {
    response_spec: crate::ResponseSpec,
    attribution: String,
    limitations: String
});

record!(ReviewCapture {
    id: ReviewCaptureId,
    response: crate::TaskResponse,
    conditions: ReviewConditions,
    feedback: Option<crate::package::CheckResult>
});

record!(PracticeItem {
    material_id: MaterialId,
    source: Option<SourceAnchor>
});

record!(TargetPracticeItem {
    package_id: String,
    package_revision: String,
    target_id: String,
    capabilities: Vec<String>,
    source: Option<SourceAnchor>
});

record!(SourcePracticeTarget {
    target_id: String,
    source: SourceAnchor
});

record!(CalibrationQuery {
    package_id: String,
    capability: String,
    filter: crate::CollectionFilter,
    limit: u32
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewMode {
    Continuous {
        /// Only what belongs to this language. Missing: everything the learner has.
        #[serde(default, rename = "packageId", skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        package_id: Option<String>,
    },
    Finite {
        limit: u32,
        #[serde(default, rename = "packageId", skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        package_id: Option<String>,
    },
    Practice {
        items: Vec<PracticeItem>,
    },
    TargetPractice {
        items: Vec<TargetPracticeItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        assistance: Option<Vec<ReviewAssistance>>,
    },
    CollectionPractice {
        #[serde(rename = "selectionId")]
        selection_id: CollectionSelectionId,
        capabilities: Vec<String>,
    },
    Calibration {
        query: CalibrationQuery,
        items: Vec<TargetPracticeItem>,
    },
    /// A fixed, closed-book draw from a package blueprint; the queue never changes.
    Assessment {
        query: crate::AssessmentQuery,
        sections: Vec<crate::AssessmentDraw>,
    },
    AuthoredPractice {
        #[serde(rename = "materialId")]
        material_id: MaterialId,
        #[serde(rename = "materialRevision")]
        material_revision: u32,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        fingerprint: String,
    },
}

impl ReviewMode {
    #[must_use]
    pub const fn is_scheduled(&self) -> bool {
        match self {
            Self::Continuous { .. } | Self::Finite { .. } => true,
            Self::Practice { .. }
            | Self::TargetPractice { .. }
            | Self::CollectionPractice { .. }
            | Self::Calibration { .. }
            | Self::Assessment { .. }
            | Self::AuthoredPractice { .. } => false,
        }
    }

    /// The language it stays in, if it was told one.
    #[must_use]
    pub const fn language(&self) -> Option<&String> {
        match self {
            Self::Continuous { package_id } | Self::Finite { package_id, .. } => {
                package_id.as_ref()
            }
            Self::Practice { .. }
            | Self::TargetPractice { .. }
            | Self::CollectionPractice { .. }
            | Self::Calibration { .. }
            | Self::Assessment { .. }
            | Self::AuthoredPractice { .. } => None,
        }
    }

    /// Every drawn assessment item in queue order.
    #[must_use]
    pub fn assessment_items(sections: &[crate::AssessmentDraw]) -> Vec<TargetPracticeItem> {
        sections
            .iter()
            .flat_map(|draw| draw.items.iter().cloned())
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewSessionState {
    Active,
    Paused,
    Complete,
    Unavailable,
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewDelivery {
    NotRequired,
    Pending,
    Started,
    Completed,
    Interrupted,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewAssistance {
    Inspector,
    Source,
    PriorDisclosure,
    RepeatedExposure,
}

record!(ReviewConditions {
    revealed: bool,
    exposure_count: u32,
    assistance: Vec<ReviewAssistance>,
    delivery: ReviewDelivery
});

// Answer is absent until Reveal is durably committed, including accessibility.
record!(ReviewEncounter {
    id: ReviewEncounterId,
    work_id: ReviewWorkId,
    #[serde(flatten)]
    #[cfg_attr(feature = "typescript", ts(flatten))]
    subject: ReviewSubject,
    package_id: String,
    package_version: String,
    package_revision: String,
    probe_id: String,
    probe_contract_version: u32,
    direction: ReviewDirection,
    cue: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    cue_writing: Option<WritingTag>,
    answer: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<Written>>"))]
    answer_writing: Vec<Written>,
    targets: Vec<ReviewTarget>,
    supplied: Vec<LinkEnd>,
    required_media: Option<AuthoredMediaId>,
    source: Option<SourceAnchor>,
    conditions: ReviewConditions,
    correction: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    task: Option<ReviewTask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    capture: Option<ReviewCapture>,
    /// While an answer is corrected: what it counts as now. It is read from the history for
    /// every reply and never stored with the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    kept: Option<Vec<ReviewGrade>>
});

/// Why Review has nothing to ask.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewEnd {
    NothingHelps,
    /// Something would help, but it was in front of the learner a moment ago.
    JustSeen,
}

record!(ReviewSession {
    id: ReviewSessionId,
    revision: u32,
    mode: ReviewMode,
    state: ReviewSessionState,
    completed: u32,
    total: Option<u32>,
    encounter: Option<ReviewEncounter>,
    can_undo: bool,
    message: Option<String>,
    /// Asked beside the next card, and gone once it is answered or passed over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    mix_up: Option<crate::MixUpQuestion>,
    /// Missing while it goes on, and if the learner ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    end: Option<ReviewEnd>
});

record!(ReviewStart {
    command_id: String,
    session_id: ReviewSessionId,
    mode: ReviewMode
});

record!(ReviewMutation {
    command_id: String,
    session_id: ReviewSessionId,
    expected_revision: u32
});

record!(ReviewGrade {
    target_id: String,
    quality: Option<AttemptQuality>,
    method: ResponseMethod,
    easy: bool
});

record!(ReviewResponse {
    encounter_id: ReviewEncounterId,
    grades: Vec<ReviewGrade>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    capture_id: Option<ReviewCaptureId>,
    /// Missing if nobody saw how long it took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    ms: Option<crate::history::Timing>,
    /// The writings this device drew in their own letter shapes. One it has no font for is not here,
    /// and the history claims nothing about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<WritingTag>>"))]
    drawn: Vec<WritingTag>,
});

/// Command identity covers the complete operation and payload, not just its ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ReviewCommand {
    Start {
        start: ReviewStart,
    },
    Next {
        mutation: ReviewMutation,
    },
    Stop {
        mutation: ReviewMutation,
    },
    Reveal {
        mutation: ReviewMutation,
        #[serde(rename = "encounterId")]
        encounter_id: ReviewEncounterId,
        /// As in an answer, for what the solution shows.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<WritingTag>>"))]
        drawn: Vec<WritingTag>,
    },
    Delivery {
        mutation: ReviewMutation,
        #[serde(rename = "encounterId")]
        encounter_id: ReviewEncounterId,
        delivery: ReviewDelivery,
    },
    Assistance {
        mutation: ReviewMutation,
        #[serde(rename = "encounterId")]
        encounter_id: ReviewEncounterId,
        assistance: ReviewAssistance,
    },
    CaptureResponse {
        mutation: ReviewMutation,
        #[serde(rename = "encounterId")]
        encounter_id: ReviewEncounterId,
        response: crate::TaskResponse,
    },
    Submit {
        mutation: ReviewMutation,
        response: ReviewResponse,
    },
    Undo {
        mutation: ReviewMutation,
    },
    Correct {
        mutation: ReviewMutation,
        response: ReviewResponse,
    },
    MixUp {
        mutation: ReviewMutation,
        answer: crate::MixUpAnswer,
    },
    Pause {
        mutation: ReviewMutation,
    },
    Resume {
        mutation: ReviewMutation,
    },
}

record!(ReviewCommit {
    command_id: String,
    committed_revision: u32,
    session: ReviewSession
});

#[cfg(test)]
mod tests {
    use super::*;

    fn link(ability: &str) -> LinkEnd {
        LinkEnd::parse(&format!("third.party:target/{ability}>end")).unwrap()
    }

    fn probe() -> ReviewProbe {
        ReviewProbe {
            id: "package-written-meaning".into(),
            contract_version: 1,
            direction: ReviewDirection::Written,
            cue: "word".into(),
            answer: "definition".into(),
            targets: vec![ReviewTarget {
                id: "meaning-row".into(),
                label: "Meaning".into(),
                mnemonic: Some("m".into()),
                link: link("meaning"),
                ability: Some("package.meaning".into()),
            }],
            supplied: vec![link("written")],
            required_media: None,
            cue_writing: None,
            answer_writing: Vec::new(),
        }
    }

    #[test]
    fn supplied_answers_cannot_be_tested_as_recall() {
        let mut candidate = probe();
        assert!(candidate.is_fair());
        candidate.supplied.push(link("meaning"));
        assert!(!candidate.is_fair());
    }

    #[test]
    fn listening_requires_real_media_and_keeps_distinct_capabilities() {
        let mut candidate = probe();
        candidate.direction = ReviewDirection::Audio;
        assert!(!candidate.is_fair());
        candidate.required_media = Some(AuthoredMediaId("authored-audio".into()));
        candidate.targets[0].link = link("listening");
        assert!(candidate.is_fair());
        candidate.supplied.push(link("listening"));
        assert!(!candidate.is_fair());
    }

    #[test]
    fn a_link_that_stands_for_no_ability_can_be_tested() {
        let mut candidate = probe();
        candidate.targets[0].ability = None;
        assert!(candidate.is_fair());
        candidate.targets.push(candidate.targets[0].clone());
        assert!(!candidate.is_fair());
    }
}
