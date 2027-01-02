use super::{links::link, support::*};
use mlearn_core::*;
use mlearn_storage::*;
use std::collections::BTreeMap;

pub const PACKAGE: &str = "example.language";
pub const REVISION: &str = "revision-one";

pub fn ability(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

pub fn catalog(store: &mut ProfileStore, count: u32) {
    let description = CollectionDescription {
        word_sync_abilities: Some(vec![ability("meaning"), ability("reading")]),
        abilities: ["meaning", "reading"]
            .map(|name| super::support::ability(&ability(name), name, name))
            .into(),
        kinds: vec![LinguisticLabel {
            id: ability("lexeme"),
            label: "Lexeme".into(),
            color: None,
            attribution: "Original storage fixture".into(),
        }],
        scopes: vec![LinguisticLabel {
            id: ability("even"),
            label: "Even entries".into(),
            color: None,
            attribution: "Original storage fixture".into(),
        }],
        levels: vec![],
        outcomes: None,
    };
    store
        .begin_item_list(PACKAGE, REVISION, &description, count)
        .unwrap();
    let mut offset = 0;
    let mut cursor = None;
    while offset < count {
        let end = (offset + 64).min(count);
        let next = (end < count).then(|| format!("fixture/{end}"));
        store
            .put_item_list_page(
                PACKAGE,
                REVISION,
                offset,
                cursor.as_deref(),
                &ItemListPage {
                    left_out: 0,
                    items: (offset..end)
                        .map(|index| ListedItem {
                            unasked: vec![],
                            summary: ItemSummary {
                                item_id: format!("entry-{index:03}"),
                                title: format!("word {index}"),
                                sound: None,
                                reading: None,
                                meaning: vec!["Original fixture".into()],
                                presentation: None,
                            },
                            kind: ability("lexeme"),
                            main: description
                                .abilities
                                .iter()
                                .map(|value| {
                                    let entry = format!("entry-{index:03}");
                                    (value.id.clone(), link(&entry, &value.id))
                                })
                                .collect(),
                            scopes: if index % 2 == 0 {
                                vec![ability("even")]
                            } else {
                                vec![]
                            },
                            levels: vec![],
                            common: mlearn_core::Commonness::default(),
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
                    list: CollectionList::Knowledge,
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

pub fn start_command(selection: &CollectionSelection, abilities: &[String]) -> ReviewStart {
    ReviewStart {
        command_id: "start-collection".into(),
        session_id: ReviewSessionId("collection".into()),
        mode: SessionMode::CollectionPractice {
            selection_id: selection.id.clone(),
            abilities: abilities.to_vec(),
        },
    }
}

// Each ability becomes one actual task; no Material, chooser or SQL mock.
pub fn admissions(item: &ItemPracticeItem) -> Vec<ReviewAdmission> {
    item.abilities
        .iter()
        .map(|ability| {
            let tested = link(&item.item_id, ability);
            ReviewAdmission {
                meant: vec![],
                work_id: ReviewWorkId(format!("{}-{ability}", item.item_id)),
                subject: ReviewSubject::Item {
                    item_id: item.item_id.clone(),
                },
                package_id: item.package_id.clone(),
                package_version: "1".into(),
                package_revision: item.package_revision.clone(),
                item: Some(item.item_id.clone()),
                source: None,
                question: ReviewQuestion {
                    id: ability.clone(),
                    contract_version: 1,
                    direction: ReviewDirection::Written,
                    cue: "Original cue".into(),
                    answer: "Original answer".into(),
                    parts: vec![AskedPart {
                        id: ability.clone(),
                        label: ability.clone(),
                        mnemonic: None,
                        link: tested.clone(),
                        ability: Some(ability.clone()),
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
                    limit: mlearn_core::package::QuestionLimit::DictionaryFacts,
                }),
            }
        })
        .collect()
}

pub fn finish(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    let revealed = reveal(store, session, &format!("reveal-{id}"));
    submit(store, &revealed, &format!("submit-{id}"))
}
