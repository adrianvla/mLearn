//! The package's outcome over its reference vocabulary levels. Membership is the
//! existing level data; parts of the test this package cannot supply are declared
//! as unsupplied, and the checks are package-derived practice forms, not test forms.
use super::{presentation, PACKAGE};
use mlearn_core::{
    AssessmentBlueprint, AssessmentChoice, AssessmentFeedback, AssessmentGrading,
    AssessmentSection, OutcomeDefinition, OutcomeGroup, OutcomeMember, OutcomeProvenance,
    OutcomeRequirement,
};

const CHECK_ITEMS: u32 = 10;
/// The checked form shows four written forms: the answer and three from the same level.
const CHECK_OPTIONS: u32 = 4;
const CHECK_SECONDS: u32 = 300;
const CHECK_SOURCE: &str = "Drawn by this package from the reference list; item count and time \
     are mLearn pacing, not an official test form or timing";

fn id(name: &str) -> String {
    format!("{PACKAGE}:jlpt-reference/{name}")
}

fn check(level: u32, timed: bool) -> AssessmentBlueprint {
    let label = presentation::vocabulary_level(level).label;
    AssessmentBlueprint {
        id: id(&format!(
            "{}-n{level}",
            if timed { "timed" } else { "check" }
        )),
        label: if timed {
            format!("{label} timed vocabulary check")
        } else {
            format!("{label} vocabulary check")
        },
        sections: vec![AssessmentSection {
            id: id(&format!("section-n{level}")),
            label: format!("{label} vocabulary"),
            group: id(&format!("vocabulary-n{level}")),
            capability: format!("{PACKAGE}:spelling"),
            items: CHECK_ITEMS,
            minimum_correct: None,
        }],
        time_limit_seconds: timed.then_some(CHECK_SECONDS),
        grading: AssessmentGrading::SelfGraded,
        choice: Some(AssessmentChoice {
            options: CHECK_OPTIONS,
        }),
        feedback: AssessmentFeedback::AnswerAfterEachResponse,
        attribution: CHECK_SOURCE.into(),
    }
}

pub(super) fn reference_vocabulary() -> OutcomeDefinition {
    let levels = (1..=5).rev();
    let unsupplied = |name: &str, label: &str, reason: &str| OutcomeGroup {
        id: id(name),
        label: label.into(),
        member: OutcomeMember::Unsupplied {
            reason: reason.into(),
        },
    };
    let mut groups: Vec<_> = levels
        .clone()
        .map(|level| {
            let value = presentation::vocabulary_level(level);
            OutcomeGroup {
                id: id(&format!("vocabulary-n{level}")),
                label: format!("{} vocabulary", value.label),
                member: OutcomeMember::Level {
                    scale_id: value.scale_id,
                    level: value.level,
                },
            }
        })
        .collect();
    groups.extend([
        unsupplied(
            "kanji",
            "Kanji by level",
            "This package has no level list for characters",
        ),
        unsupplied(
            "grammar",
            "Grammar",
            "This package supplies no grammar items",
        ),
        unsupplied(
            "listening",
            "Listening",
            "This package has no listening tasks",
        ),
    ]);
    OutcomeDefinition {
        id: id("vocabulary"),
        label: "JLPT vocabulary (reference list)".into(),
        provenance: OutcomeProvenance::CommunityList,
        attribution: presentation::LEVEL_SOURCE.into(),
        requirements: levels
            .clone()
            .map(|level| OutcomeRequirement {
                id: id(&format!("recognize-n{level}")),
                label: format!(
                    "Recognize {} vocabulary in writing",
                    presentation::vocabulary_level(level).label
                ),
                groups: vec![id(&format!("vocabulary-n{level}"))],
                capability: format!("{PACKAGE}:spelling"),
            })
            .collect(),
        assessments: levels
            .flat_map(|level| [check(level, false), check(level, true)])
            .collect(),
        groups,
        limitations:
            "Results are practice evidence; they are not JLPT scores and do not predict a pass."
                .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_groups_resolve_to_declared_levels_and_gaps_stay_unsupplied() {
        let catalog = super::super::catalog::description().unwrap();
        let outcome = reference_vocabulary();
        outcome.validate(PACKAGE, &catalog).unwrap();
        let (levels, unsupplied): (Vec<_>, Vec<_>) = outcome
            .groups
            .iter()
            .partition(|group| matches!(group.member, OutcomeMember::Level { .. }));
        assert_eq!((levels.len(), unsupplied.len()), (5, 3));
        for group in levels {
            let OutcomeMember::Level { scale_id, level } = &group.member else {
                unreachable!()
            };
            assert!(catalog
                .levels
                .iter()
                .any(|value| &value.scale_id == scale_id && &value.level == level));
        }
        assert!(outcome.assessments.iter().all(|check| check.grading
            == AssessmentGrading::SelfGraded
            && check.choice
                == Some(AssessmentChoice {
                    options: CHECK_OPTIONS
                })
            && check
                .sections
                .iter()
                .all(|section| section.minimum_correct.is_none())));
    }
}
