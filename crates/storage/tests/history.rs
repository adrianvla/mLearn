#[path = "support/conversation.rs"]
pub mod chat;
#[path = "support/review.rs"]
pub mod review;

use mlearn_core::*;
use rusqlite::Connection;

const NOW: i64 = 1_735_689_600;

#[test]
fn killed_maintenance_resumes_at_the_next_interval_without_recounting() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    if let Some(path) = std::env::var_os("MLEARN_HISTORY_CHILD") {
        let mut store = mlearn_storage::ProfileStore::open(std::path::Path::new(&path)).unwrap();
        let first = store.compact_history("resume", true, NOW).unwrap();
        assert_eq!(first.intervals, 1);
        println!("interval durable");
        std::io::stdout().flush().unwrap();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        panic!("expected process termination");
    }
    let (dir, mut store, thread) = chat::fixture();
    let item = review::admission(&mut store, "term");
    let s = review::start(
        &mut store,
        "session",
        &[item],
        ReviewMode::Finite { limit: 1 },
    );
    let s = review::reveal(&mut store, &s, "show");
    review::submit(&mut store, &s, "answer");
    let turn = chat::send(&mut store, &thread, "turn");
    chat::finish(&mut store, &turn);
    drop(store);
    let path = dir.path().join("profile.sqlite");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "killed_maintenance_resumes_at_the_next_interval_without_recounting",
            "--nocapture",
        ])
        .env("MLEARN_HISTORY_CHILD", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    assert!(
        output
            .lines()
            .any(|line| line.unwrap().contains("interval durable"))
    );
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    let mut store = mlearn_storage::ProfileStore::open(&path).unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TRIGGER interrupt BEFORE DELETE ON conversation_traces
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
    )
    .unwrap();
    assert!(store.compact_history("resume", true, NOW).is_err());
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
    assert_eq!(
        store
            .compact_history("resume", true, NOW)
            .unwrap()
            .intervals,
        2
    );
    assert!(store.compact_history("resume", true, NOW).unwrap().finished);
    let totals: (u32, u32) = db
        .query_row(
            "SELECT (SELECT sum(attempts) FROM history_review),
        sum(quantity) FROM history_activity WHERE kind LIKE 'trace:%'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(totals, (1, 3));
}

#[test]
fn checkpoint_mismatch_rolls_back_staged_archive_and_preserves_review() {
    let (dir, mut store, _) = chat::fixture();
    let item = review::admission(&mut store, "term");
    let s = review::start(&mut store, "s", &[item], ReviewMode::Finite { limit: 1 });
    let s = review::reveal(&mut store, &s, "show");
    let done = review::submit(&mut store, &s, "answer");
    let db = Connection::open(dir.path().join("profile.sqlite")).unwrap();
    db.execute(
        "UPDATE retrieval_checkpoints SET document=json_set(document,'$[0].measurements',77)",
        [],
    )
    .unwrap();
    assert!(
        store
            .compact_history("bad", true, NOW)
            .unwrap_err()
            .to_string()
            .contains("differs")
    );
    assert_eq!(store.review_session(&done.id).unwrap(), done);
    assert!(store.review_archive_after(0).unwrap().is_none());
    assert_eq!(
        store.knowledge(&[review::key("meaning")]).unwrap()[0].assessed,
        Some(true)
    );
}

#[test]
fn archive_retains_two_keys_schedule_and_content_after_restart() {
    let (dir, mut store, thread) = chat::fixture();
    let item = review::admission(&mut store, "term");
    let material = store.material(&review::material_id(&item)).unwrap();
    for id in ["one", "two"] {
        let s = review::start(
            &mut store,
            id,
            std::slice::from_ref(&item),
            if id == "one" {
                ReviewMode::Finite { limit: 1 }
            } else {
                review::practice(std::slice::from_ref(&item))
            },
        );
        let s = review::reveal(&mut store, &s, &format!("show-{id}"));
        review::submit(&mut store, &s, &format!("rate-{id}"));
    }
    let turn = chat::send(&mut store, &thread, "turn");
    chat::finish(&mut store, &turn);
    let messages = chat::page(&mut store, &thread);
    let schedule = review::schedule(&store, &item).unwrap();
    let keys = [review::key("meaning"), review::key("reading")];
    let knowledge = store.knowledge(&keys).unwrap();
    let prediction = store.decision_prediction(&item, &keys[0], 200).unwrap();
    let query = ProgressQuery {
        scope: Some(CollectionQuery {
            package_id: Some("package".into()),
            surface: CollectionSurface::Material,
            filter: CollectionFilter::Text {
                text: "term".into(),
            },
            sort: CollectionSort::Default,
            after: None,
        }),
        capability: None,
        after: None,
    };
    let page = store.progress(&query).unwrap();
    assert_eq!((page.attempts, page.assessed, page.fluent), (2, 4, 4));
    assert!(
        page.items
            .iter()
            .all(|row| matches!(row.period, HistoryPeriod::Detail { .. }))
    );
    assert_eq!(
        store
            .compact_history("small", false, NOW)
            .unwrap()
            .intervals,
        0
    );
    assert_eq!(
        store
            .compact_history("recent", true, 200)
            .unwrap()
            .intervals,
        0
    );
    let first = store.compact_history("manual", true, NOW).unwrap();
    assert_eq!(first.intervals, 1);
    drop(store);
    let path = dir.path().join("profile.sqlite");
    let mut store = mlearn_storage::ProfileStore::open(&path).unwrap();
    assert_eq!(
        store
            .compact_history("manual", true, NOW)
            .unwrap()
            .intervals,
        2
    );
    let done = store.compact_history("manual", true, NOW).unwrap();
    assert!(done.finished);
    assert_eq!(
        store.compact_history("manual", true, NOW + 100).unwrap(),
        done
    );
    assert_eq!(store.knowledge(&keys).unwrap(), knowledge);
    let page = store.progress(&query).unwrap();
    assert_eq!((page.attempts, page.assessed, page.fluent), (2, 4, 4));
    assert_eq!(page.items.len(), 2);
    assert!(
        page.items
            .iter()
            .all(|row| matches!(row.period, HistoryPeriod::Summary { days: 7 }))
    );
    let single = store
        .progress(&ProgressQuery {
            capability: Some("meaning".into()),
            ..query
        })
        .unwrap();
    assert_eq!((single.attempts, single.assessed, single.fluent), (2, 2, 2));
    assert!(
        single
            .items
            .iter()
            .all(|row| row.observations.len() == 1 && row.observations[0].capability == "meaning")
    );
    assert_eq!(
        store.decision_prediction(&item, &keys[0], 200).unwrap(),
        prediction
    );
    assert_eq!(chat::page(&mut store, &thread), messages);
    assert_eq!(store.material(&material.id).unwrap(), material);
    let (cursor, bytes) = store.review_archive_after(0).unwrap().unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1]["previous_schedule"],
        serde_json::to_string(&schedule).unwrap()
    );
    assert_eq!(review::schedule(&store, &item), Some(schedule));
    assert_eq!(rows[0]["observations"].as_array().unwrap().len(), 2);
    assert!(store.review_archive_after(cursor).unwrap().is_none());
    let db = Connection::open(path).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM review_attempts", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        0
    );
    db.execute("DELETE FROM retrieval_checkpoints", []).unwrap();
    let replay = store
        .decision_prediction(&item, &keys[0], 200)
        .unwrap()
        .unwrap();
    assert_eq!(replay.history, PredictionHistory::RetainedReplay);
    assert_eq!(replay.measurements, 2);
    assert_eq!(replay.chance, prediction.unwrap().chance);
}

#[test]
fn one_answer_with_two_capabilities_rolls_up_once_and_traces_are_not_answers() {
    let (dir, mut store, thread) = chat::fixture();
    let item = review::admission(&mut store, "term");
    let session = review::start(&mut store, "s", &[item], ReviewMode::Finite { limit: 1 });
    let revealed = review::reveal(&mut store, &session, "reveal");
    review::submit(&mut store, &revealed, "submit");
    let turn = chat::send(&mut store, &thread, "turn");
    chat::finish(&mut store, &turn);
    let db = Connection::open(dir.path().join("profile.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TEMP TABLE history_batch AS SELECT id FROM history_sessions;
        CREATE TEMP TABLE history_generations AS SELECT id FROM conversation_generations;",
    )
    .unwrap();
    for sql in [
        include_str!("../src/history_review.sql"),
        include_str!("../src/history_activity.sql"),
        include_str!("../src/history_traces.sql"),
    ] {
        db.execute(sql, [500]).unwrap();
    }
    let tuple: (i64,i64,String,String) = db.query_row(
        "SELECT days,sum(attempts),json_extract(outcomes,'$[0][1]'),json_extract(outcomes,'$[1][1]')
        FROM history_review", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(tuple, (7, 1, "meaning".into(), "reading".into()));
    let counts: (u32,u32,u32) = db.query_row(
        "SELECT sum(quantity) FILTER(WHERE kind='receipt'),sum(quantity) FILTER(WHERE kind LIKE 'trace:%'),
         sum(quantity) FILTER(WHERE kind LIKE '%disclosure%') FROM history_activity", [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(counts, (3, 3, 2));
}
