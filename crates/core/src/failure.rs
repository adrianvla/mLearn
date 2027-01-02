//! Why something did not work, as somebody can act on it. The words for it are in the catalogue of the
//! interface; nothing in here is shown as it is.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Failure {
    /// Something else has to finish first. The same request works in a moment.
    Busy,
    /// Somebody stopped it, and nothing was changed.
    Cancelled,
    /// It is not what it was when the learner saw it.
    Changed {
        what: Thing,
    },
    Missing {
        what: Thing,
    },
    /// The file of a source is gone, or is another one now. The learner chooses it again.
    SourceMissing {
        part: SourcePart,
    },
    /// mLearn is still working it out, and gets there by itself.
    NotReady,
    NeedsSetup {
        what: Setup,
    },
    Unreachable {
        service: Service,
        why: Reach,
    },
    TooMuch {
        what: Limit,
    },
    /// A file is larger than this.
    TooLarge {
        megabytes: u32,
    },
    /// More were chosen at once than this.
    TooMany {
        most: u32,
    },
    /// A text is not in the language that was chosen for it.
    OtherLanguage {
        language: String,
    },
    /// The disk is full.
    NoSpace,
    /// The system does not let mLearn do it.
    NoPermission,
    /// A file that cannot be used.
    Refused {
        why: FileProblem,
    },
    /// It was not taken, and the same request never will be. What was asked for has to change. The log says under
    /// this number what was wrong with it.
    Declined {
        number: u32,
    },
    /// Our own mistake. Nobody can act on it, so its sentence is only in the log, under this number.
    Bug {
        number: u32,
    },
}

impl Failure {
    /// The language of this has no installed package.
    pub const NO_PACKAGE: Self = Self::NeedsSetup {
        what: Setup::Language,
    };
    /// The words of this language are not prepared.
    pub const NO_WORDS: Self = Self::NeedsSetup { what: Setup::Words };
    /// The package was replaced since the learner saw this.
    pub const PACKAGE_CHANGED: Self = Self::Changed {
        what: Thing::Package,
    };
    /// It was saved again elsewhere.
    pub const SAVED_ELSEWHERE: Self = Self::Changed { what: Thing::Saved };
    /// The file of a source is gone, or has other contents now.
    pub const NO_SOURCE: Self = Self::SourceMissing {
        part: SourcePart::Original,
    };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Thing {
    /// Anything that is saved and was saved again elsewhere.
    Saved,
    /// The task that was shown before it was taken.
    Preview,
    /// The file that is just being taken in.
    File,
    Package,
    /// A word that the dictionary in use does not have.
    Word,
    WatchParty,
    /// The learner is not in a watch party.
    Session,
    /// A line of the subtitles before this moment.
    LineBefore,
    /// A line of the subtitles after this moment.
    LineAfter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SourcePart {
    /// The video, the document or the pictures.
    Original,
    Subtitles,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Setup {
    Voice,
    /// Where new notes go in Anki.
    AnkiTarget,
    /// Notes of this type were never read, so nobody knows its fields.
    AnkiNotes,
    /// The language of this has no installed package.
    Language,
    /// The program that takes pictures and clips out of a film. Only the Mac brings one.
    Clips,
    /// The list of the words of a language. It was never prepared, or that was stopped on the way, so it does not get
    /// ready by waiting.
    Words,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Service {
    Provider,
    Anki,
    WatchTogether,
    Voice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Reach {
    /// It has no address yet.
    NoAddress,
    /// Its address names this device, where it cannot run.
    ThisDevice,
    /// Nobody answers.
    Silent,
    /// It answers, and does not want to.
    Refuses,
    /// It was asked too often.
    TooFast,
    /// This build has none.
    NotHere,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Limit {
    WatchParty,
    /// What was sent, or what came back.
    Message,
    /// Selections that are kept. One of them has to go first.
    Selections,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum FileProblem {
    /// Nothing opens this kind of file.
    UnknownKind,
    /// It is not what its ending says, or it is damaged.
    Unreadable,
    /// A text that is not saved as UTF-8.
    NotText,
    /// It opens only with a password, or a copy protection keeps it closed.
    Locked,
    /// It has more in it than can be read.
    TooLong,
    /// Subtitles without a line.
    NoLines,
    /// A text or a book without a word and without a picture.
    Empty,
    /// It holds nothing that can be taken in.
    NotImportable,
    NewerAnki,
    /// A backup of a newer mLearn.
    Newer,
    /// A backup of an older mLearn.
    Older,
    Damaged,
    NoBackup,
    /// A recording without anything to understand, or in a form nobody reads.
    Unheard,
    /// Nothing can be saved at the place that was chosen.
    NoPlace,
}
