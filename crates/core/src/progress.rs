use crate::{
    AttemptQuality, CollectionQuery, MaterialId, ResponseMethod, ReviewAttemptId, ReviewConditions,
    ReviewDirection, ReviewPurpose,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressQuery {
    pub scope: Option<CollectionQuery>,
    pub capability: Option<String>,
    pub after: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressObservation {
    pub target_id: String,
    pub capability: String,
    pub assessed: Option<bool>,
    pub quality: Option<AttemptQuality>,
    pub method: ResponseMethod,
    pub easy: bool,
    pub validated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum HistoryPeriod {
    Detail {
        #[serde(rename = "attemptId")]
        attempt_id: ReviewAttemptId,
    },
    Summary {
        days: u32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct HistoryEntry {
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub at: i64,
    pub period: HistoryPeriod,
    pub package_id: String,
    pub package_revision: String,
    pub material_id: Option<MaterialId>,
    pub direction: ReviewDirection,
    pub contract: u32,
    pub probe: String,
    pub purpose: ReviewPurpose,
    pub conditions: ReviewConditions,
    pub observations: Vec<ProgressObservation>,
    pub attempts: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ProgressPage {
    pub attempts: u32,
    pub assessed: u32,
    pub fluent: u32,
    pub items: Vec<HistoryEntry>,
    pub next: Option<String>,
}
