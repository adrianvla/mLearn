#[path = "support/review.rs"]
pub mod support;
use mlearn_core::{history::KnowledgeState, *};
use mlearn_storage::ProfileStore;
use support::*;

#[test]
fn wholly_untested_response_can_be_corrected_without_becoming_a_second_attempt() {
    // Given an initially untested response.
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
    let session = store
        .review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(&session, "submit"),
                response: response(&session, None),
            },
            102,
        )
        .unwrap()
        .session;
    let undone = store
        .review_apply(
            &ReviewCommand::Undo {
                mutation: mutation(&session, "undo"),
            },
            103,
        )
        .unwrap()
        .session;
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    // When the user replaces that report after restart.
    let corrected = store
        .review_apply(
            &ReviewCommand::Correct {
                mutation: mutation(&undone, "correct"),
                response: response(&undone, Some(AttemptQuality::Missed)),
            },
            999,
        )
        .unwrap()
        .session;
    // Then it is still one attempt, and it counts.
    assert_eq!(corrected.completed, 1);
    assert_eq!(state(&store, "meaning"), KnowledgeState::Unknown);
}
