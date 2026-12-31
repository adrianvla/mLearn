use serde::{Deserialize, Serialize};

/// Something that goes on by itself and that a screen may wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Topic {
    /// What a model writes: replies, explanations and proposals for Material.
    Answers,
    /// Notes from Anki that are still worked out.
    AnkiNotes,
    /// The word list of a language that is being prepared.
    WordList,
    /// The invitation to another device.
    Devices,
    /// Files that another device still has to send.
    Files,
    RecognitionModels,
    PackageInstall,
    WatchTogether,
}
