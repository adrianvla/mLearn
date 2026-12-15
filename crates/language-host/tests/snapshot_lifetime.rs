//! A killed runtime never executes Rust destructors. Isolate TMPDIR so this
//! test examines only the snapshot owned by its own child.
#![cfg(unix)]
use mlearn_language_host::{Resource, ResourceKind};
use sha2::{Digest, Sha256};
use std::process::Command;

#[test]
fn abrupt_exit_releases_the_private_index_without_cleanup_scripts() {
    if let Some(path) = std::env::var_os("MLEARN_INDEX_FIXTURE") {
        let bytes = std::fs::read(&path).unwrap();
        let pinned = Resource::open(
            std::path::Path::new(&path),
            bytes.len(),
            &format!("{:x}", Sha256::digest(&bytes)),
            ResourceKind::KeyValueSqliteV1,
        )
        .unwrap();
        assert_eq!(pinned.get("key").unwrap(), Some(vec![42]));
        std::process::exit(37);
    }
    let dir = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir_in(dir.path()).unwrap();
    let path = dir.path().join("index");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE resource_entries(key TEXT PRIMARY KEY,value BLOB NOT NULL);
        INSERT INTO resource_entries VALUES('key',X'2a')",
    )
    .unwrap();
    drop(db);
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "abrupt_exit_releases_the_private_index_without_cleanup_scripts",
        ])
        .env("TMPDIR", scratch.path())
        .env("MLEARN_INDEX_FIXTURE", path)
        .status()
        .unwrap();
    assert_eq!(result.code(), Some(37));
    assert_eq!(scratch.path().read_dir().unwrap().count(), 0);
}
