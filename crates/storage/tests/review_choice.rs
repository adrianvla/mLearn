#[path = "support/review.rs"]
pub mod support;
use mlearn_core::{history::Said, *};
use mlearn_storage::{ProfileStore, StorageError};
use std::path::Path;
use support::*;

fn events(path: &Path, kind: &str) -> Vec<serde_json::Value> {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db
        .prepare("SELECT id,body FROM event WHERE body->>'$.k'=?1 ORDER BY n")
        .unwrap();
    let rows = statement.query_map([kind], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    });
    rows.unwrap()
        .map(|row| {
            let (id, body) = row.unwrap();
            let mut event: serde_json::Value = serde_json::from_str(&body).unwrap();
            event["id"] = id.into();
            event
        })
        .collect()
}

#[test]
fn every_choice_is_saved_once_with_the_question_it_leads_to() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let item = admission(&mut store, "one");
    let command = ReviewCommand::Start {
        start: ReviewStart {
            command_id: "start".into(),
            session_id: ReviewSessionId("s".into()),
            mode: SessionMode::Continuous { package_id: None },
        },
    };
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON review_receipts BEGIN SELECT RAISE(ABORT,'disk failure fixture'); END;").unwrap();
    assert!(
        store
            .review_choose(&command, &chosen(Some(&item)), 100)
            .is_err()
    );
    assert_eq!(
        events(&path, "pick/1").len(),
        0,
        "a choice without its question"
    );
    db.execute_batch("DROP TRIGGER fail_receipt;").unwrap();

    let started = store
        .review_choose(&command, &chosen(Some(&item)), 100)
        .unwrap();
    // A repeated command keeps the first choice, whatever is handed over with it.
    let again = store.review_choose(&command, &chosen(None), 999).unwrap();
    assert_eq!(again, started);
    let shown = reveal(&mut store, &started.session, "reveal");
    let done = submit(&mut store, &shown, "submit");
    let ended = next(&mut store, &done, "next", None, 103);
    assert_eq!(ended.state, ReviewSessionState::Complete);

    let picks = events(&path, "pick/1");
    let took: Vec<_> = picks.iter().map(|pick| pick["took"].clone()).collect();
    assert_eq!(took, ["asked", "nothing"]);
    assert_eq!(events(&path, "answer/1")[0]["pick"], picks[0]["id"]);
}

#[test]
fn a_finite_review_ends_when_nothing_helps() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission(&mut store, "one");
    let session = start(
        &mut store,
        "s",
        &[item],
        SessionMode::Finite {
            limit: 5,
            package_id: None,
        },
    );
    assert_eq!(session.total, Some(5));
    let session = reveal(&mut store, &session, "reveal");
    let session = submit(&mut store, &session, "submit");
    assert_eq!(session.state, ReviewSessionState::Active);
    let ended = next(&mut store, &session, "next", None, 103);
    assert_eq!(ended.state, ReviewSessionState::Complete);
    assert_eq!((ended.completed, ended.total), (1, Some(1)));
}

#[test]
fn a_solution_is_saved_with_all_it_showed_under_the_name_of_its_answer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let right = Some(AttemptQuality::Fluent);
    let asked = [("over", None), ("answered", right)];
    for (name, quality) in asked {
        let item = admission_for(&mut store, name, name);
        let session = start(
            &mut store,
            name,
            &[item],
            SessionMode::Continuous { package_id: None },
        );
        let session = reveal(&mut store, &session, &format!("{name}-reveal"));
        let command = ReviewCommand::Submit {
            mutation: mutation(&session, &format!("{name}-submit")),
            response: response(&session, quality),
        };
        store.review_apply(&command, 102).unwrap();
    }
    let (solutions, answers) = (events(&path, "meeting/1"), events(&path, "answer/1"));
    assert_eq!((solutions.len(), answers.len()), (2, 2));
    for (((name, _), solution), answer) in asked.iter().zip(&solutions).zip(&answers) {
        assert_eq!(solution["from"]["id"], answer["id"]);
        let gives =
            ["meaning", "reading"].map(|ability| (tested(name, ability).to_string(), "all".into()));
        let gives: serde_json::Map<_, _> = gives.into_iter().collect();
        assert_eq!(
            solution["scaffolds"][0]["scaffold"]["gives"],
            serde_json::Value::Object(gives)
        );
    }
}

#[test]
fn a_question_that_was_left_open_goes_on_giving_its_cue_away_for_an_hour() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let mut item = admission(&mut store, "one");
    let cue = tested("one", "spelling");
    item.question.given_away = vec![cue.clone()];
    let session = start(
        &mut store,
        "s",
        &[item],
        SessionMode::Continuous { package_id: None },
    );
    let open = |store: &ProfileStore, now| store.review_open_cues(now).unwrap();
    assert_eq!(open(&store, 100 + 3_599), [cue]);
    assert_eq!(open(&store, 100 + 3_600), []);
    reveal(&mut store, &session, "reveal");
    assert_eq!(open(&store, 101), [], "the history knows it from here on");
}

#[test]
fn a_mix_up_is_asked_after_a_second_miss_in_review_and_never_twice_in_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission_for(&mut store, "card", "card");
    let other = admission_for(&mut store, "else", "else");
    let review = || SessionMode::Continuous { package_id: None };
    let practised = practice(std::slice::from_ref(&item));
    let asked = [
        miss(&mut store, &item, "practice-1", practised.clone()).1,
        miss(&mut store, &item, "first", review()).1,
        miss(&mut store, &item, "practice-2", practised).1,
        miss(&mut store, &item, "second", review()).1,
        miss(&mut store, &item, "third", review()).1,
        miss(&mut store, &other, "other", review()).1,
        miss(&mut store, &item, "fourth", review()).1,
    ];
    assert_eq!(asked, [false, false, false, true, false, false, true]);
}

#[test]
fn only_a_guess_or_words_are_saved_about_a_mix_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let guess = tested("other", "meaning");
    let answers = [
        ("skip", MixUpAnswer::Skip),
        (
            "guess",
            MixUpAnswer::Guess {
                link: guess.clone(),
            },
        ),
        (
            "text",
            MixUpAnswer::Text {
                text: " mine ".into(),
            },
        ),
    ];
    for (name, answer) in answers {
        let item = admission_for(&mut store, name, name);
        miss(
            &mut store,
            &item,
            &format!("{name}-1"),
            SessionMode::Continuous { package_id: None },
        );
        let (session, asked) = miss(
            &mut store,
            &item,
            &format!("{name}-2"),
            SessionMode::Continuous { package_id: None },
        );
        assert!(asked);
        let say = |id: &str, answer| ReviewCommand::MixUp {
            mutation: mutation(&session, id),
            answer,
        };
        let stranger = MixUpAnswer::Guess {
            link: tested("stranger", "meaning"),
        };
        for bad in [stranger, MixUpAnswer::Text { text: "  ".into() }] {
            let refused = store.review_apply(&say(&format!("{name}-bad"), bad), 103);
            assert!(matches!(refused, Err(StorageError::Invalid(_))));
        }
        let command = say(&format!("{name}-say"), answer);
        let said = store.review_apply(&command, 103).unwrap();
        assert_eq!(said.session.mix_up, None);
        assert_eq!(store.review_apply(&command, 104).unwrap(), said);
    }
    let said: Vec<Said> = events(&path, "say/1")
        .into_iter()
        .map(|event| serde_json::from_value(event["said"].clone()).unwrap())
        .collect();
    let mixed = |name, with, text: Option<&str>| Said::Mixed {
        on: vec![tested(name, "meaning")],
        with,
        text: text.map(Into::into),
    };
    let expected = [
        mixed("guess", vec![guess], None),
        mixed("text", vec![], Some("mine")),
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_review_says_how_it_ended_and_the_learner_can_end_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let item = admission_for(&mut store, "card", "card");
    let start = |id: &str| ReviewCommand::Start {
        start: ReviewStart {
            command_id: format!("{id}-start"),
            session_id: ReviewSessionId(id.into()),
            mode: SessionMode::Continuous { package_id: None },
        },
    };
    let mut nothing = chosen(None);
    // It was missed, but not in this session.
    nothing.left = vec![mlearn_storage::Left {
        link: tested("card", "meaning"),
        has_tries: false,
    }];
    let over = store.review_choose(&start("seen"), &nothing, 100).unwrap();
    assert_eq!(over.session.state, ReviewSessionState::Complete);
    assert_eq!(over.session.end, Some(ReviewEnd::NothingHelps));

    let open = store.review_choose(&start("open"), &chosen(Some(&item)), 100);
    let open = open.unwrap().session;
    assert_eq!(open.end, None);
    let stop = ReviewCommand::Stop {
        mutation: mutation(&open, "stop"),
    };
    let ended = store.review_apply(&stop, 101).unwrap().session;
    assert_eq!(ended.state, ReviewSessionState::Stopped);
    assert_eq!((ended.encounter, ended.end), (None, None));
}

/// What a typed text is taken for is said beside it. Taking that back leaves the text.
#[test]
fn a_typed_text_stays_whatever_becomes_of_the_word_it_was_taken_for() {
    let taken = MixUpGuess {
        link: tested("taken", "meaning"),
        shown: "taken".into(),
        sound: None,
        meaning: None,
    };
    let (one, many) = (
        TypedGuess::Taken { text: "tooken".into(), guess: taken.clone() },
        TypedGuess::Offered { text: "tooken".into(), guesses: vec![taken.clone()] },
    );
    let guess = MixUpAnswer::Guess { link: taken.link.clone() };
    for (typed, answer, is_with, is_undone) in [
        (&one, MixUpAnswer::Skip, true, false),
        (&one, MixUpAnswer::AsWritten, true, true),
        (&many, MixUpAnswer::AsWritten, false, false),
        (&many, guess, true, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile");
        let mut store = ProfileStore::open(&path).unwrap();
        let item = admission_for(&mut store, "card", "card");
        let review = || SessionMode::Continuous { package_id: None };
        miss(&mut store, &item, "one", review());
        let (session, _) = miss(&mut store, &item, "two", review());
        let say = |session: &ReviewSession, id: &str, answer| ReviewCommand::MixUp {
            mutation: mutation(session, id),
            answer,
        };
        let text = say(&session, "text", MixUpAnswer::Text { text: "tooken".into() });
        let question = MixUpQuestion { typed: Some(typed.clone()), ..session.mix_up.clone().unwrap() };
        let shown = store.review_typed(&text, question.clone(), 103).unwrap();
        assert_eq!(shown.session.mix_up.as_ref(), Some(&question), "it is still there after a restart");
        assert_eq!(store.review_typed(&text, question, 104).unwrap(), shown);
        let over = store.review_apply(&say(&shown.session, "over", answer), 105).unwrap();
        assert_eq!(over.session.mix_up, None);

        let said = events(&path, "say/1");
        assert_eq!(said[0]["said"]["mixed"]["text"], "tooken");
        assert_eq!(said.len(), 1 + usize::from(is_with));
        let undone = events(&path, "edit/1");
        assert_eq!(undone.len(), usize::from(is_undone));
        if is_undone {
            assert_eq!(undone[0]["of"], said[1]["id"], "only the word is taken back");
        }
    }
}
