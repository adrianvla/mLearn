use super::links::link;
use super::support::*;
use mlearn_core::*;
use mlearn_storage::*;
use std::collections::BTreeMap;

pub const PACKAGE: &str = "example.language";
pub const REVISION: &str = "revision-one";

pub fn id(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

pub fn level(level: &str) -> OutcomeMember {
    OutcomeMember::Level {
        scale_id: id("scale"),
        level: level.into(),
    }
}

pub fn group(name: &str, member: OutcomeMember) -> OutcomeGroup {
    OutcomeGroup {
        id: id(name),
        label: format!("Group {name}"),
        member,
    }
}

pub fn check(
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
pub fn catalog(store: &mut ProfileStore) {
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

pub fn goal(groups: &[&str]) -> PlanGoal {
    PlanGoal {
        package_id: PACKAGE.into(),
        outcome_id: id("list"),
        groups: groups.iter().map(|name| id(name)).collect(),
        deadline: Some("2027-07-04".into()),
        daily_minutes: Some(20),
        revision: 0,
    }
}

pub fn admissions(sections: &[AssessmentDraw]) -> Vec<ReviewAdmission> {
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

pub fn query(name: &str, checked: bool) -> AssessmentQuery {
    AssessmentQuery {
        package_id: PACKAGE.into(),
        outcome_id: id("list"),
        assessment_id: id(name),
        checked,
    }
}

pub fn start(store: &mut ProfileStore, name: &str, now: i64) -> ReviewSession {
    begin(store, query(name, false), name, now)
}

pub fn begin(
    store: &mut ProfileStore,
    query: AssessmentQuery,
    name: &str,
    now: i64,
) -> ReviewSession {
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

pub fn act(store: &mut ProfileStore, command: ReviewCommand, now: i64) -> ReviewSession {
    store.review_apply(&command, now).unwrap().session
}

pub fn answer(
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

pub fn open() -> (tempfile::TempDir, ProfileStore) {
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store);
    (directory, store)
}
