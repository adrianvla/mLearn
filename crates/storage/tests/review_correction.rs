#[path = "support/links.rs"]
mod links;
#[path = "support/review.rs"]
mod support;
use mlearn_core::{
    history::{Got, Judge, KnowledgeState},
    *,
};
use mlearn_storage::ProfileStore;
use support::*;

#[test]
fn undo_and_correction_keep_the_next_card_and_work_the_date_out_again() {
    // Given a completed response followed by an independently revealed next cue.
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let one = admission(&mut store, "one");
    let two = admission(&mut store, "two");
    let session = start(
        &mut store,
        "s",
        &[one.clone(), two],
        ReviewMode::Finite { limit: 2 },
    );
    let session = reveal(&mut store, &session, "reveal");
    let session = submit(&mut store, &session, "submit");
    let session = store
        .review_next(&mutation(&session, "next"), None, 103)
        .unwrap()
        .session;
    let session = reveal(&mut store, &session, "reveal-next");
    let suspended = session.encounter.clone();
    // A peer owns the same probe scheduler before this session retracts.
    let peer = store
        .review_start(
            &ReviewStart {
                command_id: "start-peer".into(),
                session_id: ReviewSessionId("peer".into()),
                mode: ReviewMode::Continuous,
            },
            std::slice::from_ref(&one),
            100_000,
        )
        .unwrap()
        .session;
    let peer = reveal(&mut store, &peer, "reveal-peer");
    submit(&mut store, &peer, "submit-peer");
    let twice_right = schedule(&store, &one).unwrap();
    assert_eq!(twice_right.interval_seconds, 2 * 86_400);
    // When Undo/correction replace only the original physical response.
    let undone = store
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&session, "undo"),
            },
            104,
        )
        .unwrap()
        .session;
    assert!(undone.encounter.as_ref().unwrap().correction);
    assert_eq!(
        undone.encounter.as_ref().unwrap().answer.as_deref(),
        Some("answer")
    );
    assert_eq!(undone.completed, 1);
    let corrected = store
        .review_apply(
            &ReviewCommand::Correct {
                mutation: mutation(&undone, "correct"),
                response: response(&undone, Some(AttemptQuality::Missed)),
            },
            105,
        )
        .unwrap()
        .session;
    // Then the later answer is one day old, not two: the first one was a miss.
    let once_right = schedule(&store, &one).unwrap();
    assert_eq!(once_right.interval_seconds, 86_400);
    assert_eq!(once_right.due_at - 86_400, twice_right.due_at - 2 * 86_400);
    assert_eq!(corrected.encounter, suspended);
    assert_eq!(corrected.completed, 1);
}

#[test]
fn a_correction_keeps_its_time_and_the_newest_evidence_shows() {
    // Given an ordinary revealed retrieval with one unresolved capability.
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission(&mut store, "one");
    let session = start(
        &mut store,
        "s",
        std::slice::from_ref(&item),
        ReviewMode::Finite { limit: 1 },
    );
    let session = reveal(&mut store, &session, "reveal");
    let mut grades = response(&session, Some(AttemptQuality::Fluent));
    grades.grades[1].quality = None;
    let session = store
        .review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(&session, "submit"),
                response: grades,
            },
            102,
        )
        .unwrap()
        .session;
    let states = ["meaning", "reading"].map(|ability| state(&store, ability));
    assert_eq!(states, [KnowledgeState::Known, KnowledgeState::Untracked]);
    let undone = store
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&session, "undo"),
            },
            104,
        )
        .unwrap()
        .session;
    // Going back alone changes nothing.
    assert!(schedule(&store, &item).is_some());
    assert_eq!(state(&store, "meaning"), KnowledgeState::Known);
    let first = evidence(&store, "meaning");
    assert_eq!(first.len(), 1);
    assert!(!first[0].undone && !first[0].corrected);
    // When correction replaces rather than adds evidence under original conditions.
    store
        .review_apply(
            &ReviewCommand::Correct {
                mutation: mutation(&undone, "correct"),
                response: response(&undone, Some(AttemptQuality::Missed)),
            },
            999,
        )
        .unwrap();
    // Then the same answer counts again, at the moment it was given.
    assert_eq!(state(&store, "meaning"), KnowledgeState::Unknown);
    let found = evidence(&store, "meaning");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, first[0].id);
    assert_eq!(found[0].t, 102_000);
    assert!(found[0].corrected && !found[0].undone && found[0].now);
    assert_eq!(
        found[0].what,
        Told::Answered {
            got: Got::Wrong,
            judge: Judge::Learner,
            helped: false,
            worked: false,
            response: None,
        }
    );
    assert_eq!(schedule(&store, &item).unwrap().due_at, 162);
    let link = tested("stable", "meaning");
    links::say(&mut store, "known", link.clone(), Some(true));
    assert_eq!(state(&store, "meaning"), KnowledgeState::Known);
    links::say(&mut store, "withdraw", link, None);
    assert_eq!(state(&store, "meaning"), KnowledgeState::Unknown);
}

#[test]
fn a_slip_several_answers_back_is_corrected_and_the_learner_is_back_where_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let names = ["one", "two", "three", "four", "five"];
    let items = names.map(|name| admission_for(&mut store, name, name));
    let mut session = start(&mut store, "s", &items, ReviewMode::Finite { limit: 5 });
    for name in &names[..4] {
        session = reveal(&mut store, &session, &format!("{name}-reveal"));
        session = submit(&mut store, &session, &format!("{name}-submit"));
        let next = mutation(&session, &format!("{name}-next"));
        session = store.review_next(&next, None, 103).unwrap().session;
    }
    let session = reveal(&mut store, &session, "five-reveal");
    let here = session.encounter.clone();
    let mut steps = 0;
    let mut back = |store: &mut ProfileStore, session: &ReviewSession| {
        steps += 1;
        let undo = ReviewCommand::Undo {
            mutation: mutation(session, &format!("back-{steps}")),
        };
        store.review_apply(&undo, 200).map(|commit| commit.session)
    };
    let cue = |session: &ReviewSession| session.encounter.as_ref().unwrap().cue.clone();

    // All the way back, and straight to where they were without changing anything.
    let mut far = session.clone();
    for name in ["four", "three", "two", "one"] {
        assert!(far.can_undo);
        far = back(&mut store, &far).unwrap();
        assert_eq!(cue(&far), name);
    }
    assert!(!far.can_undo);
    assert!(back(&mut store, &far).is_err());
    let keep = store.review_next(&mutation(&far, "keep"), None, 201).unwrap();
    assert_eq!(keep.session.encounter, here);
    assert_eq!(keep.session.completed, 4);

    // The slip was three answers ago. The app closes on the way.
    let four = back(&mut store, &keep.session).unwrap();
    let three = back(&mut store, &four).unwrap();
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    let two = back(&mut store, &three).unwrap();
    assert_eq!(cue(&two), "two");
    let correct = ReviewCommand::Correct {
        mutation: mutation(&two, "correct"),
        response: response(&two, Some(AttemptQuality::Missed)),
    };
    let done = store.review_apply(&correct, 300).unwrap().session;
    assert_eq!(done.encounter, here);
    assert_eq!((done.completed, done.can_undo), (4, true));
    let links = names.map(|name| tested(name, "meaning"));
    let states = store.link_states(&links).unwrap();
    let known = KnowledgeState::Known;
    let expected = [known, KnowledgeState::Unknown, known, known];
    assert_eq!(states[..4], expected);
    assert_eq!(states[4], KnowledgeState::Untracked);
    let db = rusqlite::Connection::open(&path).unwrap();
    let events: i64 = db
        .query_row("SELECT count(*) FROM event", [], |r| r.get(0))
        .unwrap();
    assert_eq!(events, 5, "four answers and one correction");
}

#[test]
fn going_back_says_what_the_answer_counts_as_and_stores_nothing_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let item = admission(&mut store, "one");
    let session = start(&mut store, "s", &[item], ReviewMode::Finite { limit: 1 });
    let session = reveal(&mut store, &session, "reveal");
    let mut easy = response(&session, Some(AttemptQuality::Fluent));
    easy.grades[0].easy = true;
    let submit = ReviewCommand::Submit {
        mutation: mutation(&session, "submit"),
        response: easy.clone(),
    };
    let mut session = store.review_apply(&submit, 102).unwrap().session;
    let kept = |session: &ReviewSession| {
        let grades = session.encounter.as_ref().unwrap().kept.as_ref().unwrap();
        let grades = grades.iter().map(|grade| (grade.quality, grade.easy));
        grades.collect::<Vec<_>>()
    };
    let given = |quality, easy| vec![(quality, easy)];
    let rest = easy.grades.len() - 1;
    let mut expected = given(Some(AttemptQuality::Fluent), true);
    expected.extend(vec![(Some(AttemptQuality::Fluent), false); rest]);
    for (step, quality) in [Some(AttemptQuality::Struggled), None].into_iter().enumerate() {
        let undo = ReviewCommand::Undo {
            mutation: mutation(&session, &format!("back-{step}")),
        };
        session = store.review_apply(&undo, 200).unwrap().session;
        assert_eq!(kept(&session), expected);
        // The same after a restart, in the list, and when the command is only repeated.
        store = ProfileStore::open(&path).unwrap();
        assert_eq!(store.review_session(&session.id).unwrap(), session);
        assert_eq!(store.review_sessions().unwrap()[0], session);
        assert_eq!(store.review_apply(&undo, 201).unwrap().session, session);
        let db = rusqlite::Connection::open(&path).unwrap();
        let stored = "SELECT (SELECT group_concat(projection) FROM review_sessions)
            ||(SELECT group_concat(projection) FROM review_encounters)";
        let stored: String = db.query_row(stored, [], |r| r.get(0)).unwrap();
        assert!(!stored.contains("kept"));
        let correct = ReviewCommand::Correct {
            mutation: mutation(&session, &format!("correct-{step}")),
            response: response(&session, quality),
        };
        session = store.review_apply(&correct, 300).unwrap().session;
        expected = vec![(quality, false); easy.grades.len()];
    }
    // An answer that was taken back counts as nothing.
    let undo = ReviewCommand::Undo {
        mutation: mutation(&session, "back-last"),
    };
    let session = store.review_apply(&undo, 400).unwrap().session;
    assert_eq!(kept(&session), []);
}
