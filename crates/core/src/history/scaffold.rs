//! Help on the screen that gives a part of an answer away. One type from the package to the brain.
use super::LinkEnd;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How much of a link was given away.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Share {
    Part,
    All,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ScaffoldKind {
    /// What a question shows.
    Cue,
    /// The answer of a question, once it is shown.
    Solution,
    /// The same, a moment before the question.
    SolutionBefore,
    /// The open Inspector.
    Inspector,
    /// The text something was met in.
    Source,
    /// The question was shown or played once more.
    ShownAgain,
    SoundAbove,
    MeaningBeside,
    /// The front of a copied card.
    CardFront,
    /// The language package's own, by its name.
    Package(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scaffold {
    pub kind: ScaffoldKind,
    pub gives: BTreeMap<LinkEnd, Share>,
}

/// A scaffold that was there before the answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownScaffold {
    /// After the start of the event; negative for what came before.
    pub ms: i64,
    pub scaffold: Scaffold,
}

/// What several scaffolds give away together: the most that one of them does.
pub fn given_away<'a>(
    scaffolds: impl IntoIterator<Item = &'a Scaffold>,
) -> BTreeMap<&'a LinkEnd, Share> {
    let mut all = BTreeMap::new();
    for (link, share) in scaffolds.into_iter().flat_map(|scaffold| &scaffold.gives) {
        let most = all.entry(link).or_insert(*share);
        *most = (*most).max(*share);
    }
    all
}
