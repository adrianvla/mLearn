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
    /// What the other device called itself when the two last spoke directly since the app started.
    pub name: Option<String>,
    /// Everything here up to then has reached the other device.
    pub last_sync: Option<String>,
    /// Changes were left with the relay, and the other device has not confirmed them.
    pub unconfirmed: bool,
    /// How far its clock was ahead of this one, in minutes; None while they agree. Between
    /// answers given apart, the clocks decide which one counts.
    pub clock_ahead: Option<i32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct DeviceStatus {
    /// What the system calls this device.
    pub name: String,
    pub peers: Vec<DevicePeer>,
    pub conflicts: Vec<DeviceConflict>,
    pub nearby: Vec<String>,
    pub port: Option<u16>,
    pub address: Option<String>,
    pub relay: Option<String>,
    pub pin: Option<String>,
    pub failed: bool,
    /// It failed because the other device speaks another version of the exchange.
    pub other_version: bool,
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
