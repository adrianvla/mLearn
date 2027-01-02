#[path = "support/review.rs"]
pub mod support;
use mlearn_core::history::ScaffoldKind;
use mlearn_core::{history::KnowledgeState, *};
use mlearn_storage::{ProfileStore, StorageError};
use support::*;

#[test]
fn authored_admission_rejects_changed_private_content_and_keeps_its_scaffolds() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let mut item = admission(&mut store, "authored");
    item.source = None;
    let mode = SessionMode::MaterialPractice {
        material_id: material_id(&item),
        material_revision: 1,
        package_revision: item.package_revision.clone(),
        fingerprint: questions_fingerprint(&[item.question.clone()]).unwrap(),
    };
    let intent = ReviewStart {
        command_id: "authored-start".into(),
        session_id: ReviewSessionId("authored-session".into()),
        mode,
    };
    let mut changed = item.clone();
    changed.question.answer = "unpreviewed answer".into();
    assert!(store.review_start(&intent, &[changed], 100).is_err());
    assert!(store.review_sessions().unwrap().is_empty());
    let started = store.review_start(&intent, &[item], 100).unwrap().session;
    let encounter = started.encounter.as_ref().unwrap();
    assert!(
        encounter
            .conditions
            .scaffolds
            .contains(&ScaffoldKind::Source)
    );
    assert_eq!(encounter.answer, None);
    assert!(encounter.task.is_none());
}

#[test]
fn continuous_review_with_nothing_to_ask_finishes_instead_of_lingering_unavailable() {
    // Given a continuous Review started with nothing to ask, and one that runs out of it.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let empty = start(
        &mut store,
        "empty",
        &[],
        SessionMode::Continuous { package_id: None },
    );
    let item = admission(&mut store, "one");
    let session = start(
        &mut store,
        "ran-out",
        &[item],
        SessionMode::Continuous { package_id: None },
    );
    let session = reveal(&mut store, &session, "reveal");
    let session = submit(&mut store, &session, "submit");
    let ran_out = next(&mut store, &session, "next", None, 103);
    // Then both finish, so neither stays a session to continue.
    for finished in [&empty, &ran_out] {
        assert_eq!(finished.state, ReviewSessionState::Complete);
        assert!(finished.encounter.is_none());
    }
    assert_eq!(ran_out.completed, 1);
    drop(store);
    let reopened = ProfileStore::open(&path).unwrap();
    assert!(
        reopened
            .review_sessions()
            .unwrap()
            .iter()
            .all(|value| value.state == ReviewSessionState::Complete)
    );
}

#[test]
fn sessions_list_the_last_touched_first_within_one_clock_second() {
    // Given two sessions paused in order within the same clock second.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let pause = |store: &mut ProfileStore, id: &str| {
        let item = admission(store, id);
        let session = start(
            store,
            id,
            &[item],
            SessionMode::Continuous { package_id: None },
        );
        store
            .review_apply(
                &ReviewCommand::Pause {
                    mutation: mutation(&session, &format!("pause-{id}")),
                },
                101,
            )
            .unwrap()
            .session
            .id
    };
    let earlier = pause(&mut store, "alpha");
    let later = pause(&mut store, "zulu");
    // Then the later one is listed first, also after a restart.
    let order = |store: &ProfileStore| -> Vec<ReviewSessionId> {
        store
            .review_sessions()
            .unwrap()
            .into_iter()
            .map(|session| session.id)
            .collect()
    };
    assert_eq!(order(&store), [later.clone(), earlier.clone()]);
    drop(store);
    assert_eq!(order(&ProfileStore::open(&path).unwrap()), [later, earlier]);
}

#[test]
fn frozen_membership_hidden_answers_and_exact_paused_restart() {
    // Given two cards the learner selected.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let one = admission(&mut store, "one");
    let two = admission(&mut store, "two");
    let session = start(
        &mut store,
        "finite",
        &[one.clone(), two.clone()],
        practice(&[one.clone(), two]),
    );
    assert_eq!(session.total, Some(2));
    assert_eq!(session.encounter.as_ref().unwrap().answer, None);
    assert!(
        store
            .review_next(&mutation(&session, "replace"), 100)
            .is_err()
    );
    let session = reveal(&mut store, &session, "reveal");
    // When revealed work is paused and the process restarts.
    let paused = store
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&session, "pause"),
            },
            102,
        )
        .unwrap()
        .session;
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(store.review_session(&session.id).unwrap(), paused);
    let resumed = store
        .review_apply(
            &ReviewCommand::Resume {
                mutation: mutation(&paused, "resume"),
            },
            103,
        )
        .unwrap()
        .session;
    // Then the exact task, how often it was shown and its source survive, without replaying admission.
    assert_eq!(resumed.encounter, session.encounter);
    assert_eq!(
        store
            .review_source(&session.id, &session.encounter.as_ref().unwrap().id)
            .unwrap(),
        one.source
    );
    assert_eq!(resumed.completed, 0);
}

#[test]
fn receipts_replay_original_revision_with_current_projection_and_atomic_recovery() {
    // Given an admitted revealed encounter and a real database failure at receipt persistence.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let item = admission(&mut store, "one");
    let session = start(
        &mut store,
        "s",
        std::slice::from_ref(&item),
        SessionMode::Continuous { package_id: None },
    );
    let session = reveal(&mut store, &session, "reveal");
    let command = ReviewCommand::Submit {
        mutation: mutation(&session, "submit"),
        response: response(&session, Some(AttemptQuality::Fluent)),
    };
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON review_receipts BEGIN SELECT RAISE(ABORT,'disk failure fixture'); END;").unwrap();
    assert!(store.review_apply(&command, 102).is_err());
    assert_eq!(store.review_session(&session.id).unwrap(), session);
    assert_eq!(state(&store, "meaning"), KnowledgeState::Untracked);
    db.execute_batch("DROP TRIGGER fail_receipt;").unwrap();
    // When the exact command retries and the current session later changes.
    let committed = store.review_apply(&command, 102).unwrap();
    let paused = store
        .review_apply(
            &ReviewCommand::Pause {
                mutation: mutation(&committed.session, "pause"),
            },
            103,
        )
        .unwrap()
        .session;
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    let replay = store.review_apply(&command, 999).unwrap();
    // Then retry neither doubles progress nor returns an obsolete session.
    assert_eq!(replay.committed_revision, committed.committed_revision);
    assert_eq!(replay.session, paused);
    assert_eq!(replay.session.completed, 1);
    let mut different = command.clone();
    if let ReviewCommand::Submit { response, .. } = &mut different {
        response.grades[0].quality = Some(AttemptQuality::Missed);
    }
    assert!(matches!(
        store.review_receipt(&different),
        Err(StorageError::Invalid(_))
    ));
    assert!(
        store
            .review_apply(
                &ReviewCommand::Submit {
                    mutation: mutation(&session, "other"),
                    response: response(&session, Some(AttemptQuality::Missed))
                },
                103
            )
            .is_err()
    );
}

#[test]
fn an_answer_keeps_how_long_it_took_and_begins_when_its_question_appeared() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let item = admission(&mut store, "timed");
    let mode = SessionMode::Finite {
        limit: 1,
        package_id: None,
    };
    let session = start(&mut store, "timed", std::slice::from_ref(&item), mode);
    let shown = reveal(&mut store, &session, "timed-reveal");
    let timed = |answered| ReviewCommand::Submit {
        mutation: mutation(&shown, "timed-submit"),
        response: ReviewResponse {
            ms: Some(history::Timing {
                answered,
                submitted: Some(4_000),
            }),
            ..response(&shown, Some(AttemptQuality::Fluent))
        },
    };
    // Nobody can submit an answer before giving it.
    assert!(store.review_apply(&timed(4_001), 102).is_err());
    store.review_apply(&timed(2_500), 102).unwrap();
    drop(store);
    let db = rusqlite::Connection::open(&path).unwrap();
    let kept: (u32, u32, i64) = db
        .query_row(
            "SELECT body->>'$.ms.answered',body->>'$.ms.submitted',body->>'$.origin.t'
             FROM event WHERE body->>'$.k'='answer/1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(kept, (2_500, 4_000, 98_000));
}

/// Review's clock knows whole seconds, and how long an answer took is taken off. What was asked later
/// must not count as answered before.
#[test]
fn two_answers_within_a_second_keep_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let items = ["first", "second"].map(|name| admission(&mut store, name));
    let mut session = start(&mut store, "quick", &items, practice(&items));
    for (at, submitted) in [100, 900].into_iter().enumerate() {
        let shown = reveal(&mut store, &session, &format!("reveal-{at}"));
        let submit = ReviewCommand::Submit {
            mutation: mutation(&shown, &format!("submit-{at}")),
            response: ReviewResponse {
                ms: Some(history::Timing {
                    answered: submitted,
                    submitted: Some(submitted),
                }),
                ..response(&shown, Some(AttemptQuality::Fluent))
            },
        };
        let answered = store.review_apply(&submit, 102).unwrap().session;
        let next = mutation(&answered, &format!("next-{at}"));
        session = store.review_next(&next, 102).unwrap().session;
    }
    let listed = store
        .progress(&ProgressQuery {
            scope: None,
            ability: None,
            after: None,
        })
        .unwrap()
        .items;
    drop(store);
    let db = rusqlite::Connection::open(&path).unwrap();
    let mut kept = db
        .prepare("SELECT body->>'$.origin.t' FROM event WHERE body->>'$.k'='answer/1' ORDER BY n")
        .unwrap();
    let times: Vec<i64> = kept
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(times, [101_900, 101_901]);
    // Progress shows the newest first, although both are of the same second.
    let mut newest = db
        .prepare("SELECT id FROM event WHERE body->>'$.k'='answer/1' ORDER BY n DESC")
        .unwrap();
    let newest: Vec<String> = newest
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(listed[0].at, listed[1].at);
    assert_eq!(
        listed.into_iter().map(|one| one.id).collect::<Vec<_>>(),
        newest
    );
}

/// Starts a session with one card at a moment, and says whether it was marked as seen before.
fn one_card(
    store: &mut ProfileStore,
    item: &ReviewAdmission,
    id: &str,
    now: i64,
) -> (ReviewSession, bool) {
    let start = ReviewStart {
        command_id: format!("{id}-start"),
        session_id: ReviewSessionId(id.into()),
        mode: practice(std::slice::from_ref(item)),
    };
    let session = store
        .review_start(&start, std::slice::from_ref(item), now)
        .unwrap()
        .session;
    let help = &session.encounter.as_ref().unwrap().conditions.scaffolds;
    let seen = help.contains(&ScaffoldKind::SolutionBefore);
    (session, seen)
}

#[test]
fn an_open_review_is_unfinished_in_the_language_it_is_about() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission(&mut store, "one");
    let review = |package_id: Option<&str>| SessionMode::Continuous {
        package_id: package_id.map(str::to_owned),
    };
    let found = |store: &ProfileStore, package: &str| store.unfinished_review(package).unwrap();
    // Which language it is about is said by the Review, and otherwise by its question.
    for (name, said) in [("said", Some("package")), ("asked", None)] {
        let open = start(&mut store, name, std::slice::from_ref(&item), review(said));
        assert_eq!(found(&store, "package"), Some(open.id.clone()), "{name}");
        assert_eq!(found(&store, "other"), None, "{name}");
        let stop = ReviewCommand::Stop {
            mutation: mutation(&open, &format!("{name}-stop")),
        };
        store.review_apply(&stop, 101).unwrap();
        assert_eq!(found(&store, "package"), None, "{name}");
    }
    let open = start(&mut store, "answered", &[item], review(Some("package")));
    let shown = reveal(&mut store, &open, "reveal");
    submit(&mut store, &shown, "submit");
    assert_eq!(
        found(&store, "package"),
        None,
        "nothing is left to answer in it"
    );
}

#[test]
fn an_answer_that_was_shown_helps_for_an_hour_and_not_forever() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission(&mut store, "left");
    // The answer is shown, and the card is left without a rating.
    let (session, seen) = one_card(&mut store, &item, "left", 100);
    assert!(!seen);
    reveal(&mut store, &session, "left-reveal");
    assert!(one_card(&mut store, &item, "soon", 101 + 3_599).1);
    let (session, seen) = one_card(&mut store, &item, "later", 101 + 3_600);
    assert!(!seen);
    let shown = reveal(&mut store, &session, "later-reveal");
    submit(&mut store, &shown, "later-submit");
    assert_eq!(state(&store, "meaning"), KnowledgeState::Known);
}

#[test]
fn a_solution_helps_with_another_card_about_the_same_link_unless_it_was_answered_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    for (link, is_answered) in [("left", false), ("answered", true)] {
        let card = admission_for(&mut store, &format!("{link}-card"), link);
        let other = admission_for(&mut store, &format!("{link}-other"), link);
        let (session, seen) = one_card(&mut store, &card, link, 100);
        assert!(!seen);
        let shown = reveal(&mut store, &session, &format!("{link}-reveal"));
        if is_answered {
            submit(&mut store, &shown, &format!("{link}-submit"));
        }
        // The answer itself says how long ago that was.
        let seen = one_card(&mut store, &other, &format!("{link}-soon"), 200).1;
        assert_eq!(seen, !is_answered, "{link}");
    }
}

#[test]
fn what_is_opened_after_the_answer_was_shown_is_no_help() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    for (id, before) in [("before", true), ("after", false)] {
        let item = admission_for(&mut store, id, id);
        let (mut session, _) = one_card(&mut store, &item, id, 100);
        for reveals in [before, !before] {
            session = if reveals {
                reveal(&mut store, &session, &format!("{id}-reveal"))
            } else {
                let opened = ReviewCommand::Scaffold {
                    mutation: mutation(&session, &format!("{id}-source")),
                    encounter_id: session.encounter.as_ref().unwrap().id.clone(),
                    scaffold: ScaffoldKind::Source,
                };
                store.review_apply(&opened, 101).unwrap().session
            };
        }
        submit(&mut store, &session, &format!("{id}-submit"));
    }
    let known = |entry| store.link_states(&[tested(entry, "meaning")]).unwrap()[0];
    // "before": the answer was shown before the source was opened.
    assert_eq!(known("before"), KnowledgeState::Known);
    assert_eq!(known("after"), KnowledgeState::Untracked);
}
