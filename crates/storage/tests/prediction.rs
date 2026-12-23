#[path = "support/review.rs"]
mod support;
use mlearn_core::*;
use mlearn_storage::ProfileStore;
use support::*;

#[test]
fn an_estimate_follows_every_answer_undo_and_correction_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let item = admission(&mut store, "one");
    let link = tested("stable", "meaning");
    let estimate = |store: &ProfileStore| store.prediction(&link, 5_000).unwrap();
    assert_eq!(estimate(&store), None);
    let mut answer = |store: &mut ProfileStore, id: &str| {
        let items = std::slice::from_ref(&item);
        let session = start(store, id, items, practice(items));
        let session = reveal(store, &session, &format!("{id}-reveal"));
        submit(store, &session, &format!("{id}-submit"))
    };
    answer(&mut store, "first");
    let once = estimate(&store).unwrap();
    assert_eq!(once.measurements, 1);
    let second = answer(&mut store, "second");
    let twice = estimate(&store).unwrap();
    assert!(twice.measurements == 2 && twice.chance > once.chance);

    let undo = ReviewCommand::Undo {
        mutation: mutation(&second, "undo"),
    };
    let undone = store.review_apply(&undo, 200).unwrap().session;
    assert_eq!(estimate(&store), Some(once));
    let correct = ReviewCommand::Correct {
        mutation: mutation(&undone, "correct"),
        response: response(&undone, Some(AttemptQuality::Missed)),
    };
    store.review_apply(&correct, 201).unwrap();
    let missed = estimate(&store).unwrap();
    assert!(missed.measurements == 2 && missed.chance < once.chance);
    drop(store);
    let store = ProfileStore::open(&path).unwrap();
    assert_eq!(estimate(&store), Some(missed));
    let other = store.prediction(&tested("other", "meaning"), 5_000);
    assert_eq!(other.unwrap(), None);
}
