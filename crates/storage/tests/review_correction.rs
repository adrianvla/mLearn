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
    assert_eq!(undone.completed, 0);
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
    assert!(schedule(&store, &item).is_none());
    assert_eq!(state(&store, "meaning"), KnowledgeState::Untracked);
    let undone_answer = evidence(&store, "meaning");
    assert_eq!(undone_answer.len(), 1);
    assert!(undone_answer[0].undone);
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
    assert_eq!(found[0].id, undone_answer[0].id);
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
