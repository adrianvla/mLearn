#[path = "support/links.rs"]
pub mod links;
#[path = "support/review.rs"]
pub mod support;
use links::link;
use mlearn_core::*;
use mlearn_storage::{ProfileStore, StorageError};
use std::collections::BTreeMap;
use support::{mutation, response};

const PACKAGE: &str = "example.language";
const REVISION: &str = "revision-one";

fn id(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

fn level(level: &str) -> OutcomeMember {
    OutcomeMember::Level {
        scale_id: id("scale"),
        level: level.into(),
    }
}

fn group(name: &str, member: OutcomeMember) -> OutcomeGroup {
    OutcomeGroup {
        id: id(name),
        label: format!("Group {name}"),
        member,
    }
}

fn check(
    name: &str,
    group: &str,
    time_limit_seconds: Option<u32>,
    minimum_correct: Option<u32>,
) -> AssessmentBlueprint {
    AssessmentBlueprint {
        id: id(name),
        label: format!("Check {name}"),
        sections: vec![AssessmentSection {
            id: id(&format!("{name}-section")),
            label: format!("Section {name}"),
            group: id(group),
            capability: id("meaning"),
            items: 3,
            minimum_correct,
        }],
        time_limit_seconds,
        grading: AssessmentGrading::SelfGraded,
        choice: None,
        feedback: AssessmentFeedback::AnswerAfterEachResponse,
        attribution: "Original storage fixture".into(),
    }
}

// Twenty targets: level 1 holds 0..12, level 2 holds 8..20, so four overlap.
fn catalog(store: &mut ProfileStore) {
    let label = |name: &str| LinguisticLabel {
        id: id(name),
        label: name.into(),
        color: None,
        attribution: "Fixture".into(),
    };
    let description = CollectionDescription {
        calibration_capabilities: Some(vec![id("meaning")]),
        capabilities: vec![Capability {
            id: id("meaning"),
            label: "Meaning".into(),
        }],
        kinds: vec![label("lexeme")],
        scopes: vec![],
        levels: ["1", "2"]
            .map(|value| InlineLevel {
                scale_id: id("scale"),
                level: value.into(),
                label: format!("Level {value}"),
                rank: 1,
                attribution: "Fixture".into(),
            })
            .into(),
        outcomes: Some(vec![OutcomeDefinition {
            id: id("list"),
            label: "Fixture list".into(),
            provenance: OutcomeProvenance::CommunityList,
            attribution: "Original storage fixture".into(),
            groups: vec![
                group("one", level("1")),
                group("two", level("2")),
                group(
                    "unsupplied",
                    OutcomeMember::Unsupplied {
                        reason: "No items".into(),
                    },
                ),
                group("missing", level("9")),
            ],
            requirements: vec![
                OutcomeRequirement {
                    id: id("recognize"),
                    label: "Recognize".into(),
                    groups: vec![id("one"), id("two"), id("unsupplied")],
                    capability: id("meaning"),
                },
                OutcomeRequirement {
                    id: id("recognize-two"),
                    label: "Recognize two".into(),
                    groups: vec![id("two")],
                    capability: id("meaning"),
                },
            ],
            assessments: vec![
                check("timed", "one", Some(60), None),
                check("fixed", "two", None, Some(2)),
                AssessmentBlueprint {
                    choice: Some(AssessmentChoice { options: 4 }),
                    ..check("choice", "one", None, None)
                },
            ],
            limitations: "Fixture limitations".into(),
        }]),
    };
    store
        .begin_collection_catalog(PACKAGE, REVISION, &description, 20)
        .unwrap();
    let items = (0..20_u32)
        .map(|index| CollectionTarget {
            unasked: vec![],
            summary: ItemSummary {
                target_id: format!("entry-{index:03}"),
                title: format!("word {index}"),
                sound: None,
                reading: None,
                summary: format!("meaning {index}"),
                presentation: None,
            },
            kind: id("lexeme"),
            main: BTreeMap::from([(id("meaning"), link(&format!("entry-{index:03}"), "meaning"))]),
            scopes: vec![],
            levels: [(index < 12).then_some("1"), (index >= 8).then_some("2")]
                .into_iter()
                .flatten()
                .map(|value| CollectionLevelMembership {
                    scale_id: id("scale"),
                    level: value.into(),
                })
                .collect(),
            extensions: BTreeMap::new(),
        })
        .collect();
    store
        .put_collection_catalog_page(
            PACKAGE,
            REVISION,
            0,
            None,
            &CollectionCatalogPage {
                left_out: 0,
                items,
                next: None,
                total: 20,
            },
        )
        .unwrap();
}

fn goal(groups: &[&str]) -> PlanGoal {
    PlanGoal {
        package_id: PACKAGE.into(),
        outcome_id: id("list"),
        groups: groups.iter().map(|name| id(name)).collect(),
        deadline: Some("2027-07-04".into()),
        daily_minutes: Some(20),
        revision: 0,
    }
}

fn admissions(sections: &[AssessmentDraw]) -> Vec<ReviewAdmission> {
    let checked = sections.iter().any(|draw| !draw.choices.is_empty());
    ReviewMode::assessment_items(sections)
        .iter()
        .map(|item| {
            let tested = link(&item.target_id, "meaning");
            ReviewAdmission {
                meant: vec![],
                work_id: ReviewWorkId(item.target_id.clone()),
                subject: ReviewSubject::Target {
                    target_id: item.target_id.clone(),
                },
                package_id: PACKAGE.into(),
                package_version: "1".into(),
                package_revision: REVISION.into(),
                item: Some(item.target_id.clone()),
                source: None,
                probe: ReviewProbe {
                    id: "meaning".into(),
                    contract_version: 1,
                    direction: ReviewDirection::Written,
                    cue: "Original cue".into(),
                    answer: "Original answer".into(),
                    targets: vec![ReviewTarget {
                        id: "row".into(),
                        label: "Meaning".into(),
                        mnemonic: None,
                        link: tested.clone(),
                        ability: Some(id("meaning")),
                    }],
                    given_away: vec![],
                    required_media: None,
                    cue_writing: None,
                    answer_writing: Vec::new(),
                },
                task: Some(TaskContract {
                    response_spec: if checked {
                        ResponseSpec::ChoiceId {
                            options: (1..=4)
                                .map(|n| ChoiceOption {
                                    id: n.to_string(),
                                    label: format!("word {n}"),
                                    writing: None,
                                })
                                .collect(),
                        }
                    } else {
                        ResponseSpec::SelfReport
                    },
                    question: "one".into(),
                    stands_for: Default::default(),
                    solution_gives_away: vec![tested],
                    attribution: "Original storage fixture".into(),
                    limitations: "Retrospective recall only".into(),
                }),
            }
        })
        .collect()
}

fn query(name: &str, checked: bool) -> AssessmentQuery {
    AssessmentQuery {
        package_id: PACKAGE.into(),
        outcome_id: id("list"),
        assessment_id: id(name),
        checked,
    }
}

fn start(store: &mut ProfileStore, name: &str, now: i64) -> ReviewSession {
    begin(store, query(name, false), name, now)
}

fn begin(store: &mut ProfileStore, query: AssessmentQuery, name: &str, now: i64) -> ReviewSession {
    let sections = store.prepare_assessment(&query).unwrap();
    let start = ReviewStart {
        command_id: format!("start-{name}"),
        session_id: ReviewSessionId(name.into()),
        mode: ReviewMode::Assessment {
            query,
            sections: sections.clone(),
        },
    };
    store
        .review_start(&start, &admissions(&sections), now)
        .unwrap()
        .session
}

fn act(store: &mut ProfileStore, command: ReviewCommand, now: i64) -> ReviewSession {
    store.review_apply(&command, now).unwrap().session
}

fn answer(
    store: &mut ProfileStore,
    session: &ReviewSession,
    quality: AttemptQuality,
    now: i64,
) -> ReviewSession {
    let tag = session.revision;
    let encounter_id = session.encounter.as_ref().unwrap().id.clone();
    let revealed = act(
        store,
        ReviewCommand::Reveal {
            mutation: mutation(session, &format!("reveal-{tag}")),
            encounter_id,
            drawn: Vec::new(),
        },
        now,
    );
    let submitted = act(
        store,
        ReviewCommand::Submit {
            mutation: mutation(&revealed, &format!("submit-{tag}")),
            response: response(&revealed, Some(quality)),
        },
        now,
    );
    if submitted.state == ReviewSessionState::Active && submitted.encounter.is_none() {
        return store
            .review_next(&mutation(&submitted, &format!("next-{tag}")), now)
            .unwrap()
            .session;
    }
    submitted
}

fn open() -> (tempfile::TempDir, ProfileStore) {
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store);
    (directory, store)
}

#[test]
fn coverage_counts_overlap_once_and_never_broadens_unavailable_groups() {
    let (_directory, mut store) = open();
    links::say(
        &mut store,
        "claim",
        link("entry-000", "meaning"),
        Some(true),
    );
    let coverage = store
        .plan_coverage(&goal(&["one", "two", "unsupplied", "missing"]))
        .unwrap();
    assert_eq!(
        (coverage.distinct_targets, coverage.overlapping_targets),
        (20, 4)
    );
    let groups: Vec<_> = coverage
        .groups
        .iter()
        .map(|g| {
            (
                g.label.as_str(),
                g.targets,
                g.shared,
                g.availability.clone(),
            )
        })
        .collect();
    assert_eq!(
        groups,
        vec![
            ("Group one", 12, 4, GroupAvailability::Available),
            ("Group two", 12, 4, GroupAvailability::Available),
            (
                "Group unsupplied",
                0,
                0,
                GroupAvailability::Unavailable {
                    reason: GroupUnavailable::Unsupplied {
                        reason: "No items".into()
                    }
                }
            ),
            (
                "Group missing",
                0,
                0,
                GroupAvailability::Unavailable {
                    reason: GroupUnavailable::NotInCatalog
                }
            ),
        ]
    );
    let counts = &coverage.requirements[0].counts;
    // What the learner says counts as known, and is still named below as not measured.
    assert_eq!((counts.known, counts.untracked), (1, 19));
    assert_eq!(
        coverage.requirements[0].unavailable_groups,
        vec![id("unsupplied")]
    );
    for limit in [
        EvidenceLimit::NotOfficial {
            provenance: OutcomeProvenance::CommunityList,
        },
        EvidenceLimit::UnavailableGroup {
            group: id("missing"),
            label: "Group missing".into(),
        },
        EvidenceLimit::ClaimsAreNotMeasurements { count: 1 },
        // Twenty distinct keys, although the two requirements list group two's twelve twice.
        EvidenceLimit::Unmeasured { count: 20 },
    ] {
        assert!(coverage.limits.contains(&limit), "{limit:?}");
    }
    let narrow = store.plan_coverage(&goal(&["one"])).unwrap();
    assert_eq!(narrow.distinct_targets, 12);
    let fixed = narrow
        .assessments
        .iter()
        .find(|a| a.assessment == id("fixed"))
        .unwrap();
    assert!(
        fixed.unavailable.is_some(),
        "an assessment outside the scope cannot start"
    );
}

#[test]
fn saved_scope_keeps_its_revision_fence_and_retries() {
    let (_directory, mut store) = open();
    let command = PlanGoalSave {
        command_id: "save".into(),
        goal: goal(&["one", "unsupplied"]),
    };
    let saved = store.save_plan_goal(&command).unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(store.save_plan_goal(&command).unwrap(), saved);
    let stale = PlanGoalSave {
        command_id: "stale".into(),
        goal: goal(&["two"]),
    };
    assert!(matches!(
        store.save_plan_goal(&stale),
        Err(StorageError::Conflict)
    ));
    let foreign = PlanGoalSave {
        command_id: "foreign".into(),
        goal: PlanGoal {
            revision: 1,
            ..goal(&["nowhere"])
        },
    };
    assert!(store.save_plan_goal(&foreign).is_err());
    store
        .remove_plan_goal("remove", PACKAGE, &id("list"))
        .unwrap();
    assert!(store.plan_goals().unwrap().is_empty());
}

#[test]
fn fixed_assessment_scores_first_responses_and_reports_its_pass_mark() {
    let (_directory, mut store) = open();
    let mut session = start(&mut store, "fixed", 100);
    assert_eq!(session.total, Some(3));
    let ReviewMode::Assessment { sections, .. } = session.mode.clone() else {
        unreachable!()
    };
    let drawn: Vec<_> = sections[0]
        .items
        .iter()
        .map(|item| item.target_id.as_str())
        .collect();
    assert_eq!(drawn, ["entry-008", "entry-009", "entry-010"]);
    session = answer(&mut store, &session, AttemptQuality::Fluent, 110);
    let undo = store.review_apply(
        &ReviewCommand::Undo {
            mutation: mutation(&session, "undo"),
        },
        111,
    );
    assert!(undo.is_err(), "an assessment keeps its first response");
    session = answer(&mut store, &session, AttemptQuality::Missed, 120);
    session = answer(&mut store, &session, AttemptQuality::Struggled, 130);
    assert_eq!(session.state, ReviewSessionState::Complete);
    let result = store.assessment_result(&session.id, 500).unwrap();
    let labels: Vec<_> = result.sections[0].items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["word 8", "word 9", "word 10"]);
    let outcomes: Vec<_> = result.sections[0]
        .items
        .iter()
        .map(|item| item.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AssessmentItemOutcome::Correct,
            AssessmentItemOutcome::Incorrect,
            AssessmentItemOutcome::Correct
        ]
    );
    assert_eq!(
        (
            result.sections[0].met,
            result.elapsed_seconds,
            result.progress
        ),
        (Some(true), 30, AssessmentProgress::Finished)
    );
    assert!(result.limits.contains(&EvidenceLimit::SelfGraded));
    assert!(result.limits.contains(&EvidenceLimit::Sample {
        drawn: 3,
        pool: 12,
        section: "Section fixed".into()
    }));
    // Measured items move behind held-out ones, so the next draw does not rehearse them.
    let query = query("fixed", false);
    let next: Vec<_> = store.prepare_assessment(&query).unwrap()[0]
        .items
        .iter()
        .map(|item| item.target_id.clone())
        .collect();
    assert_eq!(next, ["entry-011", "entry-012", "entry-013"]);
    // A stale draw still names pool members, but admission refuses to rehearse measured items.
    let stale = ReviewStart {
        command_id: "stale".into(),
        session_id: ReviewSessionId("stale".into()),
        mode: ReviewMode::Assessment {
            query: query.clone(),
            sections: sections.clone(),
        },
    };
    assert!(
        store
            .review_start(&stale, &admissions(&sections), 600)
            .is_err()
    );
    let mut foreign = sections.clone();
    foreign[0].items[0].target_id = "entry-000".into();
    assert!(
        store.validate_assessment(&query, &foreign).is_err(),
        "an item outside the section's pool is rejected early"
    );
}

#[test]
fn timed_assessment_excludes_pauses_and_does_not_score_late_answers() {
    let (_directory, mut store) = open();
    let mut session = start(&mut store, "timed", 100);
    session = act(
        &mut store,
        ReviewCommand::Pause {
            mutation: mutation(&session, "pause"),
        },
        110,
    );
    session = act(
        &mut store,
        ReviewCommand::Resume {
            mutation: mutation(&session, "resume"),
        },
        400,
    );
    session = answer(&mut store, &session, AttemptQuality::Fluent, 430);
    session = answer(&mut store, &session, AttemptQuality::Fluent, 600);
    session = act(
        &mut store,
        ReviewCommand::Stop {
            mutation: mutation(&session, "stop"),
        },
        610,
    );
    assert_eq!(session.state, ReviewSessionState::Stopped);
    let result = store.assessment_result(&session.id, 900).unwrap();
    let outcomes: Vec<_> = result.sections[0]
        .items
        .iter()
        .map(|item| item.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AssessmentItemOutcome::Correct,
            AssessmentItemOutcome::Late,
            AssessmentItemOutcome::Unanswered
        ]
    );
    assert_eq!(
        (
            result.paused_seconds,
            result.elapsed_seconds,
            result.progress
        ),
        (290, 210, AssessmentProgress::Ended)
    );
    assert!(
        result
            .limits
            .contains(&EvidenceLimit::LateNotScored { count: 1 })
    );
    assert!(
        result
            .limits
            .contains(&EvidenceLimit::Unanswered { count: 1 })
    );
    assert!(result.limits.contains(&EvidenceLimit::NoPassMark {
        section: "Section timed".into()
    }));
}

#[test]
fn checked_choice_draws_alternatives_from_the_section_list_and_scores_the_validator_outcome() {
    let (_directory, mut store) = open();
    assert!(
        store.prepare_assessment(&query("fixed", true)).is_err(),
        "a package without a checked form cannot run one"
    );
    assert!(
        store.prepare_assessment(&query("choice", false)).unwrap()[0]
            .choices
            .is_empty()
    );
    let drawn = store.prepare_assessment(&query("choice", true)).unwrap();
    assert_eq!(
        drawn,
        store.prepare_assessment(&query("choice", true)).unwrap(),
        "one attempt draws one fixed set"
    );
    let section = &drawn[0];
    assert_eq!(section.choices.len(), section.items.len());
    // Group one holds entries 0..12; alternatives come from it and never repeat or name the item.
    for (item, choice) in section.items.iter().zip(&section.choices) {
        assert_eq!((choice.seed, choice.distractors.len()), (1, 3));
        let mut names = choice.distractors.clone();
        names.push(item.target_id.clone());
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 4);
        assert!(
            choice
                .distractors
                .iter()
                .all(|id| id["entry-".len()..].parse::<u32>().unwrap() < 12)
        );
    }
    let mut session = begin(&mut store, query("choice", true), "choice", 100);
    // The package validator rejects the second pick; the learner's own grade cannot overturn it.
    for (index, result) in [history::Got::Right, history::Got::Wrong]
        .into_iter()
        .enumerate()
    {
        let encounter = session.encounter.clone().unwrap();
        let command = ReviewCommand::CaptureResponse {
            mutation: mutation(&session, &format!("capture-{index}")),
            encounter_id: encounter.id.clone(),
            response: TaskResponse::ChoiceId { id: "2".into() },
        };
        let output = package::CheckResult {
            parts: vec![package::CheckedPart {
                id: "row".into(),
                got: result,
                reason: "choice".into(),
            }],
        };
        session = store.review_capture(&command, &output).unwrap().session;
        session = act(
            &mut store,
            ReviewCommand::Reveal {
                mutation: mutation(&session, &format!("reveal-{index}")),
                encounter_id: encounter.id,
                drawn: Vec::new(),
            },
            110,
        );
        let mut graded = response(&session, Some(AttemptQuality::Fluent));
        graded.capture_id = session
            .encounter
            .as_ref()
            .unwrap()
            .capture
            .as_ref()
            .map(|capture| capture.id.clone());
        session = act(
            &mut store,
            ReviewCommand::Submit {
                mutation: mutation(&session, &format!("submit-{index}")),
                response: graded,
            },
            120,
        );
        session = store
            .review_next(&mutation(&session, &format!("next-{index}")), 120)
            .unwrap()
            .session;
    }
    session = act(
        &mut store,
        ReviewCommand::Stop {
            mutation: mutation(&session, "stop"),
        },
        130,
    );
    let result = store.assessment_result(&session.id, 200).unwrap();
    let outcomes: Vec<_> = result.sections[0]
        .items
        .iter()
        .map(|item| item.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AssessmentItemOutcome::Correct,
            AssessmentItemOutcome::Incorrect,
            AssessmentItemOutcome::Unanswered
        ]
    );
    assert_eq!(result.grading, AssessmentGrading::Validated);
    assert!(!result.limits.contains(&EvidenceLimit::SelfGraded));
    // The next attempt has its own seed.
    assert_eq!(
        store.prepare_assessment(&query("choice", true)).unwrap()[0].choices[0].seed,
        2
    );
}
