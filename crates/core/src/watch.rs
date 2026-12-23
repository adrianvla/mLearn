//! Bounded source/linguistic protocol. Offsets are UTF-8 bytes into untouched cue text.
use serde::{Deserialize, Serialize};
macro_rules! model { ($name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
 #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
 #[serde(rename_all="camelCase")]
 #[cfg_attr(feature="typescript", derive(ts_rs::TS))]
 pub struct $name { $($(#[$attr])* pub $field: $ty),* }
}; }
fn normal_rate() -> f64 {
    1.0
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum InspectionTrigger {
    #[default]
    Click,
    Immediate,
    Delayed,
    Modifier,
}
/// What an attached subtitle file carries that the product does not reproduce; only its text and timing are used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SubtitleLimitation {
    Styling,
    Positioning,
    Effects,
}
/// Audio or subtitles carried inside the media file itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum MediaTrackKind {
    Audio,
    Subtitles,
}
/// Whether an embedded track can be used, and if not, why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TrackAvailability {
    Available,
    /// Subtitles stored as pictures; they cannot become text cues.
    ImageSubtitles,
    UnsupportedCodec,
}
// `ordinal` counts tracks of the same kind in file order (the player's track index);
// `number` is the container's track identity used to extract it.
model!(MediaTrack { kind:MediaTrackKind,ordinal:u32,number:u32,language:Option<String>,name:Option<String>,default:bool,availability:TrackAvailability });
model!(SourceRecord { id:String,title:String,media_path:String,media_revision:String,subtitle_path:Option<String>,subtitle_revision:Option<String>,package_id:String,package_version:String,position_ms:u32,duration_ms:u32,#[serde(default)] subtitle_offset_ms:i32,#[serde(default)] subtitle_offset_revision:u32,#[serde(default="normal_rate")] playback_rate:f64,#[serde(default)] inspection_trigger:InspectionTrigger,#[serde(default)] subtitle_limitations:Vec<SubtitleLimitation>,#[serde(default)] audio_track:Option<u32> });
model!(Cue {
    index: u32,
    start_ms: u32,
    end_ms: u32,
    text: String
});
model!(SourceWindow { source:SourceRecord,cues:Vec<Cue>,total_cues:u32 });
model!(CuePosition {
    source_id: String,
    subtitle_revision: String,
    cue_index: u32,
    position_ms: u32
});
model!(TranscriptPage { source_id:String,subtitle_revision:String,cues:Vec<Cue>,next_index:Option<u32> });
model!(Capability {
    id: String,
    label: String
});
model!(LevelScale {
    id: String,
    label: String,
    attribution: String
});
model!(InlineLevel {
    scale_id: String,
    level: String,
    label: String,
    rank: u32,
    attribution: String
});
// A package's default word coloring. Each layer names a presentation property
// whose color it contributes: "contour" (the word's pronunciation contour) or
// "label:<id prefix>" (a declared label) or "property:<id prefix>" (a declared
// property). Layer colors blend by weight; Knowledge
// a learner has shown fades the blend toward the neutral text color by
// `known_fade`; `ink` is the share of the blend kept in the final text color.
model!(TextColorLayer {
    property: String,
    weight: f64
});
model!(TextColoring { layers:Vec<TextColorLayer>,known_fade:f64,ink:f64 });
model!(LanguageDescription { language:String,label:String,capabilities:Vec<Capability>,annotation_capability:String,attribution:String,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] level_scales:Option<Vec<LevelScale>>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] text_coloring:Option<TextColoring>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] catalog:Option<crate::CollectionDescription> });
// Packages own linguistic meaning. These bounded display values contain neither
// executable layout nor a core-maintained inventory of language-specific features.
model!(ReadingSpan {
    start: u32,
    end: u32,
    text: String,
    attribution: String,
    #[serde(default,skip_serializing_if="Option::is_none")]
    #[cfg_attr(feature="typescript",ts(optional))]
    base: Option<String>
});
model!(LinguisticLabel { id:String,label:String,color:Option<String>,attribution:String });
model!(ContourUnit {
    text: String,
    height: f64
});
model!(PronunciationContour { id:String,reading:String,units:Vec<ContourUnit>,following_height:Option<f64>,label:String,color:Option<String>,attribution:String });
// `properties` classify a word for coloring (such as part of speech) and are not shown as labels.
model!(LinguisticPresentation { readings:Vec<ReadingSpan>,labels:Vec<LinguisticLabel>,contours:Vec<PronunciationContour>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] levels:Option<Vec<InlineLevel>>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] properties:Option<Vec<LinguisticLabel>> });
// `text` stays the exact source slice; `display_text` omits authored reading notation.
// One item a word can be, the form and sound that are there, and the link its colour stands for.
model!(FoundWord { item:crate::history::Dot,seen:Vec<crate::history::Dot>,link:Option<crate::history::LinkEnd> });
model!(AnalyzedToken { start:u32,end:u32,text:String,words:Vec<FoundWord>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] display_text:Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] presentation:Option<LinguisticPresentation>,#[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] nearby_meaning:Option<bool> });
model!(CueAnalysis { cue:Cue,tokens:Vec<AnalyzedToken> });
model!(AnalysisBatch { source_id:String,subtitle_revision:String,package_id:String,package_version:String,package_revision:String,cues:Vec<CueAnalysis>,annotations:Vec<OccurrenceKnowledge> });
model!(LexicalSense { heading:String,labels:Vec<String>,definitions:Vec<String>,notes:Vec<String> });
// Absent structured detail remains readable for already installed ABI-v1 packages.
model!(LexicalEntry { target_id:String,headword:String,reading:Option<String>,part_of_speech:String,definition:String,summary:Option<String>,senses:Option<Vec<LexicalSense>>,attribution:String,capabilities:Vec<Capability>,#[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] presentation:Option<LinguisticPresentation> });
model!(KnowledgeKey {
    package_id: String,
    target_id: String,
    capability: String
});
// `imported` is another store's basis for this target, kept apart from v3 claims and evidence.
model!(KnowledgeProjection { key:KnowledgeKey,claim:Option<bool>,assessed:Option<bool>,prediction:Option<f64>,revision:u32,status:String,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] imported:Option<crate::ImportedKnowledge> });
model!(KnowledgeEvidenceCursor {
    identity: String,
    before: u32,
    revision: u32
});
model!(KnowledgeEvidenceQuery { key:KnowledgeKey,after:Option<KnowledgeEvidenceCursor> });
// One row is one capability on one physical attempt. Correction replaces that
// row; inactive Undo rows are visible provenance, not current assessment.
model!(KnowledgeObservation {
    sequence:u32,
    attempt_id:crate::ReviewAttemptId,
    session_id:crate::ReviewSessionId,
    encounter_id:crate::ReviewEncounterId,
    active:bool,
    #[cfg_attr(feature="typescript",ts(type="number"))]
    created_at:i64,
    #[serde(flatten)]
    #[cfg_attr(feature="typescript",ts(flatten))]
    subject:crate::ReviewSubject,
    package_version:String,
    package_revision:String,
    probe_id:String,
    probe_contract_version:u32,
    direction:crate::ReviewDirection,
    conditions:crate::ReviewConditions,
    grade:crate::ReviewGrade,
    assessed:Option<bool>,
    practice:bool,
    #[serde(default,skip_serializing_if="Option::is_none")]
    #[cfg_attr(feature="typescript",ts(optional))]
    purpose:Option<crate::ReviewPurpose>,
    source:Option<crate::SourceAnchor>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    #[cfg_attr(feature="typescript",ts(optional))]
    capture:Option<crate::ReviewCapture>
});
// Projection is the same shared native projection, not a renderer aggregate.
// Current assessment comes from the latest qualifying self-report or captured
// package validation, with the measurement method retained in its observation.
// Claims override displayed status; prediction remains absent until a real
// predictor exists. Claim timestamps/history are not retained.
model!(KnowledgeEvidencePage {
    projection:KnowledgeProjection,
    claim_revision:Option<u32>,
    assessed_attempt:Option<crate::ReviewAttemptId>,
    observations:Vec<KnowledgeObservation>,
    next:Option<KnowledgeEvidenceCursor>
});
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AggregateClaim {
    Unavailable,
    Untracked,
    ClaimedKnown,
    ClaimedUnknown,
    Mixed,
}
model!(TargetKnowledge { projections:Vec<KnowledgeProjection>,claim:AggregateClaim });
model!(LexicalSummary { target_id:String,headword:String,reading:Option<String>,summary:String,presentation:Option<LinguisticPresentation> });
impl From<&crate::package::Item> for LexicalSummary {
    fn from(item: &crate::package::Item) -> Self {
        let shown = |at: usize| item.shown.get(at).map(|shown| shown.v.clone());
        let meaning = item.senses.first().map(|sense| sense.definitions.join("; "));
        Self {
            target_id: item.item.to_string(),
            headword: shown(0).unwrap_or_default(),
            reading: shown(1),
            summary: meaning.unwrap_or_default().chars().take(512).collect(),
            presentation: item.presentation.clone(),
        }
    }
}
impl From<LexicalEntry> for LexicalSummary {
    fn from(entry: LexicalEntry) -> Self {
        let summary = entry
            .summary
            .as_deref()
            .unwrap_or(&entry.definition)
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(512)
            .collect();
        Self {
            target_id: entry.target_id,
            headword: entry.headword,
            reading: entry.reading,
            summary,
            presentation: entry.presentation,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum DictionaryResult {
    Available {
        summary: LexicalSummary,
    },
    Unavailable {
        #[serde(rename = "targetId")]
        target_id: String,
        message: String,
    },
}
model!(DictionaryBatch { source_id:String,subtitle_revision:String,package_id:String,package_version:String,package_revision:String,items:Vec<DictionaryResult> });
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SubtitleDirection {
    Previous,
    Next,
}
model!(OccurrenceKnowledge {
    cue_index: u32,
    token_start: u32,
    status: String
});
model!(ClaimChange { key:KnowledgeKey,claim:Option<bool>,command_id:String });
