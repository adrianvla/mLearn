use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum DeviceCommand {
    Status,
    Discover,
    Receive { peer: Option<String> },
    Connect { address: String, peer: Option<String>, pin: Option<String> },
    Cancel,
    Unpair { peer: String },
    SetRelay { address: Option<String> },
    RelaySync,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct DevicePeer {
    pub id: String,
    pub last_sync: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct DeviceStatus {
    pub peers: Vec<DevicePeer>,
    pub conflicts: Vec<DeviceConflict>,
    pub nearby: Vec<String>,
    pub port: Option<u16>,
    pub address: Option<String>,
    pub relay: Option<String>,
    pub pin: Option<String>,
    pub failed: bool,
    pub warn_limit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum DeviceConflictKind {
    Knowledge,
    Material,
    Review,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum DeviceConflictReason {
    Superseded,
    Diverged,
    Unavailable,
    /// Written by a newer application version; kept until this one understands it.
    Newer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct DeviceConflict {
    pub kind: DeviceConflictKind,
    pub reason: DeviceConflictReason,
    pub at: String,
}
