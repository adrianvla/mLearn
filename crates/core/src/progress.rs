use crate::{CollectionQuery, Environment, MaterialId, history::Got};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressQuery {
    pub scope: Option<CollectionQuery>,
    pub capability: Option<String>,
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
