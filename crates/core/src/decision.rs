//! What to do next, for Home and Plan.
use crate::ReviewSessionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum LearningAction {
    Resume {
        #[serde(rename = "sessionId")]
        session_id: ReviewSessionId,
    },
    /// Review has something that is worth its minutes and does not wait well.
    Review,
    Read {
        #[serde(rename = "sourceId")]
        source_id: String,
        title: String,
    },
    Watch {
        #[serde(rename = "sourceId")]
        source_id: String,
        title: String,
    },
    Conversation {
        #[serde(rename = "conversationId")]
        conversation_id: crate::ConversationId,
        title: String,
    },
    Defer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct LearningDecision {
    pub action: LearningAction,
    /// What else is possible.
    pub others: Vec<LearningAction>,
    /// mLearn is still working out what is worth asking. Ask again in a moment.
    pub getting_ready: bool,
    pub daily_minutes: Option<u32>,
    pub deadline: Option<String>,
    pub goal_label: Option<String>,
    pub learning_available: bool,
}
