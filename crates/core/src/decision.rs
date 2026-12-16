use crate::{CalibrationQuery, RetrievalPrediction, ReviewDirection, ReviewSessionId};
use serde::{Deserialize, Serialize};

pub const DECISION_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum LearningAction {
    Resume { #[serde(rename = "sessionId")] session_id: ReviewSessionId },
    Read { #[serde(rename = "sourceId")] source_id: String, title: String },
    Watch { #[serde(rename = "sourceId")] source_id: String, title: String },
    Conversation { #[serde(rename = "conversationId")] conversation_id: crate::ConversationId, title: String },
    Teach { mode: crate::ReviewMode, title: String },
    Maintain { mode: crate::ReviewMode, title: String },
    Diagnose { query: CalibrationQuery },
    Defer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct LearningOption {
    pub action: LearningAction,
    pub effort_seconds: u32,
    pub interruption_seconds: u32,
    /// Scenario value, not an empirically fitted intervention effect.
    pub instruction_value: f64,
    pub information_value: f64,
    pub prediction: Option<RetrievalPrediction>,
    pub direction: Option<ReviewDirection>,
    pub capability_label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct LearningDecision {
    pub predictor_version: u32,
    pub policy_version: u32,
    pub selected: u32,
    pub options: Vec<LearningOption>,
    pub daily_minutes: Option<u32>,
    pub deadline: Option<String>,
    pub goal_label: Option<String>,
    pub learning_available: bool,
}

impl LearningOption {
    pub fn context(action: LearningAction) -> Self {
        Self {
            action,
            effort_seconds: 0,
            interruption_seconds: 0,
            instruction_value: 0.0,
            information_value: 0.0,
            prediction: None,
            direction: None,
            capability_label: None,
        }
    }

    fn value(&self, deadline_close: bool) -> f64 {
        match self.action {
            LearningAction::Resume { .. } => 1.0,
            // Require a positive case to switch away from useful existing work.
            LearningAction::Read { .. } | LearningAction::Watch { .. } | LearningAction::Conversation { .. } => 0.034,
            LearningAction::Defer => 0.0,
            LearningAction::Teach { .. } | LearningAction::Maintain { .. } | LearningAction::Diagnose { .. } => {
                let opportunity_cost = f64::from(self.effort_seconds + self.interruption_seconds) * 0.00035;
                self.instruction_value * if deadline_close { 1.25 } else { 1.0 }
                    + self.information_value - opportunity_cost
            }
        }
    }
}

impl LearningDecision {
    pub fn select(&mut self, deadline_close: bool) {
        let fits = |option: &LearningOption| {
            self.daily_minutes.is_none_or(|minutes| {
                option.effort_seconds + option.interruption_seconds <= minutes * 60
            })
        };
        // Input order breaks ties, including two equally useful saved sources.
        self.selected = self.options.iter().enumerate().filter(|(_, option)| fits(option))
            .max_by(|(a, left), (b, right)| {
                left.value(deadline_close).total_cmp(&right.value(deadline_close)).then_with(|| b.cmp(a))
            })
            .and_then(|(i, _)| u32::try_from(i).ok())
            .unwrap_or(0);
    }
}

/// Decision value of a binary result for one operational “practise vs leave”
/// choice. Only diagnosis gets this term; feedback/learning is not credited again.
pub fn diagnostic_value() -> f64 {
    let chance = 0.5;
    let benefit = |p: f64| (0.6 - p).max(0.0);
    let recalled = 0.8 * chance + 0.25 * (1.0 - chance);
    let fluent = 0.8 * chance / recalled;
    let missed = 0.2 * chance / (1.0 - recalled);
    (recalled * benefit(fluent) + (1.0 - recalled) * benefit(missed) - benefit(chance)) * 0.25
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadline_favors_scoped_practice_only_if_it_fits_and_no_work_is_admitted() {
        let source = LearningAction::Read { source_id: "book".into(), title: "Letters".into() };
        let practice = LearningAction::Teach {
            mode: crate::ReviewMode::Practice {
                items: vec![crate::PracticeItem { material_id: crate::MaterialId("item".into()), source: None }],
            },
            title: "Remember the word".into(),
        };
        let mut report = LearningDecision {
            predictor_version: crate::PREDICTOR_VERSION, policy_version: DECISION_VERSION, selected: 0,
            options: vec![
                LearningOption::context(source),
                LearningOption {
                    effort_seconds: 45, interruption_seconds: 30, instruction_value: 0.05,
                    ..LearningOption::context(practice)
                },
                LearningOption::context(LearningAction::Defer),
            ],
            daily_minutes: Some(2), deadline: Some("2027-02-03".into()),
            goal_label: Some("Read personal letters".into()), learning_available: true,
        };
        report.select(false);
        assert!(matches!(report.options[usize::try_from(report.selected).unwrap()].action, LearningAction::Read { .. }));
        report.select(true);
        assert!(matches!(report.options[usize::try_from(report.selected).unwrap()].action, LearningAction::Teach { .. }));
        report.daily_minutes = Some(1);
        report.select(true);
        assert!(matches!(report.options[usize::try_from(report.selected).unwrap()].action, LearningAction::Read { .. }));
        report.daily_minutes = Some(2);
        report.options.push(LearningOption::context(LearningAction::Resume { session_id: ReviewSessionId("admitted".into()) }));
        report.select(true);
        assert!(matches!(report.options[usize::try_from(report.selected).unwrap()].action, LearningAction::Resume { .. }));
    }
}
