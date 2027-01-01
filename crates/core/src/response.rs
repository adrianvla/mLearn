use crate::{
    AnalysisBatch, CuePosition, DictionaryBatch, DictionaryResult, PackageInstallStatus,
    PackageSummary, Snapshot, SourceRecord, SourceWindow, TranscriptPage,
};
use crate::{
    Material, MaterialCaptureResult, MaterialEligibility, MaterialPage, MaterialWriteResult,
    SourceAnchor,
};
use crate::{MaterialMediaLocation, MediaCapturePlan};
use serde::{Deserialize, Serialize};

/// How long a response without audio may be.
pub const RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Response {
    Devices {
        status: crate::DeviceStatus,
    },
    ViewPreferences {
        preferences: crate::ViewPreferences,
    },
    Related {
        page: Box<crate::RelatedPage>,
    },
    Collection {
        result: crate::CollectionResult,
    },
    DocumentSearch {
        page: crate::DocumentSearchPage,
    },
    CollectionSelection {
        selection: crate::CollectionSelection,
    },
    CollectionSelections {
        selections: Vec<crate::CollectionSelection>,
    },
    CollectionSelectionMembership {
        id: crate::CollectionSelectionId,
        items: Vec<crate::CollectionSelectionMembership>,
    },
    CollectionSelectionPage {
        id: crate::CollectionSelectionId,
        page: crate::CollectionSelectionPage,
    },
    CollectionSelectionReleased {
        id: crate::CollectionSelectionId,
    },
    CollectionPreparation {
        status: Option<crate::CollectionPreparationStatus>,
    },
    Conversation {
        result: crate::ConversationResult,
    },
    WatchTogether {
        session: Option<crate::WatchTogetherSession>,
    },
    Speech {
        result: crate::SpeechResult,
    },
    Exchange {
        result: crate::ExchangeResult,
    },
    Backup {
        result: crate::BackupResult,
    },
    ConversationMaterialSource {
        conversation: crate::Conversation,
        message: crate::ConversationMessage,
        anchor: SourceAnchor,
    },
    ImagePage {
        page: crate::ImagePageDescriptor,
    },
    ImageReaderSettings {
        #[serde(rename = "sourceId")]
        source_id: String,
        settings: crate::ImageReaderSettings,
    },
    ImagePageLocation {
        location: crate::ImagePageLocation,
    },
    OcrPlan {
        plan: crate::OcrPlan,
    },
    OcrPage {
        page: crate::OcrPage,
    },
    OcrCached {
        page: Option<crate::OcrPage>,
    },
    OcrRecovery {
        recovery: crate::OcrRecovery,
    },
    OcrCancelled {
        #[serde(rename = "requestId")]
        request_id: String,
    },
    OcrEvidence {
        evidence: crate::OcrEvidence,
    },
    OcrAnalysis {
        batch: crate::OcrAnalysisBatch,
    },
    ImageMaterialSource {
        window: crate::DocumentWindow,
        page: crate::OcrPage,
        anchor: SourceAnchor,
    },
    Document {
        window: crate::DocumentWindow,
    },
    Documents {
        sources: Vec<crate::DocumentRecord>,
    },
    DocumentContents {
        page: crate::DocumentContentsPage,
    },
    DocumentAnalysis {
        batch: crate::DocumentAnalysisBatch,
    },
    DocumentResource {
        location: crate::DocumentResourceLocation,
    },
    DocumentMaterialSource {
        window: crate::DocumentWindow,
        anchor: SourceAnchor,
    },
    Review {
        commit: crate::ReviewCommit,
    },
    ReviewSession {
        session: crate::ReviewSession,
    },
    ReviewSessions {
        sessions: Vec<crate::ReviewSession>,
    },
    MaterialMediaPlan {
        plan: MediaCapturePlan,
    },
    MaterialMedia {
        location: MaterialMediaLocation,
    },
    Materials {
        page: MaterialPage,
    },
    Material {
        material: Material,
    },
    MaterialProposals {
        page: crate::MaterialProposalPage,
    },
    MaterialGeneration {
        report: crate::MaterialGenerationReport,
    },
    MaterialGenerations {
        page: crate::MaterialGenerationPage,
    },
    MaterialProposal {
        proposal: crate::MaterialProposal,
    },
    MaterialProposalReviewed {
        receipt: crate::MaterialProposalReceipt,
    },
    MaterialWritten {
        outcome: MaterialWriteResult,
    },
    MaterialRemoved {
        outcome: crate::MaterialRemoval,
    },
    MaterialBulkStatus {
        status: crate::MaterialBulkStatus,
    },
    MaterialBulkJobs {
        jobs: Vec<crate::MaterialBulkStatus>,
    },
    MaterialBulkReleased {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    MaterialBulkPage {
        #[serde(rename = "commandId")]
        command_id: String,
        page: crate::MaterialBulkPage,
    },
    MaterialCaptured {
        results: Vec<MaterialCaptureResult>,
    },
    MaterialEligibility {
        items: Vec<MaterialEligibility>,
    },
    CaptureExclusionChanged {
        item: MaterialEligibility,
    },
    MaterialSource {
        window: SourceWindow,
        anchor: SourceAnchor,
    },
    Snapshot {
        snapshot: Snapshot,
    },
    FileKind {
        kind: crate::FileKind,
    },
    Sources {
        sources: Vec<SourceRecord>,
    },
    Packages {
        packages: Vec<PackageSummary>,
    },
    Source {
        window: SourceWindow,
    },
    Transcript {
        page: TranscriptPage,
    },
    CuePosition {
        position: CuePosition,
    },
    PositionSaved,
    Analysis {
        batch: AnalysisBatch,
    },
    Language {
        description: Box<crate::package::Description>,
    },
    Item {
        item: Box<crate::KnownItem>,
    },
    Dictionary {
        batch: DictionaryBatch,
    },
    ItemSummaries {
        #[serde(rename = "packageId")]
        package_id: String,
        #[serde(rename = "packageRevision")]
        package_revision: String,
        items: Vec<DictionaryResult>,
    },
    SourcePractice {
        items: Vec<crate::ItemPracticeItem>,
    },
    WordSync {
        items: Vec<crate::ItemPracticeItem>,
    },
    Managed {
        accounts: Vec<crate::ManagedAccount>,
    },
    PlanGoals {
        goals: Vec<crate::PlanGoal>,
    },
    StorageUsage {
        categories: Vec<crate::StorageUsage>,
    },
    Progress {
        page: crate::ProgressPage,
    },
    Change {
        topic: crate::Topic,
        count: u32,
    },
    LearnerReady {
        ready: bool,
    },
    /// Missing: still getting ready.
    LinkChances {
        chances: Option<Vec<crate::LinkChance>>,
    },
    /// Missing: still getting ready.
    Learning {
        report: Option<crate::LearningReport>,
    },
    LearningDecision {
        decision: crate::LearningDecision,
    },
    PlanGoal {
        goal: crate::PlanGoal,
    },
    PlanCoverage {
        coverage: crate::ScopeCoverage,
    },
    Assessment {
        sections: Vec<crate::AssessmentDraw>,
    },
    AssessmentResult {
        result: crate::AssessmentResult,
    },
    MaterialPracticePreview {
        preview: crate::MaterialPracticePreview,
    },
    Evidence {
        page: crate::EvidencePage,
    },
    Met,
    Saved {
        revision: u32,
    },
    Installed {
        package: PackageSummary,
    },
    MediaTracks {
        #[serde(rename = "sourceId")]
        source_id: String,
        tracks: Vec<crate::MediaTrack>,
    },
    PackageRemoved {
        #[serde(rename = "packageId")]
        package_id: String,
    },
    PackageInstallStatus {
        status: Option<PackageInstallStatus>,
    },
    PluginResult {
        #[cfg_attr(feature = "typescript", ts(type = "unknown"))]
        output: serde_json::Value,
    },
    Error {
        failure: crate::Failure,
        /// Until every place reads the kind.
        code: String,
    },
}

impl Response {
    pub const fn byte_limit(&self) -> usize {
        match self {
            Self::Speech {
                result: crate::SpeechResult::Audio { .. },
            } => crate::SPEECH_MESSAGE_BYTES,
            _ => RESPONSE_BYTES,
        }
    }
}
