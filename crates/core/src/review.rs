//! Native-owned Review admission, what was shown, and retrospective self-report.
use crate::{
    AuthoredMediaId, CollectionSelectionId, KnowledgeKey, MaterialId, SourceAnchor,
    history::{LinkEnd, ScaffoldKind, Way, WritingTag},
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
pub enum ReviewDirection {
    Written,
    Focused,
    Audio,
}

record!(AskedPart {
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

record!(ReviewQuestion {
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
    parts: Vec<AskedPart>,
    given_away: Vec<LinkEnd>,
    required_media: Option<AuthoredMediaId>
});

impl ReviewQuestion {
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
            || self.parts.is_empty()
            || self.parts.len() > 32
            || self.given_away.len() > 512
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
        for part in &self.parts {
            if part.id.is_empty()
                || part.id.len() > 256
                || part.label.is_empty()
                || part.label.len() > 256
                || !row_ids.insert(&part.id)
            {
                return false;
            }
            if !tested.insert(&part.link)
                || self.given_away.contains(&part.link)
                || part.ability.as_ref().is_some_and(String::is_empty)
            {
                return false;
            }
        }
        true
    }
}

record!(MaterialPracticePreview {
    material_id: MaterialId,
    material_revision: u32,
    package_revision: String,
    fingerprint: String,
    questions: Vec<ReviewQuestion>
});

/// Bind authoring admission to the package's exact private question projection.
/// Only the digest, never these answers, belongs in an active session's mode.
pub fn questions_fingerprint(questions: &[ReviewQuestion]) -> Result<String, serde_json::Error> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(questions)?)))
}

/// An authored revision and an item of a package have different identities.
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
    Item {
        #[serde(rename = "itemId")]
        item_id: String,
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
            Self::Item { .. } => None,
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
    question: ReviewQuestion,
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
    pub fn listed_key(&self, part: &AskedPart) -> Option<KnowledgeKey> {
        let item = match &self.subject {
            ReviewSubject::Item { item_id } => Some(item_id),
            ReviewSubject::Material { .. } => self.item.as_ref(),
        };
        Some(KnowledgeKey {
            package_id: self.package_id.clone(),
            item_id: item?.clone(),
            ability: part.ability.clone()?,
        })
    }
}

// The question projection never contains validator rules or results.
record!(ReviewTask {
    response_spec: crate::ResponseSpec,
    attribution: String,
    limit: crate::package::QuestionLimit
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

record!(ItemPracticeItem {
    package_id: String,
    package_revision: String,
    item_id: String,
    abilities: Vec<String>,
    source: Option<SourceAnchor>,
    /// The link that stands for its one ability, if another meaning than the first is meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    link: Option<crate::history::LinkEnd>
});

record!(SourceItem {
    item_id: String,
    source: SourceAnchor
});

record!(WordSyncQuery {
    package_id: String,
    ability: String,
    filter: crate::CollectionFilter,
    limit: u32
});

/// Who chooses what a session asks. Only the first two are Review, where the app does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SessionMode {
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
    ItemPractice {
        items: Vec<ItemPracticeItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        scaffolds: Option<Vec<ScaffoldKind>>,
    },
    CollectionPractice {
        #[serde(rename = "selectionId")]
        selection_id: CollectionSelectionId,
        abilities: Vec<String>,
    },
    WordSync {
        query: WordSyncQuery,
        items: Vec<ItemPracticeItem>,
    },
    /// A fixed, closed-book draw from a package blueprint; the queue never changes.
    Assessment {
        query: crate::AssessmentQuery,
        sections: Vec<crate::AssessmentDraw>,
    },
    MaterialPractice {
        #[serde(rename = "materialId")]
        material_id: MaterialId,
        #[serde(rename = "materialRevision")]
        material_revision: u32,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        fingerprint: String,
    },
}

impl SessionMode {
    #[must_use]
    pub const fn is_chosen(&self) -> bool {
        match self {
            Self::Continuous { .. } | Self::Finite { .. } => true,
            Self::Practice { .. }
            | Self::ItemPractice { .. }
            | Self::CollectionPractice { .. }
            | Self::WordSync { .. }
            | Self::Assessment { .. }
            | Self::MaterialPractice { .. } => false,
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
            | Self::ItemPractice { .. }
            | Self::CollectionPractice { .. }
            | Self::WordSync { .. }
            | Self::Assessment { .. }
            | Self::MaterialPractice { .. } => None,
        }
    }

    /// Every drawn assessment item in queue order.
    #[must_use]
    pub fn assessment_items(sections: &[crate::AssessmentDraw]) -> Vec<ItemPracticeItem> {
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

record!(ReviewConditions {
    revealed: bool,
    times_shown: u32,
    scaffolds: Vec<ScaffoldKind>,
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
    question_id: String,
    question_contract_version: u32,
    direction: ReviewDirection,
    cue: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    cue_writing: Option<WritingTag>,
    answer: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<Written>>"))]
    answer_writing: Vec<Written>,
    parts: Vec<AskedPart>,
    given_away: Vec<LinkEnd>,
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
    /// every reply and never stored with the question.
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
    /// What was missed in this session had its tries and rests until another day.
    MissedRests,
    /// What was missed in this session comes again once something else was asked.
    MissedWaits,
}

record!(ReviewSession {
    id: ReviewSessionId,
    revision: u32,
    mode: SessionMode,
    state: ReviewSessionState,
    completed: u32,
    total: Option<u32>,
    encounter: Option<ReviewEncounter>,
    can_undo: bool,
    /// Asked beside the next question, and gone once it is answered or passed over.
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
    mode: SessionMode
});

record!(ReviewMutation {
    command_id: String,
    session_id: ReviewSessionId,
    expected_revision: u32
});

record!(ReviewGrade {
    part_id: String,
    quality: Option<AttemptQuality>,
    way: Way,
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
    /// Something the learner opened while the question stood there.
    Scaffold {
        mutation: ReviewMutation,
        #[serde(rename = "encounterId")]
        encounter_id: ReviewEncounterId,
        scaffold: ScaffoldKind,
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

    fn question() -> ReviewQuestion {
        ReviewQuestion {
            id: "package-written-meaning".into(),
            contract_version: 1,
            direction: ReviewDirection::Written,
            cue: "word".into(),
            answer: "definition".into(),
            parts: vec![AskedPart {
                id: "meaning-row".into(),
                label: "Meaning".into(),
                mnemonic: Some("m".into()),
                link: link("meaning"),
                ability: Some("package.meaning".into()),
            }],
            given_away: vec![link("written")],
            required_media: None,
            cue_writing: None,
            answer_writing: Vec::new(),
        }
    }

    #[test]
    fn answers_that_are_given_away_cannot_be_tested_as_recall() {
        let mut candidate = question();
        assert!(candidate.is_fair());
        candidate.given_away.push(link("meaning"));
        assert!(!candidate.is_fair());
    }

    #[test]
    fn listening_requires_real_media_and_keeps_distinct_abilities() {
        let mut candidate = question();
        candidate.direction = ReviewDirection::Audio;
        assert!(!candidate.is_fair());
        candidate.required_media = Some(AuthoredMediaId("authored-audio".into()));
        candidate.parts[0].link = link("listening");
        assert!(candidate.is_fair());
        candidate.given_away.push(link("listening"));
        assert!(!candidate.is_fair());
    }

    #[test]
    fn a_link_that_stands_for_no_ability_can_be_tested() {
        let mut candidate = question();
        candidate.parts[0].ability = None;
        assert!(candidate.is_fair());
        candidate.parts.push(candidate.parts[0].clone());
        assert!(!candidate.is_fair());
    }
}
