#[path = "support/links.rs"]
pub mod links;
#[path = "support/review.rs"]
pub mod support;
use links::link;
use mlearn_core::history::ScaffoldKind;
use mlearn_core::{history::KnowledgeState, *};
use mlearn_storage::{ProfileStore, StorageError};
use sha2::Digest;
use std::collections::BTreeMap;
use support::{mutation, reveal, submit};

const PACKAGE: &str = "example.language";

/// Everything that happened with a link, the newest first.
fn evidence(store: &ProfileStore, link: mlearn_core::history::LinkEnd) -> Vec<Evidence> {
    let query = EvidenceQuery { link, after: None };
    store.evidence(&query).unwrap().items
}
const REVISION: &str = "revision-one";

fn ability(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

fn catalog(store: &mut ProfileStore, count: u32) {
    catalog_with(store, count, &[]);
}

/// `unasked`: entries whose meaning cannot be asked.
fn catalog_with(store: &mut ProfileStore, count: u32, unasked: &[u32]) {
    let description = CollectionDescription {
        word_sync_abilities: Some(vec![ability("meaning"), ability("reading")]),
        abilities: ["meaning", "reading"]
            .map(|name| support::ability(&ability(name), name, name))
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
    // The app does both in one step.
    store
        .keep_abilities(PACKAGE, &description.abilities)
        .unwrap();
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
                            unasked: if unasked.contains(&index) {
                                vec![ability("meaning")]
                            } else {
                                vec![]
                            },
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

fn select(store: &mut ProfileStore, id: &str, filter: CollectionFilter) -> CollectionSelection {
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

fn all(store: &mut ProfileStore, id: &str) -> CollectionSelection {
    select(store, id, CollectionFilter::All { filters: vec![] })
}

fn start_command(selection: &CollectionSelection, abilities: &[String]) -> ReviewStart {
    ReviewStart {
        command_id: "start-collection".into(),
        session_id: ReviewSessionId("collection".into()),
        mode: ReviewMode::CollectionPractice {
            selection_id: selection.id.clone(),
            abilities: abilities.to_vec(),
        },
    }
}

// Each ability becomes one actual task; no Material, chooser or SQL mock.
fn admissions(item: &ItemPracticeItem) -> Vec<ReviewAdmission> {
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

fn finish(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    let revealed = reveal(store, session, &format!("reveal-{id}"));
    submit(store, &revealed, &format!("submit-{id}"))
}

#[test]
fn empty_material_and_released_selections_cannot_start_canonical_collection_practice() {
    // Given real empty, authored Material and released Knowledge selections.
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store, 1);
    let empty = select(
        &mut store,
        "empty-selection",
        CollectionFilter::Text {
            text: "not present".into(),
        },
    );
    support::admission(&mut store, "saved-material");
    let material = store
        .create_collection_selection(&CollectionSelectionCreate {
            command_id: "material-selection".into(),
            source: CollectionSelectionSource::Matching {
                query: CollectionQuery {
                    package_id: None,
                    list: CollectionList::Material,
                    filter: CollectionFilter::All { filters: vec![] },
                    sort: CollectionSort::Default,
                    after: None,
                },
            },
        })
        .unwrap();
    assert_eq!(empty.item_count, 0);
    assert_eq!(material.material_count, 1);
    let released = all(&mut store, "released-selection");
    store.release_collection_selection(&released.id).unwrap();

    // When canonical collection preparation sees each unsupported scope.
    for selection in [empty, material, released] {
        // Then it fails explicitly rather than substituting due or saved work.
        assert!(matches!(
            store.review_collection_first(&selection.id, &[ability("meaning")]),
            Err(StorageError::Invalid(_))
        ));
    }
}

#[test]
fn more_than_128_frozen_targets_advance_lazily_without_due_or_live_filter_substitution() {
    // Given 129 even, untracked targets frozen by a compound native filter.
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store, 258);
    support::admission(&mut store, "unrelated-material");
    let selection = select(
        &mut store,
        "freeze-even-untracked",
        CollectionFilter::All {
            filters: vec![
                CollectionFilter::Scope {
                    id: ability("even"),
                },
                CollectionFilter::Ability {
                    ability: ability("meaning"),
                    states: vec![KnowledgeState::Untracked],
                },
            ],
        },
    );
    assert_eq!(selection.item_count, 129);
    let abilities = vec![ability("meaning")];
    let first = store
        .review_collection_first(&selection.id, &abilities)
        .unwrap();
    let start = start_command(&selection, &abilities);
    let started = store
        .review_start(&start, &admissions(&first), 100)
        .unwrap();
    assert_eq!(
        store
            .review_start(&start, &admissions(&first), 999)
            .unwrap(),
        started
    );
    let mut session = started.session;
    let changed = link("entry-002", "meaning");
    links::say(
        &mut store,
        "change-live-membership",
        changed.clone(),
        Some(true),
    );

    // When each frozen target is prepared and queued separately.
    for index in 0..129 {
        let encounter = session.encounter.as_ref().unwrap();
        assert_eq!(
            encounter.subject,
            ReviewSubject::Item {
                item_id: format!("entry-{:03}", index * 2)
            }
        );
        assert_eq!(encounter.package_id, PACKAGE);
        assert_eq!(encounter.package_revision, REVISION);
        assert_eq!(encounter.source, None);
        assert_eq!(encounter.parts[0].ability.as_ref(), abilities.first());
        assert!(
            encounter
                .conditions
                .scaffolds
                .contains(&ScaffoldKind::Source)
        );
        if index < 128 {
            assert_eq!(session.total, None);
        }
        session = finish(&mut store, &session, &format!("target-{index}"));
        if index < 128 {
            let next = store
                .review_collection_candidate(&session.id)
                .unwrap()
                .unwrap();
            assert_eq!(next.item_id, format!("entry-{:03}", (index + 1) * 2));
            let mutation = mutation(&session, &format!("next-{index}"));
            let plan = admissions(&next);
            let committed = store.review_collection_next(&mutation, &plan, 103).unwrap();
            let retry = store.review_collection_next(&mutation, &plan, 999).unwrap();
            assert_eq!(retry, committed);
            session = committed.session;
        }
    }
    let ended = store
        .review_collection_next(&mutation(&session, "end"), &[], 104)
        .unwrap()
        .session;

    // Then every frozen identity was visited exactly once, never the due Material.
    assert_eq!(ended.completed, 129);
    assert_eq!(ended.total, Some(129));
    assert_eq!(ended.state, ReviewSessionState::Complete);
    // Practice with help never replaces what the learner said.
    assert_eq!(
        store.link_states(&[changed]).unwrap(),
        [KnowledgeState::Known]
    );
    store.release_collection_selection(&selection.id).unwrap();
    assert_eq!(store.review_collection_candidate(&ended.id).unwrap(), None);
}

#[test]
fn queued_tasks_keep_order_pause_restart_and_release_after_last_target_is_queued() {
    // Given two tasks per frozen target and an active pin.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    catalog(&mut store, 2);
    let selection = all(&mut store, "queued-selection");
    let abilities = vec![ability("meaning"), ability("reading")];
    let first = store
        .review_collection_first(&selection.id, &abilities)
        .unwrap();
    let session = store
        .review_start(
            &start_command(&selection, &abilities),
            &admissions(&first),
            100,
        )
        .unwrap()
        .session;
    assert!(store.review_collection_pending(&session.id).unwrap());
    assert_eq!(
        store.collection_selection(&selection.id).unwrap().in_use,
        Some(true)
    );
    assert!(store.release_collection_selection(&selection.id).is_err());
    let next = store
        .review_collection_candidate(&session.id)
        .unwrap()
        .unwrap();
    assert!(
        store
            .review_collection_next(&mutation(&session, "premature"), &admissions(&next), 101)
            .is_err()
    );
    let paused = store
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&session, "pause"),
            },
            101,
        )
        .unwrap()
        .session;

    // When the exact queued session restarts, resumes and drains its first target.
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(store.review_session(&session.id).unwrap(), paused);
    assert!(store.release_collection_selection(&selection.id).is_err());
    let resumed = store
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&paused, "resume"),
            },
            102,
        )
        .unwrap()
        .session;
    assert_eq!(resumed.encounter, session.encounter);
    let done = finish(&mut store, &resumed, "first-meaning");
    let reading = store
        .review_collection_next(&mutation(&done, "dequeue-reading"), &[], 103)
        .unwrap()
        .session;
    assert_eq!(
        reading.encounter.as_ref().unwrap().question_id,
        ability("reading")
    );
    assert_eq!(
        reading.encounter.as_ref().unwrap().subject,
        admissions(&first)[0].subject
    );
    let done = finish(&mut store, &reading, "first-reading");
    assert!(!store.review_collection_pending(&done.id).unwrap());
    let last = store
        .review_collection_next(&mutation(&done, "queue-last"), &admissions(&next), 104)
        .unwrap()
        .session;

    // Then the last target's queued tasks own their content, even after release.
    assert_eq!(
        last.encounter.as_ref().unwrap().question_id,
        ability("meaning")
    );
    assert!(store.review_collection_pending(&last.id).unwrap());
    assert_eq!(
        store.collection_selection(&selection.id).unwrap().in_use,
        Some(false)
    );
    store.release_collection_selection(&selection.id).unwrap();
    assert_eq!(store.review_collection_candidate(&last.id).unwrap(), None);
    let done = finish(&mut store, &last, "last-meaning");
    let reading = store
        .review_collection_next(&mutation(&done, "last-reading"), &[], 105)
        .unwrap()
        .session;
    assert_eq!(
        reading.encounter.as_ref().unwrap().question_id,
        ability("reading")
    );
    let done = finish(&mut store, &reading, "last-reading");
    let ended = store
        .review_collection_next(&mutation(&done, "end"), &[], 106)
        .unwrap()
        .session;
    assert_eq!(ended.completed, 4);
    assert_eq!(ended.total, Some(4));
    assert_eq!(ended.state, ReviewSessionState::Complete);
}

#[test]
fn malformed_start_and_append_roll_back_without_consuming_command_or_frozen_cursor() {
    // Given exact two-ability tasks for a real frozen selection.
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store, 2);
    let selection = all(&mut store, "validation-selection");
    for abilities in [
        vec![],
        vec![String::new()],
        vec!["x".repeat(513)],
        vec![ability("meaning"); 2],
        (0..33).map(|index| ability(&index.to_string())).collect(),
    ] {
        assert!(
            store
                .review_collection_first(&selection.id, &abilities)
                .is_err()
        );
    }
    let abilities = vec![ability("meaning"), ability("reading")];
    let first = store
        .review_collection_first(&selection.id, &abilities)
        .unwrap();
    let valid = admissions(&first);
    let start = start_command(&selection, &abilities);
    let mut stale = valid.clone();
    stale[0].package_revision = "wrong-revision".into();
    let mut foreign = valid.clone();
    foreign[0].subject = ReviewSubject::Item {
        item_id: "unselected".into(),
    };
    let mut wrong_key = valid.clone();
    wrong_key[0].question.parts[0].ability = None;
    let mut missing_task = valid.clone();
    missing_task[0].task = None;
    let mut duplicate = valid.clone();
    duplicate[1].work_id = duplicate[0].work_id.clone();
    let mut unsupported = valid.clone();
    unsupported[0].question.parts[0].ability = Some(ability("unsupported"));
    let mut malformed = valid.clone();
    malformed[0].package_version.clear();

    // When malformed plans retry the same uncommitted start identity.
    for plan in [
        vec![],
        valid[..1].to_vec(),
        stale,
        foreign,
        wrong_key,
        missing_task,
        duplicate,
        unsupported,
        malformed,
        valid.iter().cycle().take(9).cloned().collect(),
    ] {
        assert!(matches!(
            store.review_start(&start, &plan, 100),
            Err(StorageError::Invalid(_))
        ));
        assert!(store.review_session(&start.session_id).is_err());
        assert!(
            store
                .review_receipt(&ReviewCommand::Start {
                    start: start.clone()
                })
                .unwrap()
                .is_none()
        );
    }
    let session = store.review_start(&start, &valid, 100).unwrap().session;
    let done = finish(&mut store, &session, "first-meaning");
    let reading = store
        .review_collection_next(&mutation(&done, "first-reading"), &[], 101)
        .unwrap()
        .session;
    let done = finish(&mut store, &reading, "first-reading");
    let next = store
        .review_collection_candidate(&done.id)
        .unwrap()
        .unwrap();
    let valid = admissions(&next);
    let command = mutation(&done, "append-retry");
    let mut stale = valid.clone();
    stale[0].package_revision = "wrong-revision".into();
    let mut duplicate_existing = valid.clone();
    duplicate_existing[0].work_id = admissions(&first)[0].work_id.clone();
    let mut malformed = valid.clone();
    malformed[1].package_version.clear();
    for plan in [
        vec![],
        valid[..1].to_vec(),
        stale,
        duplicate_existing,
        malformed,
    ] {
        assert!(store.review_collection_next(&command, &plan, 102).is_err());
        assert_eq!(store.review_session(&done.id).unwrap(), done);
        assert!(!store.review_collection_pending(&done.id).unwrap());
        assert_eq!(
            store.review_collection_candidate(&done.id).unwrap(),
            Some(next.clone())
        );
        assert!(
            store
                .review_receipt(&ReviewCommand::Next {
                    mutation: command.clone()
                })
                .unwrap()
                .is_none()
        );
    }

    // Then valid retry commits the original command once, with no skipped target.
    let committed = store.review_collection_next(&command, &valid, 102).unwrap();
    assert_eq!(
        committed.session.encounter.as_ref().unwrap().subject,
        valid[0].subject
    );
    assert_eq!(
        store.review_collection_next(&command, &valid, 999).unwrap(),
        committed
    );
    assert_eq!(
        store
            .link_states(&[link(&first.item_id, "meaning")])
            .unwrap(),
        [KnowledgeState::Untracked]
    );
}

#[test]
fn stop_releases_unfinished_selection_without_erasing_attempts_or_admitting_remaining_targets() {
    // Given one completed target and an active second encounter in a three-target scope.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    catalog(&mut store, 3);
    let selection = all(&mut store, "stoppable-selection");
    let abilities = vec![ability("meaning")];
    let first = store
        .review_collection_first(&selection.id, &abilities)
        .unwrap();
    let session = store
        .review_start(
            &start_command(&selection, &abilities),
            &admissions(&first),
            100,
        )
        .unwrap()
        .session;
    let done = finish(&mut store, &session, "completed");
    let next = store
        .review_collection_candidate(&done.id)
        .unwrap()
        .unwrap();
    let active = store
        .review_collection_next(&mutation(&done, "second-target"), &admissions(&next), 101)
        .unwrap()
        .session;
    assert!(store.release_collection_selection(&selection.id).is_err());

    // When Stop is committed and the profile restarts.
    let command = ReviewCommand::Stop {
        mutation: mutation(&active, "stop"),
    };
    let stopped = store.review_apply(&command, 102).unwrap();
    assert_eq!(
        store.collection_selection(&selection.id).unwrap().in_use,
        Some(false)
    );
    store.release_collection_selection(&selection.id).unwrap();
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(store.review_apply(&command, 999).unwrap(), stopped);

    // Then stopping retains evidence and honest partial progress, not completion.
    assert_eq!(stopped.session.state, ReviewSessionState::Stopped);
    assert_eq!(stopped.session.completed, 1);
    assert_eq!(stopped.session.total, None);
    assert_eq!(stopped.session.encounter, None);
    assert!(!stopped.session.can_undo);
    assert!(
        store
            .review_collection_next(&mutation(&stopped.session, "after-stop"), &[], 103)
            .is_err()
    );
    let answered = link(&first.item_id, "meaning");
    let found = evidence(&store, answered.clone());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].environment, Some(Environment::Practice));
    let shown = store.link_states(&[answered]).unwrap();
    assert_eq!(shown, [KnowledgeState::Untracked]);
}

/// What Word Sync begins with when no package names another meaning.
fn offered(
    store: &ProfileStore,
    query: &WordSyncQuery,
    worth: mlearn_storage::Worth<'_>,
) -> Result<Vec<ItemPracticeItem>, StorageError> {
    store.word_sync_candidates(query, store.word_sync_words(query)?, worth)
}

/// The list names the first meaning of a word. Another one that was asked must not be lost.
#[test]
fn another_meaning_that_was_asked_can_be_asked_again_on_every_device_and_is_offered_once() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store, 1);
    let query = WordSyncQuery {
        package_id: PACKAGE.into(),
        ability: ability("meaning"),
        filter: CollectionFilter::All { filters: vec![] },
        limit: 1,
    };
    let other = link("another", "meaning");
    let mut words = store.word_sync_words(&query).unwrap();
    words[0].item.link = Some(other.clone());
    words[0].link = other.clone();
    let begin = |store: &ProfileStore| {
        let items = store.word_sync_candidates(&query, words.clone(), &|_| None);
        items.unwrap()
    };
    let items = begin(&store);
    let mut plan = admissions(&items[0]);
    plan[0].question.parts[0].link = other.clone();
    plan[0].meant = vec![support::meant(PACKAGE, &other)];
    let start = ReviewStart {
        command_id: "sync".into(),
        session_id: ReviewSessionId("sync".into()),
        mode: ReviewMode::WordSync {
            query: query.clone(),
            items: items.clone(),
        },
    };
    let session = store.review_start(&start, &plan, 100).unwrap().session;
    let done = finish(&mut store, &session, "answer");
    let again = mlearn_storage::Candidate::Item {
        package_id: PACKAGE.into(),
        item_id: "entry-000".into(),
        link: Some(other),
    };
    assert_eq!(store.candidates().unwrap(), [again.clone()]);

    // Nobody ran Word Sync on the other device, and its list is prepared after the answer came.
    let mut other = ProfileStore::open(&directory.path().join("other")).unwrap();
    let secret = [7; 32];
    let peer = format!("{:x}", sha2::Sha256::digest(secret));
    store.pair_device(&peer, &secret, false).unwrap();
    other.pair_device(&peer, &secret, true).unwrap();
    let (_, batch) = store.device_batch(&peer, false).unwrap();
    for message in mlearn_storage::device_messages(&batch).unwrap() {
        for entry in serde_json::from_slice::<Vec<serde_json::Value>>(&message).unwrap() {
            let entry = serde_json::from_value(entry).unwrap();
            other.receive_entry(&peer, &entry).unwrap();
        }
    }
    catalog(&mut other, 1);
    assert_eq!(other.candidates().unwrap(), [again]);
    let filter = CollectionFilter::All { filters: vec![] };
    let scope = CollectionQuery {
        package_id: Some(PACKAGE.into()),
        list: CollectionList::Knowledge,
        filter,
        sort: CollectionSort::Default,
        after: None,
    };
    let progress = ProgressQuery {
        scope: Some(scope),
        ability: None,
        after: None,
    };
    let found = other.progress(&progress).unwrap();
    let word = found.items[0].word.as_ref();
    assert!(
        matches!(word, Some(AnsweredWord::Listed { summary, .. }) if summary.item_id == "entry-000"),
        "{word:?}"
    );
    assert!(begin(&store).is_empty());
    assert!(store.validate_word_sync(&query, &items).is_err());

    let mark = store.candidate_mark().unwrap();
    support::take_back(&mut store, &done, "undo");
    assert!(store.candidates().unwrap().is_empty());
    assert_ne!(
        store.candidate_mark().unwrap(),
        mark,
        "and Review hears of it"
    );
}

#[test]
fn word_sync_offers_only_words_without_a_state_and_resumes_its_frozen_queue() {
    // Given two words the learner spoke about, one exclusion and a package-defined scope.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    catalog(&mut store, 10);
    for (target, known) in [("entry-006", true), ("entry-008", false)] {
        links::say(&mut store, target, link(target, "meaning"), Some(known));
    }
    store
        .set_capture_exclusion(&CaptureExclusion {
            command_id: "exclude-four".into(),
            item: PackageItem {
                package_id: PACKAGE.into(),
                item_id: "entry-004".into(),
            },
            excluded: true,
        })
        .unwrap();
    let query = WordSyncQuery {
        package_id: PACKAGE.into(),
        ability: ability("meaning"),
        filter: CollectionFilter::Scope {
            id: ability("even"),
        },
        limit: 4,
    };
    let items = offered(&store, &query, &|_| None).unwrap();
    assert_eq!(
        items
            .iter()
            .map(|item| item.item_id.as_str())
            .collect::<Vec<_>>(),
        ["entry-000", "entry-002"]
    );
    let start = ReviewStart {
        command_id: "sync".into(),
        session_id: ReviewSessionId("word_sync".into()),
        mode: ReviewMode::WordSync {
            query: query.clone(),
            items: items.clone(),
        },
    };
    let plan: Vec<_> = items.iter().flat_map(admissions).collect();
    // When the existing Review owner admits, rates, pauses and reopens that finite queue.
    let committed = store.review_start(&start, &plan, 100).unwrap();
    assert!(!committed.session.mode.is_chosen());
    assert_eq!(committed.session.total, Some(2));
    assert!(
        committed
            .session
            .encounter
            .as_ref()
            .unwrap()
            .conditions
            .scaffolds
            .is_empty()
    );
    let done = finish(&mut store, &committed.session, "word-sync-first");
    let next = store
        .review_next(&mutation(&done, "word-sync-next"), 103)
        .unwrap()
        .session;
    let paused = store
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&next, "word-sync-pause"),
            },
            104,
        )
        .unwrap()
        .session;
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    let resumed = store
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&paused, "word-sync-resume"),
            },
            105,
        )
        .unwrap()
        .session;
    // Then an answer takes a word out of a later Word Sync too.
    assert_eq!(resumed.encounter, next.encounter);
    assert_eq!(
        store.review_start(&start, &plan, 999).unwrap(),
        ReviewCommit {
            session: resumed,
            ..committed
        }
    );
    let said = link("entry-000", "meaning");
    let shown = store.link_states(std::slice::from_ref(&said)).unwrap();
    assert_eq!(shown, [KnowledgeState::Known]);
    let environments: Vec<_> = evidence(&store, said)
        .into_iter()
        .map(|one| one.environment)
        .collect();
    assert_eq!(environments, [Some(Environment::WordSync)]);
    assert_eq!(
        offered(&store, &query, &|_| None)
            .unwrap()
            .iter()
            .map(|item| item.item_id.as_str())
            .collect::<Vec<_>>(),
        ["entry-002"]
    );
    assert!(
        store
            .materials(&MaterialQuery {
                after: None,
                query: String::new(),
                source_id: None,
                include_excluded: true,
            })
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn word_sync_bounds_and_rechecks_the_native_unmeasured_scope_before_any_durable_write() {
    // Given a bounded preparation from a larger real catalog.
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog(&mut store, 40);
    let query = WordSyncQuery {
        package_id: PACKAGE.into(),
        ability: ability("meaning"),
        filter: CollectionFilter::All { filters: vec![] },
        limit: 32,
    };
    let items = offered(&store, &query, &|_| None).unwrap();
    assert_eq!(items.len(), 32);
    for limit in [0, 33] {
        assert!(
            offered(
                &store,
                &WordSyncQuery {
                    limit,
                    ..query.clone()
                },
                &|_| None
            )
            .is_err()
        );
    }
    assert!(
        offered(
            &store,
            &WordSyncQuery {
                ability: ability("unavailable"),
                ..query.clone()
            },
            &|_| None
        )
        .is_err()
    );
    let mut stale = items.clone();
    stale[0].package_revision = "stale".into();
    let mut broadened = items.clone();
    broadened[0].abilities.push(ability("reading"));
    let mut twice = items.clone();
    twice[1] = twice[0].clone();
    let mut unlisted = items.clone();
    unlisted[0].item_id = "entry-999".into();
    // When a caller changes membership, revision or abilities, or names a word twice.
    for selected in [vec![], stale, broadened, twice, unlisted] {
        let start = ReviewStart {
            command_id: "uncharged-word-sync".into(),
            session_id: ReviewSessionId("uncharged".into()),
            mode: ReviewMode::WordSync {
                query: query.clone(),
                items: selected,
            },
        };
        let plan: Vec<_> = items.iter().flat_map(admissions).collect();
        assert!(store.review_start(&start, &plan, 100).is_err());
        // Then failed admission commits neither a session nor a command receipt.
        assert!(store.review_session(&start.session_id).is_err());
        assert!(
            store
                .review_receipt(&ReviewCommand::Start { start })
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn word_sync_help_and_undo_preserve_unmeasured_eligibility() {
    for assisted in [false, true] {
        // Given one word nobody said anything about.
        let directory = tempfile::tempdir().unwrap();
        let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
        catalog(&mut store, 1);
        let query = WordSyncQuery {
            package_id: PACKAGE.into(),
            ability: ability("meaning"),
            filter: CollectionFilter::All { filters: vec![] },
            limit: 1,
        };
        let items = offered(&store, &query, &|_| None).unwrap();
        let plan: Vec<_> = items.iter().flat_map(admissions).collect();
        let mut session = store
            .review_start(
                &ReviewStart {
                    command_id: "start".into(),
                    session_id: ReviewSessionId("word_sync".into()),
                    mode: ReviewMode::WordSync {
                        query: query.clone(),
                        items: items.clone(),
                    },
                },
                &plan,
                100,
            )
            .unwrap()
            .session;
        if assisted {
            session = store
                .review_apply(
                    &ReviewCommand::Scaffold {
                        mutation: mutation(&session, "assist"),
                        encounter_id: session.encounter.as_ref().unwrap().id.clone(),
                        scaffold: ScaffoldKind::Source,
                    },
                    101,
                )
                .unwrap()
                .session;
        }
        // When recall is reported, only the independent attempt measures this key.
        let done = finish(&mut store, &session, "recall");
        assert_eq!(
            offered(&store, &query, &|_| None).unwrap(),
            if assisted { items.clone() } else { vec![] }
        );
        support::take_back(&mut store, &done, "undo");
        // Then Undo restores eligibility, not an independent second attempt.
        assert_eq!(offered(&store, &query, &|_| None).unwrap(), items);
        // The answer is gone, and its state with it.
        let said = link("entry-000", "meaning");
        let shown = store.link_states(std::slice::from_ref(&said)).unwrap();
        assert_eq!(shown, [KnowledgeState::Untracked]);
        let found = evidence(&store, said);
        let answer = found
            .iter()
            .find(|one| one.environment == Some(Environment::WordSync))
            .unwrap();
        assert!(answer.undone);
        assert!(matches!(answer.what, EvidenceKind::Answered { helped, .. } if helped == assisted));
    }
}

#[test]
fn word_sync_begins_with_what_is_near_and_common_and_never_with_the_alphabet() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    catalog(&mut store, 6);
    let db = rusqlite::Connection::open(&path).unwrap();
    for (item, per_million, links) in [
        (1, Some(50.0), 1),
        (4, Some(900.0), 1),
        (2, None, 9),
        (3, None, 2),
    ] {
        let sql = "UPDATE listed_items SET per_million=?2,links=?3 WHERE item_id=?1";
        db.execute(
            sql,
            rusqlite::params![format!("entry-00{item}"), per_million, links],
        )
        .unwrap();
    }
    let query = WordSyncQuery {
        package_id: PACKAGE.into(),
        ability: ability("meaning"),
        filter: CollectionFilter::All { filters: vec![] },
        limit: 8,
    };
    let order =
        |worth: &dyn Fn(&[mlearn_storage::SyncWord]) -> Option<Vec<Option<f64>>>| -> Vec<String> {
            let items = offered(&store, &query, worth).unwrap();
            store
                .validate_word_sync(&query, &items.iter().rev().cloned().collect::<Vec<_>>())
                .unwrap();
            items
                .into_iter()
                .map(|item| item.item_id[8..].to_owned())
                .collect()
        };
    // Common first, then what has more links and meanings.
    assert_eq!(order(&|_| None), ["4", "1", "2", "3", "0", "5"]);
    // What the learner met comes before all that, and the brain decides among the others.
    db.execute("INSERT INTO about VALUES('dot:entry-003',1)", [])
        .unwrap();
    let fifth = |words: &[mlearn_storage::SyncWord]| {
        let each = words
            .iter()
            .map(|word| Some(f64::from(u8::from(word.about.as_str() == "entry-005"))));
        Some(each.collect())
    };
    assert_eq!(order(&fifth), ["3", "5", "4", "1", "2", "0"]);
    // What was asked or shown a moment ago is left out, however near it is.
    let rested = |words: &[mlearn_storage::SyncWord]| {
        let each = words.iter();
        Some(
            each.map(|word| (word.about.as_str() != "entry-003").then_some(0.0))
                .collect(),
        )
    };
    assert_eq!(order(&rested), ["4", "1", "2", "0", "5"]);
}

#[test]
fn a_word_that_cannot_be_asked_is_never_selected_and_stops_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile")).unwrap();
    catalog_with(&mut store, 5, &[0, 2, 4]);
    let query = |name: &str, limit| WordSyncQuery {
        package_id: PACKAGE.into(),
        filter: CollectionFilter::All { filters: vec![] },
        ability: ability(name),
        limit,
    };
    let ids = |items: Vec<ItemPracticeItem>| -> Vec<String> {
        items.into_iter().map(|item| item.item_id).collect()
    };
    // Word Sync takes the next words instead, and only for that ability.
    let meaning = offered(&store, &query("meaning", 2), &|_| None).unwrap();
    assert_eq!(ids(meaning), ["entry-001", "entry-003"]);
    let reading = offered(&store, &query("reading", 8), &|_| None).unwrap();
    assert_eq!(reading.len(), 5);
    // Practising a list goes past them, and ends after the last one that can be asked.
    let selection = all(&mut store, "list");
    let chosen = [ability("meaning")];
    let first = store
        .review_collection_first(&selection.id, &chosen)
        .unwrap();
    assert_eq!(first.item_id, "entry-001");
    let session = store
        .review_start(
            &start_command(&selection, &chosen),
            &admissions(&first),
            100,
        )
        .unwrap()
        .session;
    let session = finish(&mut store, &session, "first");
    let second = store
        .review_collection_candidate(&session.id)
        .unwrap()
        .unwrap();
    assert_eq!(second.item_id, "entry-003");
    let session = store
        .review_collection_next(&mutation(&session, "next"), &admissions(&second), 103)
        .unwrap()
        .session;
    assert!(
        store
            .review_collection_candidate(&session.id)
            .unwrap()
            .is_none()
    );
}
