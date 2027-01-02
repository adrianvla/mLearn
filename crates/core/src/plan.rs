//! A learner's Plan scope over a package outcome and the evidence reports read for it:
//! coverage, what cannot be concluded, and assessment draws and results.
use crate::{AssessmentFeedback, AssessmentGrading, OutcomeProvenance, ReviewSessionId, ItemPracticeItem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

macro_rules! record {
    ($name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

// A learner's chosen outcome subset with its deadline and available time.
// Not a free-form goal: every field resolves to package identities or a real constraint.
record!(PlanGoal {
    package_id: String,
    outcome_id: String,
    groups: Vec<String>,
    /// Calendar date `YYYY-MM-DD`; it changes action selection, not evidence.
    deadline: Option<String>,
    daily_minutes: Option<u32>,
    revision: u32
});

impl PlanGoal {
    pub fn validate(&self) -> Result<(), String> {
        let bounded = |value: &str| !value.is_empty() && value.len() <= 512;
        let mut seen = BTreeSet::new();
        if !bounded(&self.package_id)
            || !bounded(&self.outcome_id)
            || self.groups.is_empty()
            || self.groups.len() > 64
            || self.groups.iter().any(|id| !bounded(id) || !seen.insert(id))
            || self.daily_minutes.is_some_and(|m| !(1..=1440).contains(&m))
            || self.deadline.as_deref().is_some_and(|d| !calendar_date(d))
        {
            return Err("Invalid Plan scope".into());
        }
        Ok(())
    }
}

fn calendar_date(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    let [year, month, day] = parts.as_slice() else { return false };
    let number = |text: &str, digits: usize| {
        (text.len() == digits && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    let (Some(year), Some(month), Some(day)) = (number(year, 4), number(month, 2), number(day, 2)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (2000..=2200).contains(&year) && (1..=days).contains(&day)
}

record!(PlanGoalSave {
    command_id: String,
    /// `goal.revision` is the expected stored revision; 0 creates the goal.
    goal: PlanGoal
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum GroupAvailability {
    Available,
    Unavailable { reason: GroupUnavailable },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum GroupUnavailable {
    /// The package declares this part of the outcome but supplies no members.
    Unsupplied,
    /// The installed catalog does not list the referenced level or scope.
    NotInCatalog,
}

record!(GroupCoverage {
    group: String,
    label: String,
    availability: GroupAvailability,
    items: u32,
    /// Members also in another selected group, counted once in the distinct total.
    shared: u32
});

// How many items are in each state.
record!(CoverageCounts {
    known: u32,
    inferred_known: u32,
    inferred_unknown: u32,
    unknown: u32,
    untracked: u32
});

record!(RequirementCoverage {
    requirement: String,
    label: String,
    ability: String,
    counts: CoverageCounts,
    unavailable_groups: Vec<String>
});

/// Why an assessment cannot be taken for this goal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AssessmentGap {
    /// It asks about groups that are not part of the goal.
    OutsideGoal,
    /// The package does not have a group that it asks about.
    NoGroup,
    TooFew { section: String },
}

record!(AssessmentAvailability {
    assessment: String,
    label: String,
    time_limit_seconds: Option<u32>,
    grading: AssessmentGrading,
    /// Options per item of the package's checked choice form, where it offers one.
    checked_options: Option<u32>,
    items: u32,
    unavailable: Option<AssessmentGap>
});

/// What the available definition, scoring and evidence cannot establish.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum EvidenceLimit {
    NotOfficial { provenance: OutcomeProvenance },
    NoSuccessCondition,
    UnavailableGroup { group: String, label: String },
    ClaimsAreNotMeasurements { count: u32 },
    /// Nobody said anything about them, and no answer did.
    Untracked { count: u32 },
    SelfGraded,
    Sample { drawn: u32, pool: u32, section: String },
    NoPassMark { section: String },
    LateNotScored { count: u32 },
    Unanswered { count: u32 },
    /// Practice is no exam and does not foretell one.
    PracticeOnly,
}

record!(ScopeCoverage {
    package_id: String,
    package_revision: String,
    outcome_id: String,
    groups: Vec<GroupCoverage>,
    distinct_items: u32,
    overlapping_items: u32,
    requirements: Vec<RequirementCoverage>,
    assessments: Vec<AssessmentAvailability>,
    limits: Vec<EvidenceLimit>
});

record!(AssessmentQuery {
    package_id: String,
    outcome_id: String,
    assessment_id: String,
    /// The package's checked choice form instead of the self-graded one.
    #[serde(default)]
    checked: bool
});

// The fixed items of one section, drawn before the session starts. A checked run
// also fixes each item's alternatives, in item order.
record!(AssessmentDraw {
    section: String,
    items: Vec<ItemPracticeItem>,
    #[serde(default)]
    choices: Vec<crate::ChoiceRequest>
});

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AssessmentItemOutcome {
    Correct,
    Incorrect,
    Late,
    Unanswered,
}

record!(AssessmentItemResult {
    item_id: String,
    label: String,
    outcome: AssessmentItemOutcome
});

record!(AssessmentSectionResult {
    section: String,
    label: String,
    ability: String,
    pool: u32,
    minimum_correct: Option<u32>,
    /// Present only where a pass mark exists and the section is finished.
    met: Option<bool>,
    items: Vec<AssessmentItemResult>
});

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AssessmentProgress {
    InProgress,
    Finished,
    Ended,
}

record!(AssessmentResult {
    session_id: ReviewSessionId,
    query: AssessmentQuery,
    label: String,
    package_revision: String,
    grading: AssessmentGrading,
    feedback: AssessmentFeedback,
    time_limit_seconds: Option<u32>,
    elapsed_seconds: u32,
    paused_seconds: u32,
    progress: AssessmentProgress,
    sections: Vec<AssessmentSectionResult>,
    limits: Vec<EvidenceLimit>
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_scope_rejects_invalid_dates_and_duplicate_groups() {
        let goal = |deadline: &str, groups: Vec<&str>| PlanGoal {
            package_id: "p".into(), outcome_id: "p:list".into(),
            groups: groups.into_iter().map(Into::into).collect(),
            deadline: Some(deadline.into()), daily_minutes: Some(20), revision: 0,
        };
        assert!(goal("2028-02-29", vec!["p:a"]).validate().is_ok());
        assert!(goal("2027-02-29", vec!["p:a"]).validate().is_err());
        assert!(goal("2027-13-01", vec!["p:a"]).validate().is_err());
        assert!(goal("2027-01-01", vec!["p:a", "p:a"]).validate().is_err());
    }
}
