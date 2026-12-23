//! One file holding the whole profile and its media, and putting such a file back.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum BackupCommand {
    Status,
    Create { path: String },
    /// Replaces the profile. Without a path, by the profile as it was before the last restore.
    Restore { path: Option<String> },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct BackupCounts {
    pub items: u32,
    pub answers: u32,
    /// Words the learner marked Known or Unknown.
    pub words: u32,
    pub documents: u32,
    pub media: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum BackupResult {
    Status {
        /// When the last restore replaced a profile that can still be put back.
        #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
        previous_at_ms: Option<i64>,
    },
    Created {
        counts: BackupCounts,
        /// Media this profile names whose files were already gone.
        missing: u32,
    },
    Restored { counts: BackupCounts },
}
