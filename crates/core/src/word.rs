//! A looked-up item with what the learner's history says about it, and what they say about it.
use crate::{
    history::{Aid, Dot, KnowledgeState, LinkEnd, Shown},
    package::Item,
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
    WordQuery {
        package_id: String,
        /// Set if the item was found by this revision of the package.
        expected_revision: Option<String>,
        item: Dot,
        seen: Vec<Dot>,
    }
);
record!(LinkState {
    link: LinkEnd,
    state: KnowledgeState,
});
record!(Word {
    package_id: String,
    package_version: String,
    package_revision: String,
    item: Item,
    /// Every end of every link that is not untracked.
    states: Vec<LinkState>,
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
        word: WordQuery,
        link: LinkEnd,
        said: TapKind,
        /// The environment, such as inspector or watch.
        at: String,
        cue: Vec<Shown>,
        aid: Vec<Aid>,
        minutes_east: i32,
    }
);

record!(
    /// The items near this one, a page at a time.
    RelatedQuery { word: WordQuery, after: Option<String> }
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
    word: Word,
    related: Vec<Word>,
    bridges: Vec<RelatedBridge>,
    next: Option<String>,
});
