use serde::{Deserialize, Serialize};

/// What the learner chose or dropped, and so where it opens. Every place that takes a file asks for this
/// and matches it completely.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum FileKind {
    Video,
    /// They belong to a video that is open.
    Subtitles,
    Document,
    /// One picture or several.
    Images,
    /// Cards of another app.
    Cards,
    /// Material that mLearn exported.
    Archive,
    /// A whole profile. It replaces what is here, so it is never opened by itself.
    Backup,
    /// Files that do not belong together. Nobody can say which one was meant.
    Several,
    Unknown,
}
