//! Reproducible storage workload. SQL is used only to measure the closed profile.
#[path = "../tests/support/conversation.rs"]
pub mod chat;
#[path = "../tests/support/review.rs"]
pub mod review;
use mlearn_core::*;
use mlearn_storage::ProfileStore;
use review::{admission_for, mutation, response};
use rusqlite::Connection;

const START: i64 = 1_735_689_600;

fn session(store: &mut ProfileStore, items: &[ReviewAdmission], at: i64) {
    let start = ReviewStart {
        command_id: format!("start-{at}"),
        session_id: ReviewSessionId(format!("session-{at}")),
        mode: ReviewMode::Finite { limit: 25 },
    };
    let mut current = store.review_start(&start, items, at).unwrap().session;
    for index in 0..25 {
        let t = at + index * 30;
        if index != 0 {
            current = store
                .review_next(&mutation(&current, &format!("next-{t}")), None, t)
                .unwrap()
                .session;
        }
        current = store
            .review_apply(
                &ReviewCommand::Reveal {
                    mutation: mutation(&current, &format!("show-{t}")),
                    encounter_id: current.encounter.as_ref().unwrap().id.clone(),
                },
                t + 10,
            )
            .unwrap()
            .session;
        // Each item recurs every ten days. Break fluent streaks before the
        // scheduler would extend the interval beyond that.
        let quality = match ((at - START) / 864_000 + index) % 4 {
            0 => AttemptQuality::Struggled,
            _ => AttemptQuality::Fluent,
        };
        current = store
            .review_apply(
                &ReviewCommand::Submit {
                    mutation: mutation(&current, &format!("rate-{t}")),
                    response: response(&current, Some(quality)),
                },
                t + 20,
            )
            .unwrap()
            .session;
    }
    assert_eq!(current.state, ReviewSessionState::Complete);
}

fn main() {
    let (dir, mut store, mut thread) = chat::fixture();
    let path = dir.path().join("profile.sqlite");
    let mut seed = 14_u32;
    let deck: Vec<_> = (0..3000)
        .map(|i| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let id = format!("term-{seed:08x}");
            let mut item = admission_for(&mut store, &id, &id);
            if i % 2 == 0 {
                item.probe.targets.truncate(1);
            }
            item
        })
        .collect();
    for day in 0..365_u32 {
        let date = START + i64::from(day) * 86400;
        let first = usize::try_from(day % 10).unwrap() * 300;
        for (n, items) in deck[first..first + 300].chunks_exact(25).enumerate() {
            session(&mut store, items, date + i64::try_from(n).unwrap() * 3600);
        }
        for turn in 0..50 {
            let generation = chat::send(&mut store, &thread, &format!("g-{day}-{turn}"));
            thread.revision = generation.conversation_revision;
            let ms = (1735689600.0 + f64::from(day) * 86400.0 + f64::from(turn) * 60.0) * 1000.0;
            store
                .record_conversation_request(&GenerationRequestRecord {
                    command_id: format!("request-{}", generation.id.0),
                    generation_id: generation.id.clone(),
                    prompt: "Continue the conversation".into(),
                    request: "{\"messages\":[]}".into(),
                    started_at_ms: ms,
                })
                .unwrap();
            store
                .finish_conversation_generation(&GenerationFinish {
                    command_id: format!("finish-{}", generation.id.0),
                    generation_id: generation.id,
                    outcome: GenerationOutcome::Complete {
                        response: "Tell me more.".into(),
                    },
                    finished_at_ms: ms + 500.0,
                })
                .unwrap();
        }
        let bytes: u64 = dir
            .path()
            .read_dir()
            .unwrap()
            .map(|f| f.unwrap().metadata().unwrap().len())
            .sum();
        assert!(bytes < 4_000_000_000);
        if day % 30 == 0 {
            println!("day {}: {bytes}", day + 1);
        }
    }
    if std::env::args().nth(1).as_deref() == Some("--compact") {
        compare(&path, store, &deck);
    } else {
        drop(store);
    }
    let db = Connection::open(path).unwrap();
    let mut usage = db
        .prepare(
            "SELECT coalesce(s.tbl_name,d.name),sum(d.pgsize) FROM dbstat d
         LEFT JOIN sqlite_schema s ON s.name=d.name GROUP BY 1 ORDER BY 2 DESC",
        )
        .unwrap();
    let mut rows = usage.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        println!(
            "{} {}",
            row.get::<_, String>(0).unwrap(),
            row.get::<_, u64>(1).unwrap()
        );
    }
}

fn compare(path: &std::path::Path, mut store: ProfileStore, deck: &[ReviewAdmission]) {
    let db = Connection::open(path).unwrap();
    let now = START + 455 * 86400;
    let evidence = |store: &ProfileStore, replay: bool| {
        let mut values = Vec::new();
        for item in deck {
            for target in &item.probe.targets {
                let key = target.key.as_ref().unwrap();
                values.push((
                    store.knowledge(std::slice::from_ref(key)).unwrap(),
                    if replay {
                        store.replay_prediction(item, key, now)
                    } else {
                        store.decision_prediction(item, key, now)
                    }
                    .unwrap()
                    .unwrap(),
                ));
            }
        }
        values
    };
    let protected = || {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for query in [
            "SELECT content FROM materials ORDER BY id",
            "SELECT data FROM conversation_messages ORDER BY id",
            "SELECT document FROM review_schedules ORDER BY material_id,probe_id",
            "SELECT document FROM retrieval_checkpoints ORDER BY package_id,target_id,capability,revision,direction,contract",
        ] {
            let mut stmt = db.prepare(query).unwrap();
            let mut rows = stmt.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                hash.update(row.get::<_, String>(0).unwrap());
            }
        }
        hash.finalize()
    };
    let before = evidence(&store, false);
    let baseline = evidence(&store, true);
    let digest = protected();
    assert!(
        store
            .storage_usage(0)
            .unwrap()
            .iter()
            .any(|row| row.over_budget)
    );
    let mut result = store.compact_history("year", false, now).unwrap();
    while !result.finished {
        assert!(result.intervals < 64);
        result = store.compact_history("year", false, now).unwrap();
    }
    drop(store);
    let store = ProfileStore::open(path).unwrap();
    assert_eq!(protected(), digest);
    let after = evidence(&store, false);
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(a, b);
    }
    let totals: (i64, i64, i64) = db
        .query_row(
            "SELECT sum(attempts),sum(attempts*json_array_length(outcomes)),
        (SELECT count(*) FROM review_attempts) FROM history_review",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(totals, (109500, 164250, 0));
    // Replay independently of checkpoints without changing the profile.
    for ((state, prior), (new_state, replayed)) in baseline.iter().zip(evidence(&store, true)) {
        assert_eq!(*state, new_state);
        assert_eq!(replayed, *prior);
    }
    println!(
        "verified {} keys, {} intervals, {totals:?}, exact replay and protected contents",
        before.len(),
        result.intervals
    );
}
