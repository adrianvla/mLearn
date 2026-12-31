use super::{links::link, support::*};
use mlearn_core::*;
use mlearn_storage::*;
use std::collections::BTreeMap;

pub const PACKAGE: &str = "example.language";
pub const REVISION: &str = "revision-one";

pub fn capability(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

pub fn catalog(store: &mut ProfileStore, count: u32) {
    let description = CollectionDescription {
        calibration_capabilities: Some(vec![capability("meaning"), capability("reading")]),
        capabilities: ["meaning", "reading"]
            .map(|name| Capability {
                id: capability(name),
                label: name.into(),
            })
            .into(),
        kinds: vec![LinguisticLabel {
            id: capability("lexeme"),
            label: "Lexeme".into(),
            color: None,
            attribution: "Original storage fixture".into(),
        }],
        scopes: vec![LinguisticLabel {
            id: capability("even"),
            label: "Even entries".into(),
            color: None,
            attribution: "Original storage fixture".into(),
        }],
        levels: vec![],
        outcomes: None,
    };
    store
        .begin_collection_catalog(PACKAGE, REVISION, &description, count)
        .unwrap();
    let mut offset = 0;
    let mut cursor = None;
    while offset < count {
        let end = (offset + 64).min(count);
        let next = (end < count).then(|| format!("fixture/{end}"));
        store
            .put_collection_catalog_page(
                PACKAGE,
                REVISION,
                offset,
                cursor.as_deref(),
                &CollectionCatalogPage {
                    left_out: 0,
                    items: (offset..end)
                        .map(|index| CollectionTarget {
                            unasked: vec![],
                            summary: ItemSummary {
                                target_id: format!("entry-{index:03}"),
                                title: format!("word {index}"),
                                sound: None,
                                reading: None,
                                summary: "Original fixture".into(),
                                presentation: None,
                            },
                            kind: capability("lexeme"),
                            main: description
                                .capabilities
                                .iter()
                                .map(|value| {
                                    let entry = format!("entry-{index:03}");
                                    (value.id.clone(), link(&entry, &value.id))
                                })
                                .collect(),
                            scopes: if index % 2 == 0 {
                                vec![capability("even")]
                            } else {
                                vec![]
                            },
                            levels: vec![],
                            extensions: BTreeMap::new(),
                        })
                        .collect(),
                    next: next.clone(),
                    total: count,
                },
            )
            .unwrap();
        offset = end;
        cursor = next;
    }
}

pub fn select(store: &mut ProfileStore, id: &str, filter: CollectionFilter) -> CollectionSelection {
    store
        .create_collection_selection(&CollectionSelectionCreate {
            command_id: id.into(),
            source: CollectionSelectionSource::Matching {
                query: CollectionQuery {
                    package_id: Some(PACKAGE.into()),
                    surface: CollectionSurface::Knowledge,
                    filter,
                    sort: CollectionSort::Default,
                    after: None,
                },
            },
        })
        .unwrap()
}

pub fn all(store: &mut ProfileStore, id: &str) -> CollectionSelection {
    select(store, id, CollectionFilter::All { filters: vec![] })
}

pub fn start_command(selection: &CollectionSelection, capabilities: &[String]) -> ReviewStart {
    ReviewStart {
        command_id: "start-collection".into(),
        session_id: ReviewSessionId("collection".into()),
        mode: ReviewMode::CollectionPractice {
            selection_id: selection.id.clone(),
            capabilities: capabilities.to_vec(),
        },
    }
}

// Each capability becomes one actual task; no Material, due queue or SQL mock.
pub fn admissions(item: &TargetPracticeItem) -> Vec<ReviewAdmission> {
    item.capabilities
        .iter()
        .map(|capability| {
            let tested = link(&item.target_id, capability);
            ReviewAdmission {
                meant: vec![],
                work_id: ReviewWorkId(format!("{}-{capability}", item.target_id)),
                subject: ReviewSubject::Target {
                    target_id: item.target_id.clone(),
                },
                package_id: item.package_id.clone(),
                package_version: "1".into(),
                package_revision: item.package_revision.clone(),
                item: Some(item.target_id.clone()),
                source: None,
                probe: ReviewProbe {
                    id: capability.clone(),
                    contract_version: 1,
                    direction: ReviewDirection::Written,
                    cue: "Original cue".into(),
                    answer: "Original answer".into(),
                    targets: vec![ReviewTarget {
                        id: capability.clone(),
                        label: capability.clone(),
                        mnemonic: None,
                        link: tested.clone(),
                        ability: Some(capability.clone()),
                    }],
                    given_away: vec![],
                    required_media: None,
                    cue_writing: None,
                    answer_writing: Vec::new(),
                },
                task: Some(TaskContract {
                    response_spec: ResponseSpec::SelfReport,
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

pub fn finish(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    let revealed = reveal(store, session, &format!("reveal-{id}"));
    submit(store, &revealed, &format!("submit-{id}"))
}
