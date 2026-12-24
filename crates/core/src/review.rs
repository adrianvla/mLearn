//! Native-owned Review admission, exposure and retrospective self-report.
use crate::{
    history::LinkEnd, AuthoredMediaId, CollectionSelectionId, KnowledgeKey, MaterialId,
    SourceAnchor,
};
use serde::{Deserialize, Serialize};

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
    ($name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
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

record!(ReviewProbe {
    id: String,
    contract_version: u32,
    direction: ReviewDirection,
    cue: String,
    answer: String,
    targets: Vec<ReviewTarget>,
    supplied: Vec<LinkEnd>,
    required_media: Option<AuthoredMediaId>
});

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
    scheduler_version: u32,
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
    Continuous,
    Finite {
        limit: u32,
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
            Self::Continuous | Self::Finite { .. } => true,
            Self::Practice { .. }
            | Self::TargetPractice { .. }
            | Self::CollectionPractice { .. }
            | Self::Calibration { .. }
            | Self::Assessment { .. }
            | Self::AuthoredPractice { .. } => false,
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
    answer: Option<String>,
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

record!(ReviewSession {
    id: ReviewSessionId,
    revision: u32,
    mode: ReviewMode,
    state: ReviewSessionState,
    completed: u32,
    total: Option<u32>,
    encounter: Option<ReviewEncounter>,
    can_undo: bool,
    message: Option<String>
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

record!(ReviewSchedule {
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    due_at: i64,
    interval_seconds: u32,
    revision: u32
});

record!(ReviewDueMaterial {
    material: crate::Material,
    schedules: Vec<(String, ReviewSchedule)>
});
