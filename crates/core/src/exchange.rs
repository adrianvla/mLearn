//! Exchange with other stores: Anki packages, mLearn archives and a live Anki peer.
//! Imported records keep their origin; imported review history is external observation, never
//! v3 Review evidence, and nothing missing from a source is invented.
use crate::MaterialId;
use serde::{Deserialize, Serialize};

/// Archive bounds shared by every importer.
pub const EXCHANGE_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const EXCHANGE_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
pub const EXCHANGE_EXPANDED_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const EXCHANGE_ENTRIES: usize = 50_000;
pub const EXCHANGE_RATIO: u64 = 200;
pub const EXCHANGE_ITEMS: usize = 100_000;
pub const EXCHANGE_CHUNK: u32 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ExchangeFormat {
    /// A versioned v3 Material archive.
    MlearnArchive,
    /// Anki: a legacy-layout (schema 11) deck or collection package, or a live peer.
    Anki,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ExchangeExportFormat {
    MlearnArchive,
    AnkiPackage,
    AnkiCollection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ExchangeIssueReason {
    /// A source field or record kind that has no v3 owner; kept with the origin, not interpreted.
    Unmapped,
    /// Media named by an item is absent from the source.
    MissingMedia,
    /// The item is malformed or exceeds a bound.
    Invalid,
    /// Both the peer and this profile changed the item since it was last exchanged.
    Conflict,
    /// The peer refused the item (for example a duplicate in the destination).
    Rejected,
    /// The item has no field the mapping names as its phrase; it is not imported.
    MissingField,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeIssue {
    pub reason: ExchangeIssueReason,
    /// The source's own name for the field, record kind or item.
    pub subject: String,
    pub count: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeGroup {
    /// The language the source recorded for these items; None when it recorded none.
    pub language: Option<String>,
    /// The language package the source itself named; such a group imports only into it.
    pub package_id: Option<String>,
    pub items: u32,
    pub imported: u32,
    /// Word knowledge the source recorded for this language (statuses and tracked words).
    pub knowledge: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangePreview {
    /// Identifies the validated, staged source; imports name it so a changed file is never used.
    pub source: String,
    pub format: ExchangeFormat,
    pub title: String,
    pub groups: Vec<ExchangeGroup>,
    pub media: u32,
    pub reviews: u32,
    pub issues: Vec<ExchangeIssue>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeTally {
    pub created: u32,
    pub reused: u32,
    pub updated: u32,
    pub reviews: u32,
    /// Word knowledge recorded by this import.
    pub knowledge_added: u32,
    /// Word knowledge an earlier import already recorded, or that this profile already states.
    pub knowledge_present: u32,
    pub issues: Vec<ExchangeIssue>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeProgress {
    pub processed: u32,
    pub total: u32,
    /// The offset to continue from; None once the group is complete.
    pub next: Option<u32>,
    pub tally: ExchangeTally,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeExported {
    pub items: u32,
    pub media: u32,
    pub reviews: u32,
    pub knowledge: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ImportedKnowledgeKind {
    /// The learner stated it in the source. It becomes a v3 claim only when it names one target
    /// and does not contradict a claim this profile already holds.
    Assertion,
    /// The source derived it from exposure or scheduling; never a claim.
    Inference,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ImportedKnowledgeStatus {
    Known,
    Learning,
    Unknown,
}

/// The basis an imported source gives for one Knowledge target, shown beside the v3 state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportedKnowledge {
    pub format: ExchangeFormat,
    pub kind: ImportedKnowledgeKind,
    /// Absent when the source tracked the word without reducing it to a status.
    pub status: Option<ImportedKnowledgeStatus>,
    /// False when the source spoke of the word and this target is one of several it may mean.
    pub exact: bool,
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub at_ms: Option<i64>,
    /// How often the source saw the word, when it counted.
    pub seen: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportedReview {
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub answered_at_ms: i64,
    /// The source scheduler's own button (Anki: 1 again .. 4 easy).
    pub rating: u8,
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub interval_days: i64,
    pub duration_ms: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct MaterialOrigin {
    pub format: ExchangeFormat,
    pub origin_id: String,
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub imported_at_ms: i64,
    pub reviews: Vec<ImportedReview>,
    /// Source fields kept with the origin because v3 has no owner for them.
    pub unmapped: Vec<String>,
    /// The same fields under learner-facing names ("schedule", "dates"), each once, in source order.
    pub kept: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct AnkiSettings {
    pub revision: u32,
    /// Empty until the learner connects a peer.
    pub endpoint: String,
    pub deck: String,
    pub note_type: String,
    pub phrase_field: String,
    pub reading_field: String,
    pub meaning_field: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AnkiPeer {
    NotConfigured,
    /// The peer did not answer; local Material and memberships are kept.
    Unavailable {
        reason: String,
    },
    Connected {
        decks: Vec<String>,
        note_types: Vec<String>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct AnkiStatus {
    pub peer: AnkiPeer,
    /// Material already linked with the peer, available while it is away.
    pub linked: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct AnkiSent {
    pub sent: u32,
    pub issues: Vec<ExchangeIssue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ExchangeCommand {
    /// Validate and stage a file or folder; reads it only.
    Inspect {
        path: String,
    },
    /// Import one language group of the staged source, from `offset`, one bounded chunk per call.
    Import {
        source: String,
        language: Option<String>,
        package_id: String,
        offset: u32,
    },
    /// Release the staged copy of a source.
    Release {
        source: String,
    },
    Export {
        path: String,
        format: ExchangeExportFormat,
    },
    Origins {
        material_id: MaterialId,
    },
    ReadAnki,
    SaveAnki {
        command_id: String,
        expected_revision: u32,
        endpoint: String,
        deck: String,
        note_type: String,
        phrase_field: String,
        reading_field: String,
        meaning_field: String,
    },
    CheckAnki,
    /// Import the configured deck from the peer, one bounded chunk per call.
    PullAnki {
        package_id: String,
        offset: u32,
    },
    /// Add Material not yet linked with the peer, one bounded chunk per call after `after`.
    SendToAnki {
        after: Option<MaterialId>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ExchangeResult {
    Preview {
        preview: ExchangePreview,
    },
    Progress {
        progress: ExchangeProgress,
    },
    Released,
    Exported {
        exported: ExchangeExported,
    },
    Origins {
        origins: Vec<MaterialOrigin>,
    },
    AnkiSettings {
        settings: AnkiSettings,
    },
    AnkiStatus {
        status: AnkiStatus,
    },
    AnkiSent {
        sent: AnkiSent,
        next: Option<MaterialId>,
    },
}
