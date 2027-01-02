//! The seven kinds of event. The list is closed: a new kind or meaning gets a new number.
//!
//! A missing optional field was not recorded; an empty list means there was none.
use super::{
    Dot, End, EventId, Link, LinkEnd, Need, Place, Scaffold, ScaffoldKind, Share, ShownScaffold,
    WritingTag, given_away,
};
use crate::SavedEnvironment;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, num::NonZeroU32};

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $variant:ident),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$attr])* $variant),* }
    };
}

/// The packages a record uses, each with its release.
pub type Releases = BTreeMap<String, String>;
/// From the start up to, but not including, the end. Equal ends are a place with no length.
/// Places in text count UTF-8 bytes, places in time milliseconds.
pub type Span = (i64, i64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Event {
    #[serde(rename = "answer/1")]
    Answer(Answer),
    #[serde(rename = "meeting/1")]
    Meeting(Meeting),
    #[serde(rename = "say/1")]
    Say(Say),
    #[serde(rename = "edit/1")]
    Edit(Edit),
    #[serde(rename = "pick/1")]
    Pick(Pick),
    #[serde(rename = "sync/1")]
    Sync(Sync),
    #[serde(rename = "def/1")]
    Def(Def),
}

record!(
    /// Who wrote an event, and when it began.
    Stamp {
        /// The installation.
        by: String,
        /// That installation's own running number.
        c: u64,
        /// Milliseconds by that device's clock.
        t: i64,
        /// Minutes east of Greenwich.
        z: i32,
        /// When it counts, where that is later than `t`: right after everything this
        /// device already had about the same place. Only the order uses it.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        w: BTreeMap<Place, i64>,
    }
);

record!(
    /// The record of another program an answer was copied from.
    Import {
        key: String,
        t: i64,
        /// How the record was understood. It can be understood anew, and the later reading counts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        read: Option<Understood>,
    }
);

record!(
    /// Which reading of a record this is. Two devices can read it anew at the same time; the name
    /// of the reading then decides for all of its answers alike.
    #[derive(Eq, PartialOrd, Ord)]
    Understood {
        n: u32,
        by: String,
    }
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Origin {
    Device(Stamp),
    Import(Import),
}

record!(
    /// Something shown, played or given back, on one channel.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Shown {
        ch: String,
        v: String,
        /// A stretch of the source, or the time it was there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional, type = "[number, number]"))]
        span: Option<Span>,
        /// In which letter shapes. Missing: nobody claims any, as for a sound or a page image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        writing: Option<WritingTag>,
    }
);
impl Eq for Shown {}

record!(
    /// An option as it was shown, with its link if it has one.
    Choice {
        shown: Shown,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<LinkEnd>,
    }
);

/// What the learner really answered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    /// Typed, spoken or signed, one entry per channel. Empty: left blank.
    Made(Vec<Shown>),
    Chose {
        options: Vec<Choice>,
        /// Counted from 1. Missing: none was chosen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<NonZeroU32>,
    },
}

record!(
    /// Milliseconds after the question appeared.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Timing {
        answered: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        submitted: Option<u32>,
    }
);

choice!(
    /// Weakest first, so that the weakest of several results is the smallest.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Got {
        Wrong,
        /// Only some of what was asked was right.
        Part,
        /// Right, but only just.
        Shaky,
        Right,
        /// Passed over; says nothing.
        Skip,
        /// Nobody has judged it yet, or nobody could.
        Unjudged,
    }
);
choice!(
    /// Who judged, the most reliable first.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Judge {
        /// The language package.
        Check,
        /// The learner.
        #[serde(rename = "self")]
        Learner,
        /// Another program.
        Outside,
    }
);
choice!(
    /// How an answer came. Only `Remembered` says that the ability itself is there.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Way {
        Remembered,
        WorkedOut,
        Lucky,
    }
);
choice!(WaySource { Learner, Default });

record!(
    /// How the answer was reached, and who said so.
    How {
        way: Way,
        by: WaySource,
    }
);

record!(Part {
    need: Need,
    got: Got,
    judge: Judge,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    how: Option<How>,
    /// Used without being asked for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    free: bool,
    /// When this part was answered, only if that moment was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resp: Option<Response>,
    /// The original grade or verdict, unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raw: Option<serde_json::Value>,
});

record!(
    /// The saved item and question an answer belongs to, for the review schedule.
    ItemQuestion {
        item: String,
        question: String,
    }
);

record!(
    /// The learner answered something.
    Answer {
        origin: Origin,
        environment: SavedEnvironment,
        rel: Releases,
        /// The package's question. Missing only if nobody asked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
        /// The session or test it belongs to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        cue: Vec<Shown>,
        /// Missing only on an import that does not say what help there was.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scaffolds: Option<Vec<ShownScaffold>>,
        /// The recording of the question was not played to its end. That is no help, but the
        /// answer says as little as one with help.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cut_short: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resp: Option<Response>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ms: Option<Timing>,
        /// Pauses after the cue.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        away: Option<Vec<(u32, u32)>>,
        parts: Vec<Part>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<ItemQuestion>,
        /// The item of the package it was asked about. Its links can name a meaning that no list
        /// does, and nothing else says which word they belong to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<Dot>,
        /// The choice that led to it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick: Option<EventId>,
    }
);

record!(
    /// What it was in, such as a book, a film or a message, and which version of it.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Source {
        id: String,
        revision: String,
    }
);

record!(
    /// A stretch of the source, and when it was shown or played.
    Run {
        source: Span,
        shown: (u32, u32),
    }
);

record!(
    /// One thing that was there. Several places: scattered. A place with no length: invisible.
    Occurrence {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        dots: Vec<Dot>,
        places: Vec<Span>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ch: Option<String>,
        /// The place in time, if `places` are places in text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Span>,
        /// Alternatives, when the package is unsure.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cand: Vec<Vec<Dot>>,
        /// The entries this one is built from.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<usize>,
    }
);

impl Meeting {
    /// Which links the solution of a question gave away. Its meeting is named after the answer
    /// to that question, which may never have come.
    #[must_use]
    pub fn solution(&self) -> Option<&Scaffold> {
        let mut shown = self.scaffolds.iter().map(|shown| &shown.scaffold);
        shown.find(|scaffold| scaffold.kind == ScaffoldKind::Solution)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Act {
    Open {
        ms: u32,
        entry: usize,
    },
    Hover {
        ms: u32,
        entry: usize,
        lasted: u32,
    },
    Replay {
        ms: u32,
        #[cfg_attr(feature = "typescript", ts(type = "[number, number]"))]
        source: Span,
    },
}

record!(
    /// Something was in front of the learner. It never says what they know.
    Meeting {
        stamp: Stamp,
        environment: SavedEnvironment,
        from: Source,
        rel: Releases,
        /// In which letter shapes its text was drawn. Missing: nobody claims any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        writing: Option<WritingTag>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<Run>,
        occ: Vec<Occurrence>,
        scaffolds: Vec<ShownScaffold>,
        acts: Vec<Act>,
        /// Why there is a gap afterwards, such as another window in front.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lost: Option<String>,
        /// How often mLearn decided not to interrupt.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quiet: Option<u32>,
    }
);

/// What the learner told mLearn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Said {
    Known(LinkEnd),
    Unknown(LinkEnd),
    /// Takes the learner's own Known or Unknown back.
    Withdraw(LinkEnd),
    /// "That is wrong", about what mLearn shows.
    Wrong(LinkEnd),
    /// The learner's own memory hook.
    Hook {
        on: Vec<LinkEnd>,
        text: String,
    },
    /// Things the learner mixes up.
    Mixed {
        on: Vec<LinkEnd>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        with: Vec<LinkEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// This question is bad.
    Bad {
        on: Vec<LinkEnd>,
        task: String,
    },
}

record!(Say {
    stamp: Stamp,
    environment: SavedEnvironment,
    rel: Releases,
    cue: Vec<Shown>,
    scaffolds: Vec<ShownScaffold>,
    said: Said,
});

record!(
    /// One part of a corrected answer. It keeps the time, response and help of the part it was.
    Correction {
        /// Which original part this was, counted from 1; 0 if it did not exist.
        was: usize,
        need: Need,
        got: Got,
        judge: Judge,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        how: Option<How>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        free: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw: Option<serde_json::Value>,
    }
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Undo,
    /// All parts the answer should have. It counts again if it was undone.
    Replace {
        rel: Releases,
        parts: Vec<Correction>,
    },
    /// Which candidates of an entry are right. None: unsure again.
    Choose {
        entry: usize,
        on: Vec<usize>,
    },
    /// The event and every other change to it are deleted, also if they arrive later.
    Erase,
}

record!(
    /// Something saved is changed. The original stays, unless it is erased.
    Edit {
        stamp: Stamp,
        of: EventId,
        change: Change,
    }
);

record!(PickOption {
    name: String,
    chance: f64,
    /// Expected study time saved, in minutes.
    value: f64,
});

record!(
    /// mLearn asked something, or chance decided.
    Pick {
        stamp: Stamp,
        environment: SavedEnvironment,
        rel: Releases,
        opts: Vec<PickOption>,
        took: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        draw: bool,
        /// The version of the chooser.
        rule: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        goal: Vec<String>,
        /// The forecast chance of a right answer, per link.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        guess: BTreeMap<LinkEnd, f64>,
    }
);

record!(
    /// Two devices spoke.
    Sync {
        stamp: Stamp,
        peer: String,
        /// The other clock minus this one, in milliseconds.
        off: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    }
);

record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    EndMeaning {
        dot: Dot,
        shown: Vec<Shown>,
    }
);

record!(
    /// What a link meant in the release that was used. It has no author and no time.
    Def {
        pkg: String,
        rel: String,
        link: Link,
        #[serde(rename = "type")]
        kind: String,
        ends: BTreeMap<End, EndMeaning>,
        /// Where it holds, if that is limited.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<String>,
    }
);

impl Event {
    /// Who wrote it and when. Imports and definitions have no author here.
    #[must_use]
    pub fn stamp(&self) -> Option<&Stamp> {
        match self {
            Self::Answer(Answer { origin, .. }) => match origin {
                Origin::Device(stamp) => Some(stamp),
                Origin::Import(_) => None,
            },
            Self::Meeting(Meeting { stamp, .. })
            | Self::Say(Say { stamp, .. })
            | Self::Edit(Edit { stamp, .. })
            | Self::Pick(Pick { stamp, .. })
            | Self::Sync(Sync { stamp, .. }) => Some(stamp),
            Self::Def(_) => None,
        }
    }

    pub fn stamp_mut(&mut self) -> Option<&mut Stamp> {
        match self {
            Self::Answer(Answer { origin, .. }) => match origin {
                Origin::Device(stamp) => Some(stamp),
                Origin::Import(_) => None,
            },
            Self::Meeting(Meeting { stamp, .. })
            | Self::Say(Say { stamp, .. })
            | Self::Edit(Edit { stamp, .. })
            | Self::Pick(Pick { stamp, .. })
            | Self::Sync(Sync { stamp, .. }) => Some(stamp),
            Self::Def(_) => None,
        }
    }

    /// Everything it takes a place in the order of.
    #[must_use]
    pub fn places(&self) -> Vec<Place> {
        match self {
            Self::Answer(answer) => answer
                .parts
                .iter()
                .flat_map(|part| part.need.uses())
                .map(|link| Place::Link(link.of.clone()))
                .collect(),
            Self::Say(say) => say.said.on().iter().cloned().map(Place::Link).collect(),
            Self::Edit(edit) => vec![Place::Event(edit.of.clone())],
            Self::Meeting(_) | Self::Pick(_) | Self::Sync(_) | Self::Def(_) => Vec::new(),
        }
    }

    /// When it counts for a place: its own time, or later if the device already knew more.
    #[must_use]
    pub fn moment(&self, is: impl Fn(&Place) -> bool) -> i64 {
        match self {
            Self::Answer(Answer {
                origin: Origin::Import(import),
                ..
            }) => import.t,
            Self::Def(_) => 0,
            Self::Answer(_)
            | Self::Meeting(_)
            | Self::Say(_)
            | Self::Edit(_)
            | Self::Pick(_)
            | Self::Sync(_) => self.stamp().map_or(0, |stamp| {
                let later = stamp.w.iter().filter(|(place, _)| is(place));
                later.map(|(_, at)| *at).fold(stamp.t, i64::max)
            }),
        }
    }
}

impl Answer {
    /// The scaffolds that were there at this moment, or all of them if nobody knows when the
    /// answer came.
    pub fn shown(&self, ms: Option<u32>) -> impl Iterator<Item = &Scaffold> {
        let shown = self.scaffolds.iter().flatten();
        let shown = shown.filter(move |shown| ms.is_none_or(|ms| shown.ms <= i64::from(ms)));
        shown.map(|shown| &shown.scaffold)
    }

    /// How much of each link was given away by then.
    #[must_use]
    pub fn given_away(&self, ms: Option<u32>) -> BTreeMap<&LinkEnd, Share> {
        let mut given = given_away(self.shown(ms));
        if self.cut_short {
            for link in self.parts.iter().flat_map(|part| part.need.uses()) {
                given.entry(&link.of).or_insert(Share::Part);
            }
        }
        given
    }

    /// Whether anything stood in the way of a clear result by then.
    #[must_use]
    pub fn is_helped(&self, ms: Option<u32>) -> bool {
        self.cut_short || self.shown(ms).next().is_some()
    }
}

impl Said {
    /// The links it is about.
    #[must_use]
    pub fn on(&self) -> &[LinkEnd] {
        match self {
            Self::Known(on) | Self::Unknown(on) | Self::Withdraw(on) | Self::Wrong(on) => {
                std::slice::from_ref(on)
            }
            Self::Hook { on, .. } | Self::Mixed { on, .. } | Self::Bad { on, .. } => on,
        }
    }
}
