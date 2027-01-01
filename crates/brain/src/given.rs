//! What the language package and the app tell the brain. Every name is opaque.
use mlearn_core::{
    Environment,
    history::{Dot, LinkEnd, Need, Scaffold},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The part of the language that matters here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    pub links: BTreeMap<LinkEnd, AbilityFacts>,
    #[serde(default)]
    pub inferences: Vec<Inference>,
    #[serde(default)]
    pub confusions: Vec<Confusion>,
    /// Two names for the same link, across releases.
    #[serde(default)]
    pub renamed: Vec<(LinkEnd, LinkEnd)>,
}

/// One link in one direction, as the package describes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityFacts {
    /// The kind of link and direction. Personal numbers are kept per kind.
    pub kind: String,
    /// What it belongs to. Links about the same thing can be asked together.
    pub about: Dot,
    /// How early people usually meet it: 0 first, 1 last. A starting guess, never evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<f64>,
    /// How often it comes up in ordinary use: its share of everything met there, above 0 and
    /// at most 1. A starting guess for how often it is needed, until the learner's own
    /// meetings say more. Missing: unknown, counts as often as the usual link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<f64>,
}

/// A way to work one link out from others. All of `from` is needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inference {
    pub to: LinkEnd,
    pub from: Vec<LinkEnd>,
    /// The kind of inference. How well it works is learned per kind.
    pub kind: String,
    /// How often it works for someone who manages all of `from`. Missing: unknown, counts as 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helps: Option<f64>,
}

/// Two links that are easily taken for each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confusion {
    pub one: LinkEnd,
    pub other: LinkEnd,
    pub kind: String,
    /// How often it makes someone fail who would otherwise be right. Missing: unknown, counts as 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confuses: Option<f64>,
}

/// One thing asked, before the answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub need: Need,
    /// What is on screen while it is asked.
    #[serde(default)]
    pub scaffolds: Vec<Scaffold>,
    /// How many options there are to choose from. 0: the learner makes the answer.
    #[serde(default)]
    pub options: u32,
    /// The links the wrong options belong to, where they have one.
    #[serde(default)]
    pub lures: Vec<LinkEnd>,
}

/// One thing that could be asked now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    /// The package's name for the question.
    pub task: String,
    /// Probes about the same thing can be one encounter.
    pub about: Dot,
    pub ask: Ask,
    /// What the learner has seen once the answer is shown, besides what was needed.
    #[serde(default)]
    pub shows: Vec<LinkEnd>,
    /// When something it asks for was last shown to the learner, in milliseconds.
    #[serde(default)]
    pub seen: BTreeMap<LinkEnd, i64>,
    /// How long it usually takes, with the answer shown afterwards.
    pub minutes: f64,
}

/// Where the learner is, and what asking costs there now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moment {
    pub environment: Environment,
    /// What being interrupted here costs, in minutes, on top of answering. 0: the learner has
    /// given the time already, so whatever helps is asked and nothing has to be worth its minutes.
    pub interruption: f64,
}

/// What the learner wants to manage. It changes what is asked, never what is believed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub name: String,
    pub links: Vec<LinkEnd>,
    /// How much it counts beside the other goals.
    pub weight: f64,
    pub counts: Counts,
}

/// On which days it counts that the links of a goal work.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Counts {
    /// At this moment only, such as a test, in milliseconds.
    At(i64),
    /// Every day from now on until this moment.
    Until(i64),
    /// Every day from now on. Nothing says when it ends.
    Lasting,
}

impl Counts {
    /// Whether there is anything left to study for.
    #[must_use]
    pub fn is_open(self, now: i64) -> bool {
        match self {
            Self::At(end) | Self::Until(end) => end > now,
            Self::Lasting => true,
        }
    }
}
