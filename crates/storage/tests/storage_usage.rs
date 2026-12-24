use mlearn_core::{AuthoredMedia, AuthoredMediaId, MaterialMediaKind, StorageCategory};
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
        live + 6_000_000_000 + 123
    );
    let catalogs: u64 = db
        .query_row(
            "SELECT sum(pgsize) FROM dbstat JOIN sqlite_schema s USING(name)
         WHERE s.tbl_name IN ('ability','collection_targets','collection_capabilities',
         'collection_scopes','collection_catalogs','collection_levels')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let category = |key| usage.iter().find(|row| row.category == key).unwrap();
    assert_eq!(category(StorageCategory::Catalogs).bytes, catalogs);
    assert!(!category(StorageCategory::Packages).over_budget);
    assert_eq!(
        category(StorageCategory::Learner).budget_bytes,
        None,
        "the history is never too long"
    );
}
