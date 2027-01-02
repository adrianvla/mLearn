mod backup;
mod change;
mod collection;
mod conversation;
mod decision;
mod devices;
mod document;
mod environment;
mod exchange;
mod failure;
mod file_kind;
pub mod history;
mod learner;
mod learning_task;
mod look_up;
mod managed;
mod material;
mod material_bulk;
mod material_media;
mod material_proposal;
mod ocr;
mod outcome;
pub mod package;
mod plan;
mod progress;
mod request;
mod response;
mod review;
mod source;
mod speech;
mod storage_usage;
mod watch;
mod watch_together;
pub use backup::*;
pub use change::*;
pub use collection::*;
pub use conversation::*;
pub use decision::*;
pub use devices::*;
pub use document::*;
pub use environment::{Environment, SavedEnvironment, WordMark, WordMarks};
pub use exchange::*;
pub use failure::{Failure, FileProblem, Limit, Reach, Service, Setup, SourcePart, Thing};
pub use file_kind::FileKind;
pub use learner::*;
pub use learning_task::*;
pub use look_up::*;
pub use managed::*;
pub use material::*;
pub use material_bulk::*;
pub use material_media::*;
pub use material_proposal::*;
pub use ocr::*;
pub use outcome::*;
pub use plan::*;
pub use progress::*;
pub use request::{REQUEST_BYTES, Request};
pub use response::{RESPONSE_BYTES, Response};
pub use review::*;
use serde::{Deserialize, Serialize};
pub use source::{SourceAnchor, SourceLocator};
pub use speech::*;
use std::collections::BTreeMap;
pub use storage_usage::*;
pub use watch::*;
pub use watch_together::*;

pub const PROTOCOL_VERSION: u32 = 1;

/// Cosmetic annotation selection, independent of learner evidence and review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum StarCollapse {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ViewPreferences {
    pub revision: u32,
    pub inline_level_scale: Option<String>,
    /// False until the learner picks marks: the active language's own scale applies.
    /// True with no scale is an explicit "no level marks".
    #[serde(default)]
    pub inline_level_scale_chosen: bool,
    #[serde(default)]
    pub star_collapse: StarCollapse,
    /// The package of the language being learned. It stays when that package is removed, so nothing
    /// takes its place unasked. `None` until a language was installed.
    pub learning_language: Option<String>,
    /// Whether a wide Reader shows its pages beside the source.
    pub page_rail: bool,
    /// The language of the interface, as its tag. `None` follows the system. It belongs to this device.
    pub interface_language: Option<String>,
    /// What every environment draws around words.
    pub marks: Vec<WordMarks>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ThemeColors {
    pub background: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub on_accent: String,
    pub border: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ThemeDocument {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub colors: ThemeColors,
    pub radius: u32,
    pub text_scale: f32,
    #[serde(default = "default_spacing_scale")]
    pub spacing_scale: f32,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, unknown>"))]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

impl ThemeDocument {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("Unsupported theme schema version".into());
        }
        if self.id.is_empty() || self.id.len() > 128 || self.id.chars().any(char::is_control) {
            return Err("Theme id must contain 1–128 bytes without control characters".into());
        }
        if self.name.trim().is_empty()
            || self.name.len() > 256
            || self.name.chars().any(char::is_control)
        {
            return Err("Theme name must contain 1–256 bytes without control characters".into());
        }
        let colors = [
            &self.colors.background,
            &self.colors.surface,
            &self.colors.text,
            &self.colors.muted,
            &self.colors.accent,
            &self.colors.on_accent,
            &self.colors.border,
        ];
        if colors.iter().any(|c| {
            !(c.len() == 7 || c.len() == 9)
                || !c.starts_with('#')
                || !c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        }) {
            return Err("Theme colors must be #RRGGBB or #RRGGBBAA".into());
        }
        if self.radius > 48
            || !self.text_scale.is_finite()
            || !(0.8..=2.0).contains(&self.text_scale)
        {
            return Err("Theme radius or text scale is outside the supported range".into());
        }
        if !self.spacing_scale.is_finite() || !(0.75..=1.5).contains(&self.spacing_scale) {
            return Err("Theme spacing scale must be between 0.75 and 1.5".into());
        }
        if serde_json::to_vec(&self.extensions)
            .map_err(|e| e.to_string())?
            .len()
            > 16_384
        {
            return Err("Theme extensions exceed 16 KiB".into());
        }
        Ok(())
    }
}

fn default_spacing_scale() -> f32 {
    1.0
}

impl Default for ThemeDocument {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../../resources/themes/quartz.json"))
            .expect("the checked-in built-in theme must be valid")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct PackageSummary {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The writing its name quotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub writing: Option<history::WritingTag>,
    pub version: String,
    pub capabilities: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Snapshot {
    pub protocol_version: u32,
    pub revision: u32,
    pub theme: ThemeDocument,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub view_preferences: Option<ViewPreferences>,
    pub code_policy: String,
    pub catalog_configured: bool,
    pub installed_packages: Vec<PackageSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_issues: Vec<PackageIssue>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct PackageIssue {
    pub package_id: String,
    /// What it was called when it was installed, if that can still be read.
    pub name: Option<String>,
    pub failure: Failure,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct PackageInstallCommand {
    pub package_id: String,
    pub command_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum PackageInstallPhase {
    Downloading,
    Validating,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct PackageInstallStatus {
    pub command: PackageInstallCommand,
    pub phase: PackageInstallPhase,
    pub downloaded_bytes: u32,
    pub total_bytes: Option<u32>,
    /// Why it did not get to its end.
    pub failure: Option<Failure>,
}
