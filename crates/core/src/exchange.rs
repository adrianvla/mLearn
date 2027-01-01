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
    /// Anki: a deck or collection package of either format, or a running Anki.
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
    /// The note says nothing in the fields its setup names; it is not imported.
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
    /// The language package the source itself named; such a group imports only into it.
    pub package_id: Option<String>,
    pub items: u32,
    pub imported: u32,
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
    /// Names the staged notes once all of them were read.
    pub source: Option<String>,
    pub tally: ExchangeTally,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ExchangeExported {
    pub items: u32,
    pub media: u32,
    pub reviews: u32,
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
    /// The card of the note that was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional, type = "number"))]
    pub card: Option<i64>,
    /// What its front showed. Missing if nobody knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub front: Option<Vec<crate::history::Shown>>,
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
    /// Where new notes go. Both are empty until the learner chooses them.
    pub deck: String,
    pub note_type: String,
}

/// Where cards come from. Each source has a reader that makes rows of them; nothing behind it asks which one it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CardSource {
    /// A package of either format, or a running Anki.
    Anki,
}

impl From<CardSource> for ExchangeFormat {
    fn from(source: CardSource) -> Self {
        match source {
            CardSource::Anki => Self::Anki,
        }
    }
}

/// What a column holds beside text, line breaks, readings, sounds and pictures.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum Markup {
    #[default]
    None,
    /// Bold, italic or underlined text, and nothing else. It marks something inside a text.
    Emphasis,
    /// A drawing, a colour, a script or whatever else. Nobody here knows what it says.
    Beyond,
}

/// What one cell of an imported row holds, as the reader of its source understands it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Cell {
    /// What is written in it, without readings above other signs.
    pub text: String,
    /// How it sounds, if it says so above its signs.
    pub sounded: Option<String>,
    /// The files it names, in their order and each once.
    pub files: Vec<CellFile>,
    /// Whether there is anything in it at all.
    pub filled: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CellFile {
    Sound(String),
    Picture(String),
}

impl CellFile {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Sound(name) | Self::Picture(name) => name,
        }
    }
}

impl Cell {
    /// The names of its sounds.
    pub fn sounds(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter_map(|file| match file {
            CellFile::Sound(name) => Some(name.as_str()),
            CellFile::Picture(_) => None,
        })
    }

    /// The names of its pictures.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter_map(|file| match file {
            CellFile::Picture(name) => Some(name.as_str()),
            CellFile::Sound(_) => None,
        })
    }
}

/// Which column holds what. Any of them can be missing.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportColumns {
    pub word: Option<String>,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    pub sound: Option<String>,
    pub sentence: Option<String>,
    pub picture: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportLanguage {
    /// Its package. Missing: nobody made one yet, and the rows wait under the name.
    pub package_id: Option<String>,
    pub name: String,
}

/// How the rows of a set are read.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportSetup {
    pub language: Option<ImportLanguage>,
    pub columns: ImportColumns,
    pub left_out: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ColumnPart {
    Language,
    Word,
    Reading,
    Meaning,
    Sound,
    Sentence,
    Picture,
}

impl ColumnPart {
    /// How much markup a column can hold and still be surely this part. More than that is a guess
    /// until the learner confirms it.
    #[must_use]
    pub const fn understands(self) -> Markup {
        match self {
            // A mark on the word itself can be a part of what it teaches.
            Self::Word => Markup::None,
            Self::Reading | Self::Meaning | Self::Sentence => Markup::Emphasis,
            // What counts there are the files.
            Self::Sound | Self::Picture => Markup::Emphasis,
            // It is no column.
            Self::Language => Markup::Beyond,
        }
    }
}

/// What a part of a setup rests on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ColumnReason {
    /// The learner said so.
    Chosen,
    /// mLearn wrote these rows itself, and they are all here.
    Own,
    /// The package reads nearly all of it.
    Read,
    /// The dictionary says the same about the word.
    Agrees,
    /// It is text that has the word in it.
    HoldsWord,
    /// It holds nothing but sounds.
    Recordings,
    /// It holds nothing but pictures.
    Pictures,
    /// Somewhere it holds more than text, sounds and pictures, so nobody can say that all of it was
    /// understood.
    HoldsMore,
    /// No column is left that could be it.
    NothingLeft,
    /// Nobody can read it, and no other column is left.
    OnlyOneLeft,
    /// Another column, or another language, fits nearly as well.
    Close,
    /// Only some of it can be read.
    Partly,
    /// No installed package can read it.
    Unread,
    /// Another column says something that nothing explains, so the rows may be about a language that
    /// no installed package reads.
    Unexplained,
    /// There are too few rows to tell.
    Few,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ColumnFinding {
    pub part: ColumnPart,
    pub sure: bool,
    pub reason: ColumnReason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ImportedSetState {
    /// Something is unsure. Without a sure language and a sure word its rows stay where they are.
    Unsure,
    Ready,
    /// Its language has no installed package. The rows are kept, and become items once it arrives.
    Waiting,
    LeftOut,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportedGroup {
    /// What its source calls it by.
    pub id: String,
    pub name: String,
}

/// Rows of one kind that are surely read alike: a note type of Anki in one or several decks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportedSet {
    pub from: CardSource,
    /// What its source calls the kind by.
    pub kind: String,
    pub name: String,
    /// Where the rows lie in their source, such as decks.
    pub groups: Vec<ImportedGroup>,
    pub column_names: Vec<String>,
    pub rows: u32,
    pub setup: ImportSetup,
    /// One for each part, in the order of the parts.
    pub findings: Vec<ColumnFinding>,
    pub state: ImportedSetState,
    /// Whether its rows are taken in as it is now.
    pub importable: bool,
    /// A few of its rows as plain text, in the order of the names.
    pub examples: Vec<Vec<String>>,
}

/// One thing to ask about staged rows, with the row that it is about. Yes or no answers it. Without a
/// language in the setup there is nothing to say yes to: the learner names one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportQuestion {
    pub kind: String,
    pub groups: Vec<String>,
    /// How many rows the answer is about.
    pub rows: u32,
    pub part: ColumnPart,
    pub reason: ColumnReason,
    pub language: Option<ImportLanguage>,
    /// What the row says there. For a language it is the text that is learned.
    pub value: String,
    /// The word of the row, if the question is about something beside it.
    pub word: Option<String>,
    /// Everything that the row says, in its order.
    pub card: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ImportedSets {
    /// The staged rows they are about. Missing: the rows that are already here.
    pub source: Option<String>,
    /// Empty until all of them are read. Asking again goes on.
    pub sets: Vec<ImportedSet>,
    /// What to ask next about staged rows, if anything.
    pub question: Option<ImportQuestion>,
    /// How many questions are open now. An answer can settle several, or open one.
    pub questions: u32,
    /// How many kinds are read, of how many there are.
    pub read: u32,
    pub total: u32,
    /// Rows that are here and still wait to be worked out in the background, or whose answers do not
    /// count yet.
    pub left: u32,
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
        why: crate::Reach,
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
    /// What was said about a source when it was staged, for the screen that goes on with it.
    Staged {
        source: String,
    },
    /// Import one group of the staged source, from `offset`, one bounded chunk per call.
    Import {
        source: String,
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
    },
    CheckAnki,
    /// Read the notes of the running Anki, one bounded chunk per call. The last one stages them.
    PullAnki {
        offset: u32,
    },
    /// How the staged rows are read, or those that are already here.
    ImportedSets {
        source: Option<String>,
    },
    /// Read these groups of a kind in this way.
    SetUpImported {
        source: Option<String>,
        kind: String,
        groups: Vec<String>,
        setup: ImportSetup,
    },
    /// The answer to a question about staged rows. Yes: it is so. No: the next best column is taken for
    /// this part, or none.
    AnswerImported {
        source: String,
        kind: String,
        groups: Vec<String>,
        part: ColumnPart,
        right: bool,
    },
    /// Show each of these groups of a kind by itself from now on.
    SplitImported {
        source: Option<String>,
        kind: String,
        groups: Vec<String>,
    },
    /// Take in the staged rows whose setup is sure, from `offset`, one bounded chunk per call.
    ImportRows {
        source: String,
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
    ImportedSets {
        sets: ImportedSets,
    },
    AnkiSent {
        sent: AnkiSent,
        next: Option<MaterialId>,
    },
}
