use crate::{CollectionQuery, Environment, ItemSummary, MaterialId, history::Got};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressQuery {
    pub scope: Option<CollectionQuery>,
    pub ability: Option<String>,
    pub after: Option<String>,
}

/// What one answer said about one ability.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressObservation {
    /// The package's name for the ability, if it lists the ability.
    pub label: Option<String>,
    pub got: Got,
    /// The solution was there, or had been a moment ago, so it is not in the totals.
    pub helped: bool,
}

/// The word that an answer was about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AnsweredWord {
    /// The list of the package has it, so it can be opened.
    Listed {
        package_id: String,
        summary: ItemSummary,
    },
    /// Only the learner's Material names it.
    Saved { package_id: String, phrase: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct HistoryEntry {
    pub id: String,
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub at: i64,
    /// Missing: a newer version of mLearn saved it somewhere this one does not know.
    pub environment: Option<Environment>,
    pub material_id: Option<MaterialId>,
    /// Missing: its language is gone, or never had a list with it.
    pub word: Option<AnsweredWord>,
    pub observations: Vec<ProgressObservation>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressPage {
    pub attempts: u32,
    /// Results without help, how many of them were right, and how many almost.
    pub assessed: u32,
    pub fluent: u32,
    pub almost: u32,
    pub items: Vec<HistoryEntry>,
    pub next: Option<String>,
}
