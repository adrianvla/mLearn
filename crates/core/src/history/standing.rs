//! The five states, from the newest clear evidence.
use super::{Finding, Got, Judge, Said, Statement};
use serde::{Deserialize, Serialize};

/// "Inferred" is shown with a "?": it comes from mLearn, not from the learner.
/// It says nothing about how sure mLearn is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum KnowledgeState {
    #[default]
    Untracked,
    Known,
    Unknown,
    InferredKnown,
    InferredUnknown,
}

impl KnowledgeState {
    /// The same text as in the contracts.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Untracked => "untracked",
            Self::Known => "known",
            Self::Unknown => "unknown",
            Self::InferredKnown => "inferred_known",
            Self::InferredUnknown => "inferred_unknown",
        }
    }
}

/// One piece of clear evidence, and the moment it counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mark {
    pub state: KnowledgeState,
    pub at: i64,
}

/// What the learner said last and the newest clear answer about one link.
/// It records what happened last; how much has faded since is never part of it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Standing {
    pub said: Option<Mark>,
    pub answer: Option<Mark>,
    /// Answered at least once without help, also where that set no state.
    pub tested: bool,
}

impl Standing {
    #[must_use]
    pub fn of(statements: &[Statement]) -> Self {
        let mut standing = Self::default();
        for statement in statements {
            standing.take(statement);
        }
        standing
    }

    /// Adds a statement that counts later than everything taken before.
    pub fn take(&mut self, statement: &Statement) {
        let at = statement.at;
        match &statement.finding {
            Finding::Said(Said::Known(_)) => {
                self.said = Some(Mark {
                    state: KnowledgeState::Known,
                    at,
                });
            }
            Finding::Said(Said::Unknown(_)) => {
                self.said = Some(Mark {
                    state: KnowledgeState::Unknown,
                    at,
                });
            }
            Finding::Said(Said::Withdraw(_)) => self.said = None,
            Finding::Said(Said::Wrong(_)) => *self = Self::default(),
            Finding::Said(Said::Hook { .. } | Said::Mixed { .. } | Said::Bad { .. }) => {}
            Finding::Result { outcomes, clear } => {
                self.tested |= outcomes.iter().any(|outcome| {
                    outcome.help.is_none() && !matches!(outcome.got, Got::Skip | Got::Unjudged)
                });
                if let Some(state) = clear.and_then(|(judge, got)| answered(judge, got)) {
                    self.answer = Some(Mark { state, at });
                }
            }
            Finding::Joint(_) | Finding::Given => {}
        }
    }

    /// The evidence the state rests on.
    #[must_use]
    pub fn mark(&self) -> Option<Mark> {
        match (self.said, self.answer) {
            (Some(said), Some(answer)) if answer.at > said.at => Some(answer),
            (said, answer) => said.or(answer),
        }
    }

    /// Whether the state is what the learner said, and no answer came later. Only that can be
    /// taken back: an answer stays, and can only be corrected.
    #[must_use]
    pub fn is_said(&self) -> bool {
        self.said.is_some() && self.mark() == self.said
    }

    #[must_use]
    pub fn state(&self) -> KnowledgeState {
        self.mark().map(|mark| mark.state).unwrap_or_default()
    }
}

/// A near miss sets no state. Only the learner's own rating goes without the "?".
fn answered(judge: Judge, got: Got) -> Option<KnowledgeState> {
    match (got, judge) {
        (Got::Right, Judge::Learner) => Some(KnowledgeState::Known),
        (Got::Right, Judge::Check | Judge::Outside) => Some(KnowledgeState::InferredKnown),
        (Got::Wrong, Judge::Learner) => Some(KnowledgeState::Unknown),
        (Got::Wrong, Judge::Check | Judge::Outside) => Some(KnowledgeState::InferredUnknown),
        (Got::Part | Got::Shaky | Got::Skip | Got::Unjudged, _) => None,
    }
}
