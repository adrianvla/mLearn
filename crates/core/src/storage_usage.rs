use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct HistoryMaintenance {
    pub command_id: String,
    pub finished: bool,
    pub intervals: u32,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum StorageCategory {
    ReviewLog,
    Presentation,
    Traces,
    Summaries,
    Archive,
    Learner,
    Material,
    Documents,
    Conversations,
    Catalogs,
    Packages,
    Other,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct StorageUsage {
    pub category: StorageCategory,
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    pub bytes: u64,
    /// A maintenance threshold, never a quota on protected content.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub budget_bytes: Option<u64>,
    pub over_budget: bool,
}
