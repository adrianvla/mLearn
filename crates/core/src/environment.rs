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

/// What can be drawn around every word of a text. The learner turns it on and off for each
/// environment.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum WordMark {
    Level,
    Reading,
}

/// What an environment draws around words now: what the learner chose, else its own default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct WordMarks {
    pub environment: Environment,
    pub level: bool,
    pub reading: bool,
    /// What the learner can turn on and off there. Settings has a switch for each.
    pub choices: Vec<WordMark>,
}

impl Environment {
    /// All of them. A new one does not compile until it stands in this order.
    pub fn every() -> impl Iterator<Item = Self> {
        std::iter::successors(Some(Self::Review), |one| match one {
            Self::Review => Some(Self::Practice),
            Self::Practice => Some(Self::Assessment),
            Self::Assessment => Some(Self::WordSync),
            Self::WordSync => Some(Self::Reader),
            Self::Reader => Some(Self::Watch),
            Self::Watch => Some(Self::Messenger),
            Self::Messenger => Some(Self::Knowledge),
            Self::Knowledge => Some(Self::Outside),
            Self::Outside => None,
        })
    }

    /// What is drawn around its words until the learner chooses, and what there is to choose. A
    /// level in the middle of a text costs attention that belongs to the text, a subtitle leaves
    /// room for it. Nothing: no text is drawn there word by word.
    #[must_use]
    pub fn marks(self) -> Option<WordMarks> {
        use WordMark::{Level, Reading};
        let (level, reading, choices) = match self {
            Self::Reader => (false, true, vec![Level, Reading]),
            Self::Watch => (true, true, vec![Level, Reading]),
            // Nothing is drawn around a message until the learner asks for it. Then this is.
            Self::Messenger => (false, true, vec![Level, Reading]),
            // In a list the reading belongs to the name of the word.
            Self::Knowledge => (false, true, vec![Level]),
            Self::Review | Self::Practice | Self::Assessment | Self::WordSync | Self::Outside => {
                return None;
            }
        };
        Some(WordMarks {
            environment: self,
            level,
            reading,
            choices,
        })
    }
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
