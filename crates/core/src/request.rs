use crate::{AuthoredMediaId, MediaCaptureRequest};
use crate::{
    CaptureExclusion, MaterialCaptureBatch, MaterialCreate, MaterialEdit, MaterialId,
    MaterialQuery, PackageItem,
};
use crate::{InspectionTrigger, PackageInstallCommand, SubtitleDirection, ThemeDocument};
use serde::{Deserialize, Serialize};

/// How long a request without audio may be.
pub const REQUEST_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Request {
    Devices {
        command: crate::DeviceCommand,
    },
    Conversation {
        command: crate::ConversationCommand,
    },
    WatchTogether {
        command: crate::WatchTogetherCommand,
    },
    Speech {
        command: crate::SpeechCommand,
    },
    Exchange {
        command: crate::ExchangeCommand,
    },
    Backup {
        command: crate::BackupCommand,
    },
    ImagePage {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "pageIndex")]
        page_index: u32,
    },
    ImageReaderSettings {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    SaveImageReaderSettings {
        #[serde(rename = "sourceId")]
        source_id: String,
        settings: crate::ImageReaderSettings,
    },
    ImportImageCollection {
        paths: Vec<String>,
        title: String,
        #[serde(rename = "packageId")]
        package_id: String,
    },
    ImagePageLocation {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
    },
    PlanOcr {
        request: crate::OcrRequest,
    },
    OcrRecovery {
        request: crate::OcrRequest,
    },
    CompleteOcr {
        result: crate::OcrNativeResult,
    },
    CancelOcr {
        #[serde(rename = "requestId")]
        request_id: String,
    },
    ReadOcr {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
        #[serde(rename = "ocrRevision")]
        ocr_revision: Option<u32>,
    },
    OcrEvidence {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
        #[serde(rename = "ocrRevision")]
        ocr_revision: u32,
    },
    CorrectOcr {
        correction: crate::OcrCorrection,
    },
    AnalyzeOcr {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
        #[serde(rename = "ocrRevision")]
        ocr_revision: u32,
        #[serde(rename = "regionIds")]
        region_ids: Vec<String>,
    },
    PostprocessOcr {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
        #[serde(rename = "ocrRevision")]
        ocr_revision: u32,
    },
    /// What the learner chose or dropped, and so where it opens.
    WhatIs {
        paths: Vec<String>,
    },
    OpenDocument {
        path: String,
        #[serde(rename = "packageId")]
        package_id: String,
    },
    ResumeDocument {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    RecentDocuments,
    DocumentWindow {
        #[serde(rename = "sourceId")]
        source_id: String,
        position: Option<crate::DocumentPosition>,
    },
    /// The passages from a position on, or those before it: more than one window, for pages.
    DocumentPassages {
        #[serde(rename = "sourceId")]
        source_id: String,
        position: crate::DocumentPosition,
        before: bool,
    },
    DocumentContents {
        #[serde(rename = "sourceId")]
        source_id: String,
        after: Option<u32>,
    },
    SearchDocument {
        query: crate::DocumentSearchQuery,
    },
    ReturnSourceAnchor {
        anchor: crate::SourceAnchor,
    },
    CheckpointDocument {
        checkpoint: crate::DocumentCheckpoint,
    },
    SetDocumentLanguage {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "packageId")]
        package_id: String,
    },
    AnalyzeDocument {
        #[serde(rename = "sourceId")]
        source_id: String,
        position: Option<crate::DocumentPosition>,
    },
    DocumentResource {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "resourceId")]
        resource_id: String,
    },
    Review {
        command: crate::ReviewCommand,
    },
    ReviewSession {
        #[serde(rename = "sessionId")]
        session_id: crate::ReviewSessionId,
    },
    ReviewSessions,
    ReturnReviewSource {
        #[serde(rename = "sessionId")]
        session_id: crate::ReviewSessionId,
        #[serde(rename = "encounterId")]
        encounter_id: crate::ReviewEncounterId,
    },
    Snapshot,
    RecentSources,
    AvailablePackages,
    PlanMaterialMedia {
        request: MediaCaptureRequest,
    },
    MaterialMedia {
        id: AuthoredMediaId,
    },
    Materials {
        query: MaterialQuery,
    },
    Material {
        id: MaterialId,
    },
    MaterialProposals {
        query: crate::MaterialProposalQuery,
    },
    MaterialGeneration {
        id: crate::GenerationId,
    },
    MaterialGenerations {
        after: Option<crate::GenerationId>,
    },
    CollectMaterialGeneration {
        id: crate::GenerationId,
    },
    MaterialProposal {
        id: crate::MaterialProposalId,
    },
    SuggestMaterial {
        command: crate::MaterialSuggestion,
    },
    ReviewMaterialProposal {
        command: crate::MaterialProposalReview,
    },
    ReturnMaterialProposalSource {
        id: crate::MaterialProposalId,
    },
    CreateMaterial {
        command: MaterialCreate,
    },
    UpdateMaterial {
        command: MaterialEdit,
    },
    RemoveMaterial {
        command: crate::MaterialRemove,
    },
    MaterialBulk {
        command: crate::MaterialBulkCommand,
    },
    CaptureMaterials {
        batch: MaterialCaptureBatch,
    },
    MaterialEligibility {
        items: Vec<PackageItem>,
    },
    SetCaptureExclusion {
        command: CaptureExclusion,
    },
    ReturnMaterialSource {
        id: MaterialId,
    },
    OpenSource {
        path: String,
        #[serde(rename = "packageId")]
        package_id: String,
    },
    ResumeSource {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    AttachSubtitles {
        #[serde(rename = "sourceId")]
        source_id: String,
        path: String,
    },
    SourceWindow {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "positionMs")]
        position_ms: u32,
    },
    Transcript {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "afterIndex")]
        after_index: Option<u32>,
        query: String,
    },
    CuePosition {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "subtitleRevision")]
        subtitle_revision: String,
        #[serde(rename = "cueIndex")]
        cue_index: u32,
    },
    SetSubtitleOffset {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "offsetMs")]
        offset_ms: i32,
    },
    AlignSubtitleOffset {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "subtitleRevision")]
        subtitle_revision: String,
        #[serde(rename = "expectedOffsetRevision")]
        expected_offset_revision: u32,
        #[serde(rename = "positionMs")]
        position_ms: u32,
        direction: SubtitleDirection,
    },
    SetPlaybackRate {
        #[serde(rename = "sourceId")]
        source_id: String,
        rate: f64,
    },
    /// Lists the audio and subtitle tracks embedded in a source's media file.
    SourceTracks {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    /// Uses an embedded text subtitle track as the source's subtitles.
    AttachEmbeddedSubtitles {
        #[serde(rename = "sourceId")]
        source_id: String,
        number: u32,
    },
    /// Remembers which audio track (ordinal) plays; `None` plays the file's default.
    SetAudioTrack {
        #[serde(rename = "sourceId")]
        source_id: String,
        ordinal: Option<u32>,
    },
    SetInspectionTrigger {
        #[serde(rename = "sourceId")]
        source_id: String,
        trigger: InspectionTrigger,
    },
    SetSourceLanguage {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "packageId")]
        package_id: String,
    },
    SavePosition {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "positionMs")]
        position_ms: u32,
        #[serde(rename = "durationMs")]
        duration_ms: u32,
    },
    AnalyzeSource {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "positionMs")]
        position_ms: u32,
    },
    AnalyzeTranscript {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "afterIndex")]
        after_index: Option<u32>,
        query: String,
    },
    DescribeLanguage {
        #[serde(rename = "packageId")]
        package_id: String,
    },
    Collection {
        query: crate::CollectionQuery,
    },
    /// Explicitly refresh a Material view's existing native bookmark after edits.
    /// Ordinary Collection continuation remains revision-bound.
    RefreshMaterialCollection {
        query: crate::CollectionQuery,
    },
    CreateCollectionSelection {
        command: crate::CollectionSelectionCreate,
    },
    CollectionSelection {
        id: crate::CollectionSelectionId,
    },
    CollectionSelections,
    CollectionSelectionMembership {
        id: crate::CollectionSelectionId,
        #[serde(rename = "packageId")]
        package_id: Option<String>,
        list: crate::CollectionList,
        items: Vec<crate::CollectionItemId>,
    },
    CollectionSelectionPage {
        id: crate::CollectionSelectionId,
        after: Option<String>,
    },
    ReleaseCollectionSelection {
        id: crate::CollectionSelectionId,
    },
    PrepareCollection {
        command: crate::CollectionPreparationCommand,
    },
    CollectionPreparationStatus {
        #[serde(rename = "commandId")]
        command_id: Option<String>,
    },
    CancelCollectionPreparation {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    LookUp {
        met: crate::MetItem,
    },
    Tap {
        tap: crate::Tap,
    },
    Related {
        query: crate::RelatedQuery,
    },
    PrepareSourcePractice {
        #[serde(rename = "packageId")]
        package_id: String,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        items: Vec<crate::SourceItem>,
    },
    PrepareWordSync {
        query: crate::WordSyncQuery,
    },
    Managed {
        action: crate::ManagedAction,
    },
    PlanGoals,
    StorageUsage,
    Progress {
        query: crate::ProgressQuery,
    },
    /// Waits a moment for the next change of the topic after this many. Without a number it answers
    /// at once with how many there were.
    NextChange {
        topic: crate::Topic,
        after: Option<u32>,
    },
    /// Waits a moment until what may be asked is worked out.
    LearnerReady,
    /// How likely each link is managed now, in the same order.
    LinkChances {
        query: crate::LinkChanceQuery,
    },
    Learning,
    LearningDecision {
        #[serde(rename = "packageId")]
        package_id: String,
        #[serde(rename = "outcomeId")]
        outcome_id: Option<String>,
    },
    SavePlanGoal {
        command: crate::PlanGoalSave,
    },
    RemovePlanGoal {
        #[serde(rename = "commandId")]
        command_id: String,
        #[serde(rename = "packageId")]
        package_id: String,
        #[serde(rename = "outcomeId")]
        outcome_id: String,
    },
    /// Passive inspection of a saved or draft scope; it records nothing.
    PlanCoverage {
        goal: crate::PlanGoal,
    },
    PrepareAssessment {
        query: crate::AssessmentQuery,
    },
    AssessmentResult {
        #[serde(rename = "sessionId")]
        session_id: crate::ReviewSessionId,
    },
    PreviewMaterialPractice {
        #[serde(rename = "materialId")]
        material_id: crate::MaterialId,
        #[serde(rename = "materialRevision")]
        material_revision: u32,
    },
    InspectItems {
        #[serde(rename = "sourceId")]
        source_id: String,
        #[serde(rename = "subtitleRevision")]
        subtitle_revision: String,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        /// The words as the text gave them: the form that stands there decides the meaning.
        words: Vec<crate::Candidate>,
    },
    /// Nearby meanings for a bounded set of words, independent of any source window.
    ItemSummaries {
        #[serde(rename = "packageId")]
        package_id: String,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        words: Vec<crate::Candidate>,
    },
    Evidence {
        query: crate::EvidenceQuery,
    },
    Meet {
        meeting: crate::MeetingReport,
    },
    /// A meeting that goes on, as far as it went. `Meet` with the same command ends it.
    KeepMeeting {
        meeting: crate::MeetingReport,
    },
    /// Saves the meetings that were still going on when the app was last ended.
    SaveKeptMeetings,
    SaveTheme {
        document: ThemeDocument,
        #[serde(rename = "expectedRevision")]
        expected_revision: u32,
        #[serde(rename = "commandId")]
        command_id: String,
    },
    SaveInlineLevelScale {
        #[serde(rename = "scaleId")]
        scale_id: Option<String>,
        /// Return to the active language's own scale; `scale_id` must then be null.
        #[serde(rename = "languageDefault", default)]
        language_default: bool,
        #[serde(rename = "expectedRevision")]
        expected_revision: u32,
        #[serde(rename = "commandId")]
        command_id: String,
    },
    /// The language is chosen by its package, which must be installed.
    ChooseLearningLanguage {
        #[serde(rename = "packageId")]
        package_id: String,
    },
    /// Without a language the interface follows the system.
    ChooseInterfaceLanguage {
        language: Option<String>,
    },
    ShowPageRail {
        shown: bool,
    },
    ShowWordMark {
        environment: crate::Environment,
        mark: crate::WordMark,
        shown: bool,
    },
    /// What went wrong outside Rust, for the log. It is answered with a failure and its number.
    KeepFailure {
        sentence: String,
    },
    SaveStarCollapse {
        collapse: crate::StarCollapse,
        #[serde(rename = "expectedRevision")]
        expected_revision: u32,
        #[serde(rename = "commandId")]
        command_id: String,
    },
    InstallPackage {
        command: PackageInstallCommand,
    },
    PackageInstallStatus {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    CurrentPackageInstall,
    /// Uninstalls a downloaded language package. Learner data stays; its sources report the
    /// package as not installed until it is installed again.
    RemovePackage {
        #[serde(rename = "packageId")]
        package_id: String,
    },
    CancelPackageInstall {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    InvokePlugin {
        #[serde(rename = "packageId")]
        package_id: String,
        capability: String,
        #[cfg_attr(feature = "typescript", ts(type = "unknown"))]
        input: serde_json::Value,
    },
}

impl Request {
    pub const fn byte_limit(&self) -> usize {
        match self {
            Self::Speech {
                command: crate::SpeechCommand::Transcribe { .. },
            } => crate::SPEECH_MESSAGE_BYTES,
            _ => REQUEST_BYTES,
        }
    }
}
