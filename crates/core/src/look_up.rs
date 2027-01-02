//! A looked-up item with what the learner's history says about it, and what they say about it.
use crate::{
    Candidate, Environment,
    history::{
        Act, Dot, Got, Judge, KnowledgeState, LinkEnd, ScaffoldKind, Shown, Source, Span,
        WritingTag,
    },
    package::{Item, Sounds},
};
use serde::{Deserialize, Serialize};

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

record!(
    /// Which item, and the form and sound it was met with.
    MetItem {
        package_id: String,
        /// Set if the item was found by this revision of the package.
        expected_revision: Option<String>,
        item: Dot,
        seen: Vec<Dot>,
        /// The package's own hints, as they came with the item.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hints: Vec<String>,
    }
);
record!(LinkState {
    link: LinkEnd,
    state: KnowledgeState,
});
record!(KnownItem {
    package_id: String,
    package_version: String,
    package_revision: String,
    item: Item,
    sounds: Sounds,
    /// Every end of every link that is not untracked.
    states: Vec<LinkState>,
    /// Those whose state is what the learner said. Only that can be taken back.
    said: Vec<LinkEnd>,
    /// For each of its meanings, the link that stands for each ability if that one is meant.
    meant: Vec<std::collections::BTreeMap<String, LinkEnd>>,
});

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TapKind {
    Known,
    Unknown,
    /// Takes the learner's own Known or Unknown back.
    Withdraw,
    /// "That is wrong", about what mLearn shows.
    Wrong,
}

record!(
    /// The learner says something about one link.
    Tap {
        /// A repeated command is the same tap.
        command_id: String,
        met: MetItem,
        link: LinkEnd,
        said: TapKind,
        /// Where the word was opened.
        environment: Environment,
        cue: Vec<Shown>,
        /// The word it was opened from, with the help that stood around it.
        thing: MetThing,
        minutes_east: i32,
    }
);

record!(
    /// A thing that was there, as it was found.
    MetThing {
        /// Its place in the text, in bytes.
        #[cfg_attr(feature = "typescript", ts(type = "[number, number]"))]
        place: Span,
        /// Several if the package was unsure, the likeliest first.
        candidates: Vec<Candidate>,
        /// What stood around it: how it sounds, what it means.
        scaffolds: Vec<ScaffoldKind>,
    }
);
record!(
    /// Things that were in front of the learner for a while, as the app reports them.
    MeetingReport {
        /// A repeated command is the same meeting.
        command_id: String,
        package_id: String,
        environment: Environment,
        source: Source,
        /// The letter shapes its text was really drawn in. Missing: this device claims none, as for
        /// the print of a page image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        writing: Option<WritingTag>,
        /// In milliseconds since 1970.
        #[cfg_attr(feature = "typescript", ts(type = "number"))]
        began: i64,
        minutes_east: i32,
        shown_ms: u32,
        /// The stretch of a film or recording it belongs to, in milliseconds.
        #[cfg_attr(feature = "typescript", ts(type = "[number, number] | null"))]
        played: Option<Span>,
        things: Vec<MetThing>,
        /// What the learner did meanwhile. An entry is a place in `things`.
        acts: Vec<Act>,
    }
);

record!(
    /// The items near this one, a page at a time.
    RelatedQuery { met: MetItem, after: Option<String> }
);
record!(
    /// Why an item is on the page. It says nothing about what the learner knows.
    RelatedBridge {
        /// In the package's own words.
        label: String,
        from: LinkEnd,
        to: LinkEnd,
    }
);
record!(RelatedPage {
    center: KnownItem,
    related: Vec<KnownItem>,
    bridges: Vec<RelatedBridge>,
    next: Option<String>,
});

record!(
    /// What happened with one link, a page at a time.
    EvidenceQuery { link: LinkEnd, after: Option<String> }
);

/// What one event tells about the link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum EvidenceKind {
    Said {
        said: TapKind,
    },
    Answered {
        got: Got,
        judge: Judge,
        /// Something gave a part of it away, or nobody knows whether there was help.
        helped: bool,
        /// Worked out or lucky, not remembered.
        worked: bool,
        /// What the learner typed or chose.
        response: Option<String>,
    },
    /// It was shown before the answer, so the answer proves nothing about it.
    Given,
}

record!(Evidence {
    id: String,
    /// When it happened.
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    t: i64,
    /// Missing: a newer version of mLearn saved it somewhere this one does not know.
    environment: Option<Environment>,
    imported: bool,
    what: EvidenceKind,
    undone: bool,
    corrected: bool,
    /// The state rests on it.
    now: bool,
});
record!(EvidencePage {
    link: LinkEnd,
    state: KnowledgeState,
    items: Vec<Evidence>,
    next: Option<String>,
});
