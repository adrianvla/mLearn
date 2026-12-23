use mlearn_core::*;
use mlearn_storage::{ExchangeRecord, ExchangeText, KnowledgeImport, KnowledgeImportKind, KnowledgeImportOutcome, ProfileStore};

fn create(command: &str) -> MaterialCreate {
    MaterialCreate {
        command_id: command.into(),
        distinct: false,
        media_imports: vec![],
        content: MaterialContent {
            package_id: "package".into(),
            target_id: None,
            package_revision: None,
            sense: None,
            phrase: "phrase".into(),
            reading: "".into(),
            meaning: "".into(),
            context: "".into(),
            notes: "".into(),
            examples: vec![],
            source: None,
            attachments: vec![],
        },
    }
}

#[test]
fn sequential_migrations_preserve_existing_state_and_reject_newer_versions() {
    // Given each supported historical schema with persisted settings.
    for version in 0..=3 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p");
        if version > 0 {
            let mut store = ProfileStore::open(&path).unwrap();
            let theme = ThemeDocument {
                name: "retained".into(),
                ..Default::default()
            };
            store.save_theme(&theme, 0, "settings").unwrap();
            drop(store);
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch("DROP TABLE material_assets; DROP TABLE materials; DROP TABLE authored_media; DROP TABLE capture_exclusions; DROP TABLE material_receipts; DROP TABLE view_preference_receipts; DROP TABLE view_preferences;").unwrap();
            if version < 3 {
                db.execute_batch("DROP TABLE install_receipts;").unwrap();
            }
            if version < 2 {
                db.execute_batch("DROP TABLE cues; DROP TABLE sources; DROP TABLE knowledge_revision; DROP TABLE claims; DROP TABLE claim_receipts;").unwrap();
            }
            db.pragma_update(None, "user_version", version).unwrap();
        }
        // When opened by the current owner.
        let mut store = ProfileStore::open(&path).unwrap();
        store.create_material(&create("new")).unwrap();
        // Then the current schema is durable and historical settings remain intact.
        if version > 0 {
            assert_eq!(store.preferences().unwrap().1.name, "retained");
        }
        drop(store);
        let db = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            31
        );
        db.pragma_update(None, "user_version", 32).unwrap();
        drop(db);
        assert!(ProfileStore::open(&path).is_err());
    }
}

#[test]
fn shipped_exchange_profile_keeps_material_history_when_word_knowledge_is_added() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let origin = "anki:note:shipped";
    let review = ImportedReview { answered_at_ms: 1000, rating: 3, interval_days: 2, duration_ms: 750 };
    let mut store = ProfileStore::open(&path).unwrap();
    let (_, material, _) = store.import_exchange_record(&ExchangeRecord {
        origin: origin.into(),
        format: ExchangeFormat::Anki,
        material_id: None,
        content: create("shipped").content,
        text: ExchangeText::default(),
        media_imports: vec![],
        payload: serde_json::json!({ "unmapped": { "Hint": "kept" } }),
        peer_modified: None,
        linked: vec![],
        reviews: vec![(origin.into(), "anki:revlog:1000".into(), review.clone())],
        membership: None,
        now_ms: 2000,
    }, &[]).unwrap();
    drop(store);

    // The exact bc1df491 DDL is still the only producer of the v25 tables.
    // Remove only the new step's objects to leave that schema and its real rows.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE knowledge_import_targets;
         DROP TABLE knowledge_imports;
         PRAGMA user_version=25;",
    ).unwrap();
    drop(db);

    let mut upgraded = ProfileStore::open(&path).unwrap();
    let key = KnowledgeKey { package_id: "package".into(), target_id: "target".into(), capability: "meaning".into() };
    let imported = KnowledgeImport {
        origin: "mlearn-v2:word:en:shipped".into(),
        format: ExchangeFormat::MlearnV2,
        language: "en".into(),
        package_id: key.package_id.clone(),
        word: Some("word".into()),
        kind: KnowledgeImportKind::Assertion,
        status: Some(ImportedKnowledgeStatus::Known),
        at_ms: Some(1000),
        seen: None,
        capability: key.capability.clone(),
        targets: vec![key.target_id.clone()],
        payload: serde_json::json!({ "claim": "known" }),
    };
    assert_eq!(upgraded.import_knowledge(&imported, 3000).unwrap(), KnowledgeImportOutcome::Created);
    drop(upgraded);

    let reopened = ProfileStore::open(&path).unwrap();
    let old = &reopened.material_origins(&material).unwrap()[0];
    assert_eq!(old.origin_id, origin);
    assert_eq!(old.reviews, [review]);
    assert_eq!(old.unmapped, ["Hint"]);
    let current = &reopened.knowledge(&[key]).unwrap()[0];
    assert_eq!((current.claim, current.assessed, current.imported.as_ref().map(|basis| basis.format)),
        (Some(true), None, Some(ExchangeFormat::MlearnV2)));
}
