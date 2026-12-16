//! Watch Together: learners in one room keep their playback in step while each plays
//! their own copy. A room names its source only by content identity and title; media,
//! subtitles and learning state never travel through it.
use serde::{Deserialize, Serialize};

/// Room codes are short, printable and case-insensitive.
pub const WATCH_TOGETHER_CODE_BYTES: usize = 16;
/// Longest shared position: one day.
pub const WATCH_TOGETHER_POSITION_MS: u32 = 86_400_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum WatchTogetherCommand {
    /// Opens a room for one of the learner's own video sources.
    Create { source_id: String },
    Join { room_code: String },
    /// The learner's own play, pause or seek, shared with the room.
    Publish {
        playing: bool,
        position_ms: u32,
        playback_rate: f64,
    },
    /// The current session, if any. Reads memory only: no storage, no network.
    State,
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum WatchTogetherConnection {
    Connected,
    Reconnecting,
    /// Reconnection stopped; the learner may join the room again or leave.
    Lost,
}

/// What a room is watching: content identity, never a path or the media itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct WatchTogetherSource {
    pub content_revision: String,
    pub title: String,
    pub duration_ms: u32,
}

/// Room playback projected to the moment of the read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct SharedPlayback {
    /// Room order assigned by the relay; a later change always has a higher revision.
    pub revision: u32,
    pub playing: bool,
    pub position_ms: u32,
    pub playback_rate: f64,
    /// This learner made the latest change, so their own player already shows it.
    pub own: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct WatchTogetherSession {
    pub room_code: String,
    pub hosting: bool,
    pub connection: WatchTogetherConnection,
    /// Learners currently in the room, this one included.
    pub participants: u32,
    pub source: WatchTogetherSource,
    /// This learner's own copy of the room's source; absent when it is not in their library.
    pub local_source_id: Option<String>,
    pub playback: Option<SharedPlayback>,
}
