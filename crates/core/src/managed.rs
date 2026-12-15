use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ManagedAction {
    List,
    Connect { issuer: String, token: String },
    Sync { id: String },
    Consent { id: String, detail: bool },
    Disconnect { id: String },
}

/// A collection projection. Authentication credentials stay in native storage.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ManagedAccount {
    pub id: String,
    pub issuer: String,
    pub institution: String,
    pub role: String,
    pub required: Vec<String>,
    pub completion: bool,
    pub performance: bool,
    pub detail: bool,
    pub pending: u32,
    pub assignments: Vec<ManagedAssignment>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ManagedAssignment {
    pub title: String,
    pub material_id: crate::MaterialId,
    pub completed: bool,
}
