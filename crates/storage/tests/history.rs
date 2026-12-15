#[path = "support/conversation.rs"]
pub mod chat;
#[path = "support/review.rs"]
pub mod review;

use mlearn_core::*;
use rusqlite::Connection;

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
