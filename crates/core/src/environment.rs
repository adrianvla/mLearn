//! Where the learner is. It decides what is possible and what an interruption costs, and stores
//! no knowledge.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Environment {
    Review,
    Practice,
    Assessment,
    WordSync,
    Reader,
    Watch,
    Messenger,
    Knowledge,
    /// Another program. The origin of the event says which.
    Outside,
}

/// The environment an event names. An event is read and passed on also if a newer version of
/// mLearn saved it somewhere this one does not know.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SavedEnvironment {
    Here(Environment),
    Newer(String),
}

impl SavedEnvironment {
    /// Nothing: only a newer version knows it.
    #[must_use]
    pub const fn known(&self) -> Option<Environment> {
        match self {
            Self::Here(environment) => Some(*environment),
            Self::Newer(_) => None,
        }
    }

    pub(crate) fn is_named(&self) -> bool {
        match self {
            Self::Here(_) => true,
            Self::Newer(name) => !name.is_empty(),
        }
    }
}

impl From<Environment> for SavedEnvironment {
    fn from(environment: Environment) -> Self {
        Self::Here(environment)
    }
}
