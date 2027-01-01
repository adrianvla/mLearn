use mlearn_core::{
    AuthoredMedia, AuthoredMediaId, DocumentAppearance, DocumentBlock, DocumentResourceLocation,
    MaterialMediaKind, StorageCategory,
};
use mlearn_storage::ProfileStore;
use rusqlite::Connection;

#[test]
fn usage_accounts_for_each_live_page_once_and_separates_installed_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("profile");
    let mut store = ProfileStore::open(&path).unwrap();
    let media = AuthoredMedia {
        id: AuthoredMediaId("clip".into()),
        name: "clip.wav".into(),
        mime_type: "audio/wav".into(),
        kind: MaterialMediaKind::Audio,
        byte_length: 123,
    };
    store.register_authored_media(&media).unwrap();
    store.register_authored_media(&media).unwrap();
    let record = serde_json::from_value(serde_json::json!({"id": "book", "title": "Book",
        "documentPath": "/book.epub", "contentRevision": "1", "parserRevision": "1", "format": "epub",
        "packageId": "package", "packageVersion": "1", "position": null, "appearance": DocumentAppearance::default(),
        "progression": null, "totalBlocks": 1, "totalPages": 0, "fidelity": []}));
    let block = DocumentBlock {
        resource: "chapter".into(),
        id: "one".into(),
        kind: "paragraph".into(),
        text: "text".into(),
        readings: vec![],
        image: None,
        page: None,
        writing_mode: None,
    };
    let chapter = DocumentResourceLocation {
        source_id: "book".into(),
        resource_id: "chapter".into(),
        path: "/chapter.xhtml".into(),
        mime_type: "application/xhtml+xml".into(),
        byte_length: 300,
    };
    store
        .import_document(&record.unwrap(), &[block], &[], &[chapter])
        .unwrap();
    let db = Connection::open(&path).unwrap();
    let live: u64 = db
        .query_row(
            "SELECT (page_count-freelist_count)*page_size FROM pragma_page_count,
         pragma_freelist_count,pragma_page_size",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let usage = store.storage_usage(6_000_000_000).unwrap();
    assert_eq!(
        usage.iter().map(|row| row.bytes).sum::<u64>(),
        live + 6_000_000_000 + 123 + 300
    );
    let bytes = |tables: &str| -> u64 {
        let sql = format!(
            "SELECT sum(pgsize) FROM dbstat JOIN sqlite_schema s USING(name) WHERE {tables}"
        );
        db.query_row(&sql, [], |row| row.get(0)).unwrap()
    };
    let catalogs = bytes(
        "s.tbl_name IN ('ability','listed_items','listed_abilities',
         'collection_scopes','item_lists','collection_levels')",
    );
    // What Anki gave is one thing. How it is brought in is a setting.
    let learner = bytes(
        "s.tbl_name IN ('event','about','state','last','alias','here','answered','copied','result',
         'kept_meeting') OR (s.tbl_name LIKE 'anki%' AND s.tbl_name<>'anki_settings')",
    );
    let conversations = bytes(
        "s.tbl_name<>'conversation_traces'
         AND (s.tbl_name LIKE 'conversation%' OR s.tbl_name IN ('characters','room_scenes'))",
    );
    let category = |key| usage.iter().find(|row| row.category == key).unwrap();
    assert_eq!(category(StorageCategory::Catalogs).bytes, catalogs);
    assert_eq!(category(StorageCategory::Learner).bytes, learner);
    assert_eq!(
        category(StorageCategory::Conversations).bytes,
        conversations
    );
    assert!(!category(StorageCategory::Packages).over_budget);
    assert_eq!(
        category(StorageCategory::Learner).budget_bytes,
        None,
        "the history is never too long"
    );
}
