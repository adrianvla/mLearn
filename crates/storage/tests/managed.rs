#[path = "support/conversation.rs"]
pub mod chat;
#[path = "support/review.rs"]
pub mod review;
use mlearn_core::{history::KnowledgeState, *};
use mlearn_storage::{ProfileStore, managed::*};
use review::*;

fn connection(issuer: &str) -> Credentials {
    Credentials {
        issuer: issuer.into(),
        subject: "learner".into(),
        token: "secret-token".into(),
    }
}

fn policy() -> Policy {
    Policy {
        institution: "College".into(),
        role: "learner".into(),
        provider: "local".into(),
        required: vec!["package".into()],
        completion: true,
        performance: true,
        assignments: vec![Assignment {
            id: "lesson".into(),
            title: "One".into(),
            key: key("meaning"),
            phrase: "word".into(),
            meaning: "answer".into(),
        }],
    }
}

fn complete(store: &mut ProfileStore, item: &ReviewAdmission, id: &str) {
    let items = std::slice::from_ref(item);
    let session = start(store, id, items, practice(items));
    let session = reveal(store, &session, &format!("reveal-{id}"));
    let command = format!("submit-{id}");
    let done = submit(store, &session, &command);
    assert_eq!(done.state, ReviewSessionState::Complete);
    assert_eq!(submit(store, &session, &command), done);
}

#[test]
fn only_authorized_assignment_observations_survive_the_outbound_projection() {
    let (dir, mut store, thread) = chat::fixture();
    let turn = chat::send(&mut store, &thread, "private-chat");
    chat::finish(&mut store, &turn);
    let messages = chat::page(&mut store, &thread);
    let a = connection("https://one.invalid");
    let b = connection("https://two.invalid");
    store.apply_managed(&a, &policy()).unwrap();
    store.apply_managed(&b, &policy()).unwrap();
    let mut item = admission(&mut store, "personal-material");
    item.source = None;
    complete(&mut store, &item, "personal");
    assert!(store.managed_queue(&a.id()).unwrap().is_empty());
    let personal = material_id(&item);
    let assigned = store.managed_accounts().unwrap()[0].assignments[0]
        .material_id
        .clone();
    item.subject = ReviewSubject::Material {
        material_id: assigned.clone(),
        material_revision: 1,
    };
    complete(&mut store, &item, "lesson");
    assert_eq!(state(&store, "reading"), KnowledgeState::Known);
    let queued = store.managed_queue(&a.id()).unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0]["commandId"].as_str().unwrap().len(), 64);
    // The learner answered the same word by themself a moment before, and its solution was shown.
    // Exact allowlist: neither unrelated Knowledge nor conversation, source,
    // personal Material, attempt identifiers or credentials can ride along.
    assert_eq!(
        queued[0],
        serde_json::json!({
            "assignment":"lesson","completed":true,"commandId":queued[0]["commandId"],
            "performance":{"key":key("meaning"),"total":1,"assessed":0,"fluent":0}
        })
    );
    assert!(store.managed_queue(&b.id()).unwrap().is_empty());
    drop(store);
    let mut store = ProfileStore::open(&dir.path().join("profile.sqlite")).unwrap();
    store.apply_managed(&a, &policy()).unwrap();
    assert_eq!(store.managed_queue(&a.id()).unwrap(), queued);
    store.acknowledge_managed(&b.id(), &queued).unwrap();
    assert_eq!(store.managed_queue(&a.id()).unwrap(), queued);
    store.acknowledge_managed(&a.id(), &queued).unwrap();
    store.managed_consent(&a.id(), true).unwrap();
    complete(&mut store, &item, "again");
    let attempt = store.managed_queue(&a.id()).unwrap()[0]["attempt"].clone();
    assert_eq!(attempt["assessed"], serde_json::Value::Null);
    assert_eq!(attempt["assisted"], true);
    // Two hours later nothing helps any more.
    let items = std::slice::from_ref(&item);
    let start = ReviewStart {
        command_id: "start-later".into(),
        session_id: ReviewSessionId("later".into()),
        mode: practice(items),
    };
    let session = store.review_start(&start, items, 7_400).unwrap().session;
    let reveal = ReviewCommand::Reveal {
        mutation: mutation(&session, "reveal-later"),
        encounter_id: session.encounter.as_ref().unwrap().id.clone(),
        drawn: Vec::new(),
    };
    let session = store.review_apply(&reveal, 7_401).unwrap().session;
    let later = ReviewCommand::Submit {
        mutation: mutation(&session, "submit-later"),
        response: response(&session, Some(AttemptQuality::Fluent)),
    };
    store.review_apply(&later, 7_500).unwrap();
    let queued = store.managed_queue(&a.id()).unwrap();
    let last = queued.last().unwrap();
    assert_eq!(last["attempt"]["assessed"], true);
    assert_eq!(
        last["performance"],
        serde_json::json!({"key":key("meaning"),"total":3,"assessed":1,"fluent":1})
    );
    store.managed_consent(&a.id(), false).unwrap();
    assert!(
        store.managed_queue(&a.id()).unwrap()[0]
            .get("attempt")
            .is_none()
    );
    let mut revoked = policy();
    revoked.assignments.clear();
    store.apply_managed(&a, &revoked).unwrap();
    assert!(store.managed_queue(&a.id()).unwrap().is_empty());
    store.disconnect_managed(&a.id()).unwrap();
    assert_eq!(store.managed_accounts().unwrap()[0].id, b.id());
    assert_eq!(chat::page(&mut store, &thread), messages);
    assert_eq!(chat::person_get(&mut store).name, "person");
    assert_eq!(
        store
            .review_practice_materials(&[PracticeItem {
                material_id: personal,
                source: None
            }])
            .unwrap()[0]
            .content
            .phrase,
        "personal-material"
    );
}

#[test]
fn a_lesson_is_listed_with_its_school_and_a_withdrawn_permission_empties_the_queue() {
    for withdrawn in ["completion", "performance"] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
        let school = connection("https://one.invalid");
        store.apply_managed(&school, &policy()).unwrap();
        let query = CollectionQuery {
            package_id: None,
            list: CollectionList::Material,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        let CollectionResult::Ready { page } = store.collection(&query).unwrap() else {
            panic!("the items of the learner")
        };
        let lessons = page.assignments.unwrap();
        let named: Vec<_> = lessons.iter().map(|one| (&*one.institution, &*one.title)).collect();
        assert_eq!(named, [("College", "One")]);

        let mut item = admission(&mut store, "lesson");
        item.source = None;
        item.subject = ReviewSubject::Material {
            material_id: lessons[0].material_id.clone(),
            material_revision: 1,
        };
        complete(&mut store, &item, "lesson");
        assert_eq!(store.managed_queue(&school.id()).unwrap().len(), 1);
        let mut less = policy();
        match withdrawn {
            "completion" => less.completion = false,
            _ => less.performance = false,
        }
        store.apply_managed(&school, &less).unwrap();
        assert!(store.managed_queue(&school.id()).unwrap().is_empty(), "{withdrawn}");
    }
}

#[test]
fn a_restore_keeps_the_schools_of_this_device_with_their_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let (early, late) = (connection("https://one.invalid"), connection("https://two.invalid"));
    store.apply_managed(&early, &policy()).unwrap();
    let backup = dir.path().join("backup");
    store.copy_to(&backup).unwrap();
    // After the backup one school changed its name and another one was added.
    let mut renamed = policy();
    renamed.institution = "University".into();
    store.apply_managed(&early, &renamed).unwrap();
    store.apply_managed(&late, &policy()).unwrap();
    store.managed_consent(&late.id(), true).unwrap();
    let current = dir.path().join("current");
    store.copy_to(&current).unwrap();
    let kept = |store: &ProfileStore| {
        let accounts = store.managed_accounts().unwrap();
        let accounts = accounts.into_iter().map(|account| {
            let token = store.managed_credentials(&account.id).unwrap().token;
            (account.issuer, account.institution, account.detail, token)
        });
        accounts.collect::<Vec<_>>()
    };
    let expected = kept(&store);
    assert_eq!(expected.len(), 2);
    store.replace_from(&backup, "1").unwrap();
    assert_eq!(kept(&store), expected);
    // The next exchange with the school makes its lessons again.
    store.apply_managed(&late, &policy()).unwrap();
    assert_eq!(store.managed_accounts().unwrap()[1].assignments.len(), 1);
    // Taking the restore back keeps them as well.
    store.replace_from(&current, "2").unwrap();
    assert_eq!(kept(&store), expected);
}

#[test]
fn denied_role_or_undeclared_package_cannot_replace_last_policy() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&dir.path().join("profile")).unwrap();
    let a = connection("https://one.invalid");
    store.apply_managed(&a, &policy()).unwrap();
    let mut denied = policy();
    denied.role = "staff".into();
    assert!(store.apply_managed(&a, &denied).is_err());
    denied.role = "learner".into();
    denied.required.clear();
    assert!(store.apply_managed(&a, &denied).is_err());
    assert_eq!(store.managed_accounts().unwrap()[0].assignments.len(), 1);
}
