//! Package-defined outcomes: curricula and lists with their groups, requirements
//! and assessment blueprints. Packages declare them; core resolves membership and
//! evidence by stable identities, never by language, and never invents calibration.
use crate::CollectionDescription;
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

/// Where a definition comes from. Only an assessment mapping may relate results
/// to an external assessment, and even then practice accuracy is not its score.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum OutcomeProvenance {
    CommunityList,
    AuthoredCurriculum,
    AssessmentMapping,
}

/// A group's members by package metadata. `Unsupplied` is part of the outcome
/// the package cannot provide; it stays visible and never broadens the target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum OutcomeMember {
    Level {
        #[serde(rename = "scaleId")]
        scale_id: String,
        level: String,
    },
    Scope {
        id: String,
    },
    Unsupplied {
        reason: String,
    },
}

record!(OutcomeGroup {
    id: String,
    label: String,
    member: OutcomeMember
});

// One conjunct of the outcome: every listed group under one ability.
record!(OutcomeRequirement {
    id: String,
    label: String,
    groups: Vec<String>,
    ability: String
});

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AssessmentGrading {
    /// The learner grades each response after the answer is shown.
    SelfGraded,
    /// A package validator checks each typed response.
    Validated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum AssessmentFeedback {
    AnswerAfterEachResponse,
    AfterCompletion,
}

record!(AssessmentSection {
    id: String,
    label: String,
    group: String,
    ability: String,
    items: u32,
    /// A pass mark only where the source defines one; absent means none exists.
    minimum_correct: Option<u32>
});

// A checked form the package offers beside `grading`: the learner picks one of
// `options` answers, the others drawn from the section's own list, and the
// package validator checks the pick.
record!(AssessmentChoice {
    options: u32
});

record!(AssessmentBlueprint {
    id: String,
    label: String,
    sections: Vec<AssessmentSection>,
    /// Active time; pauses are recorded and excluded. Absent means untimed.
    time_limit_seconds: Option<u32>,
    grading: AssessmentGrading,
    #[serde(default)]
    choice: Option<AssessmentChoice>,
    feedback: AssessmentFeedback,
    attribution: String
});

record!(OutcomeDefinition {
    id: String,
    label: String,
    provenance: OutcomeProvenance,
    attribution: String,
    groups: Vec<OutcomeGroup>,
    requirements: Vec<OutcomeRequirement>,
    assessments: Vec<AssessmentBlueprint>,
    /// The package's own statement of what its definition cannot establish.
    limitations: String
});

impl OutcomeDefinition {
    pub fn validate(&self, package: &str, catalog: &CollectionDescription) -> Result<(), String> {
        let text = |value: &str, limit: usize| !value.is_empty() && value.len() <= limit;
        let qualified = |id: &str| text(id, 512) && id.starts_with(&format!("{package}:"));
        let invalid = |what: &str| Err(format!("Invalid outcome {what}"));
        if !qualified(&self.id)
            || !text(&self.label, 256)
            || !text(&self.attribution, 2048)
            || !text(&self.limitations, 2048)
            || self.groups.is_empty()
            || self.groups.len() > 64
            || self.requirements.len() > 64
            || self.assessments.len() > 64
        {
            return invalid("definition");
        }
        let abilities: BTreeSet<_> = catalog.abilities.iter().map(|c| &c.id).collect();
        let mut groups = BTreeSet::new();
        for group in &self.groups {
            let member = match &group.member {
                OutcomeMember::Level { scale_id, level } => qualified(scale_id) && text(level, 128),
                OutcomeMember::Scope { id } => qualified(id),
                OutcomeMember::Unsupplied { reason } => text(reason, 512),
            };
            if !qualified(&group.id) || !text(&group.label, 256) || !member || !groups.insert(&group.id) {
                return invalid("group");
            }
        }
        let mut ids = BTreeSet::new();
        for requirement in &self.requirements {
            if !qualified(&requirement.id)
                || !text(&requirement.label, 256)
                || requirement.groups.is_empty()
                || requirement.groups.iter().any(|id| !groups.contains(id))
                || !abilities.contains(&requirement.ability)
                || !ids.insert(&requirement.id)
            {
                return invalid("requirement");
            }
        }
        for blueprint in &self.assessments {
            let mut sections = BTreeSet::new();
            if !qualified(&blueprint.id)
                || !text(&blueprint.label, 256)
                || !text(&blueprint.attribution, 2048)
                || blueprint.sections.is_empty()
                || blueprint.sections.len() > 16
                || blueprint.time_limit_seconds.is_some_and(|s| !(30..=14_400).contains(&s))
                || blueprint.choice.as_ref().is_some_and(|choice| !(2..=8).contains(&choice.options)
                    || blueprint.grading != AssessmentGrading::SelfGraded)
                || !ids.insert(&blueprint.id)
                || blueprint.sections.iter().any(|section| {
                    !qualified(&section.id)
                        || !text(&section.label, 256)
                        || !groups.contains(&section.group)
                        || !abilities.contains(&section.ability)
                        || !(1..=64).contains(&section.items)
                        || section.minimum_correct.is_some_and(|m| m == 0 || m > section.items)
                        || !sections.insert(&section.id)
                })
            {
                return invalid("assessment");
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn assessment(&self, id: &str) -> Option<&AssessmentBlueprint> {
        self.assessments.iter().find(|value| value.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Ability;

    fn catalog() -> CollectionDescription {
        CollectionDescription {
            abilities: vec![Ability {
                id: "p:read".into(),
                label: "Reading".into(),
                kind: "read".into(),
                end: crate::history::End::parse("sense").unwrap(),
            }],
            word_sync_abilities: None,
            kinds: vec![],
            scopes: vec![],
            levels: vec![],
            outcomes: None,
        }
    }

    fn outcome() -> OutcomeDefinition {
        OutcomeDefinition {
            id: "p:list".into(),
            label: "List".into(),
            provenance: OutcomeProvenance::CommunityList,
            attribution: "Source".into(),
            groups: vec![
                OutcomeGroup { id: "p:a".into(), label: "A".into(), member: OutcomeMember::Level { scale_id: "p:scale".into(), level: "1".into() } },
                OutcomeGroup { id: "p:b".into(), label: "B".into(), member: OutcomeMember::Unsupplied { reason: "No items".into() } },
            ],
            requirements: vec![OutcomeRequirement { id: "p:r".into(), label: "R".into(), groups: vec!["p:a".into()], ability: "p:read".into() }],
            assessments: vec![AssessmentBlueprint {
                id: "p:check".into(), label: "Check".into(), time_limit_seconds: Some(300),
                grading: AssessmentGrading::SelfGraded, feedback: AssessmentFeedback::AnswerAfterEachResponse,
                choice: Some(AssessmentChoice { options: 4 }),
                attribution: "Derived".into(),
                sections: vec![AssessmentSection { id: "p:s".into(), label: "S".into(), group: "p:a".into(), ability: "p:read".into(), items: 10, minimum_correct: None }],
            }],
            limitations: "Not official".into(),
        }
    }

    #[test]
    fn outcome_references_resolve_inside_the_package_definition() {
        assert_eq!(outcome().validate("p", &catalog()), Ok(()));
        let mut foreign = outcome();
        foreign.requirements[0].groups = vec!["p:missing".into()];
        assert!(foreign.validate("p", &catalog()).is_err());
        let mut ability = outcome();
        ability.assessments[0].sections[0].ability = "p:listen".into();
        assert!(ability.validate("p", &catalog()).is_err());
        let mut pass_mark = outcome();
        pass_mark.assessments[0].sections[0].minimum_correct = Some(11);
        assert!(pass_mark.validate("p", &catalog()).is_err());
        let mut single = outcome();
        single.assessments[0].choice = Some(AssessmentChoice { options: 1 });
        assert!(single.validate("p", &catalog()).is_err(), "a checked choice needs an alternative");
        assert!(outcome().validate("other", &catalog()).is_err());
    }
}
