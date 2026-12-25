use super::*;
use crate::native_test_profile::NativeTestProfile;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
};

fn open(root: &Path) -> RuntimeExecutor {
    RuntimeExecutor::new(Runtime::open(root, CodePolicy::MobileBundled, None, vec![]).unwrap())
}

fn send(app: &RuntimeExecutor, request: Value) -> Value {
    serde_json::from_str(&app.execute(&request.to_string())).unwrap()
}

fn backup(app: &RuntimeExecutor, kind: &str, path: Option<&Path>) -> Value {
    let mut command = json!({"kind": kind});
    if kind != "status" {
        command["path"] = json!(path);
    }
    send(app, json!({"type": "backup", "command": command}))
}

fn save(app: &RuntimeExecutor, phrase: &str) {
    let content = json!({"packageId": "package", "targetId": null, "packageRevision": null, "sense": null,
        "phrase": phrase, "sound": "", "meaning": "meaning", "context": "", "notes": "", "examples": [],
        "source": null, "attachments": []});
    let saved = send(
        app,
        json!({"type": "create_material", "command": {"commandId": phrase, "content": content, "distinct": true}}),
    );
    assert_eq!(saved["type"], "material_written", "{saved}");
}

/// Every row of every table and every media file, except what belongs to this device alone.
fn contents(root: &Path) -> BTreeMap<String, String> {
    let mut all = rows(&root.join("profile.sqlite3"));
    let mut folders = vec!["authored".to_owned(), "documents".into(), "imports".into()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries {
            let entry = entry.unwrap();
            let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                all.insert(
                    path,
                    format!("{:x}", Sha256::digest(fs::read(entry.path()).unwrap())),
                );
            }
        }
    }
    all
}

fn rows(path: &Path) -> BTreeMap<String, String> {
    let db = rusqlite::Connection::open(path).unwrap();
    let tables: Vec<String> = db
        .prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT IN ('device_peers','plugins','profile_restores','here')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tables
        .into_iter()
        .map(|table| {
            let mut statement = db.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
            let width = statement.column_count();
            let mut rows: Vec<String> = statement
                .query_map([], |r| {
                    (0..width)
                        .map(|column| Ok(format!("{:?}", r.get_ref(column)?)))
                        .collect::<Result<_, _>>()
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            rows.sort();
            (
                table,
                format!("{} rows {:x}", rows.len(), Sha256::digest(rows.join("\n"))),
            )
        })
        .collect()
}

#[test]
fn a_backup_brings_back_every_row_and_file_and_the_restore_can_be_taken_back() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    let file = directory.path().join("mine.mlearnbackup");
    let app = open(&root);
    save(&app, "first");
    fs::create_dir_all(root.join("authored")).unwrap();
    fs::write(root.join("authored/media-a.png"), b"picture").unwrap();
    fs::create_dir_all(root.join("documents")).unwrap();
    fs::write(root.join("documents/book.epub"), b"book").unwrap();
    let before = contents(&root);
    let created = backup(&app, "create", Some(&file));
    assert_eq!(created["result"]["counts"]["items"], 1, "{created}");
    let checked = backup(&app, "check", Some(&file));
    assert_eq!(checked["result"]["kind"], "checked", "{checked}");
    assert_eq!(checked["result"]["counts"], created["result"]["counts"]);
    assert!(checked["result"]["createdAtMs"].is_number());
    assert_eq!(contents(&root), before, "a backup only reads the profile");

    // A new device: nothing there yet.
    let other = directory.path().join("other");
    let fresh = open(&other);
    let restored = backup(&fresh, "restore", Some(&file));
    assert_eq!(restored["result"]["kind"], "restored", "{restored}");
    assert_eq!(contents(&other), before);
    drop(fresh);
    let fresh = open(&other);
    assert_eq!(
        contents(&other),
        before,
        "the restored profile survives a restart"
    );
    drop(fresh);

    // The same device, after changes: the restore replaces them, and can be taken back.
    save(&app, "second");
    fs::remove_file(root.join("authored/media-a.png")).unwrap();
    let changed = rows(&root.join("profile.sqlite3"));
    assert_eq!(
        backup(&app, "restore", Some(&file))["result"]["counts"]["items"],
        1
    );
    assert_eq!(contents(&root), before);
    assert!(backup(&app, "status", None)["result"]["previousAtMs"].is_number());
    assert_eq!(
        backup(&app, "restore", None)["result"]["counts"]["items"],
        2
    );
    assert_eq!(rows(&root.join("profile.sqlite3")), changed);
}

#[test]
fn an_unreadable_profile_is_kept_and_a_backup_takes_its_place() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    let file = directory.path().join("mine.zip");
    let app = open(&root);
    save(&app, "first");
    let before = contents(&root);
    backup(&app, "create", Some(&file));
    drop(app);
    let database = root.join("profile.sqlite3");
    fs::write(&database, "not a database".repeat(1000)).unwrap();
    fs::write(root.join("profile.sqlite3-wal"), "pending").unwrap();
    assert!(Runtime::open(&root, CodePolicy::MobileBundled, None, vec![]).is_err());
    assert_eq!(Runtime::profile_problem(&root), ProfileProblem::Unreadable);

    let unreadable = fs::read(&database).unwrap();
    assert!(Runtime::replace_unreadable(&root, &database).is_err());
    assert_eq!(
        fs::read(&database).unwrap(),
        unreadable,
        "a refused backup changes nothing"
    );
    let kept = Runtime::replace_unreadable(&root, &file).unwrap();
    assert_eq!(fs::read(kept.join("profile.sqlite3")).unwrap(), unreadable);
    drop(open(&root));
    assert_eq!(contents(&root), before);
}

#[test]
fn a_profile_of_a_newer_version_is_refused_and_left_exactly_as_it_was() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    drop(open(&root));
    let database = root.join("profile.sqlite3");
    let db = rusqlite::Connection::open(&database).unwrap();
    db.pragma_update(None, "journal_mode", "DELETE").unwrap();
    let own: u32 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    db.pragma_update(None, "user_version", own + 1).unwrap();
    drop(db);
    let before = fs::read(&database).unwrap();
    assert!(Runtime::open(&root, CodePolicy::MobileBundled, None, vec![]).is_err());
    assert_eq!(Runtime::profile_problem(&root), ProfileProblem::Newer);
    assert_eq!(fs::read(&database).unwrap(), before);
}

#[test]
fn a_profile_of_an_earlier_version_is_not_opened_and_is_kept_beside_the_new_one() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    fs::create_dir_all(&root).unwrap();
    let database = root.join("profile.sqlite3");
    let db = rusqlite::Connection::open(&database).unwrap();
    db.execute_batch("CREATE TABLE claims(target_id TEXT, claim INTEGER); INSERT INTO claims VALUES('a',1); PRAGMA user_version=31;")
        .unwrap();
    drop(db);
    let before = fs::read(&database).unwrap();
    let refused = Runtime::open(&root, CodePolicy::MobileBundled, None, vec![]);
    assert!(refused.err().unwrap().contains("A new profile is needed"));
    assert_eq!(Runtime::profile_problem(&root), ProfileProblem::Older);
    assert_eq!(fs::read(&database).unwrap(), before);

    let kept = Runtime::set_profile_aside(&root).unwrap();
    drop(open(&root));
    assert_eq!(fs::read(kept.join("profile.sqlite3")).unwrap(), before);
}

#[test]
fn a_stray_file_in_a_staging_folder_does_not_keep_the_profile_closed() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    for folder in ["material-staging", "document-staging"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        fs::write(root.join(folder).join(".DS_Store"), "").unwrap();
    }
    open(&root);
}

/// The same backup with entries renamed, changed or left out.
fn rewritten(
    backup: &[u8],
    change: impl Fn(String, Vec<u8>) -> Option<(String, Vec<u8>)>,
) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(backup)).unwrap();
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if let Some((name, bytes)) = change(name, bytes) {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&bytes).unwrap();
        }
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn a_cut_short_damaged_foreign_or_newer_backup_changes_nothing() {
    let directory = NativeTestProfile::new();
    let root = directory.path().join("profile");
    let file = directory.path().join("mine.mlearnbackup");
    let app = open(&root);
    save(&app, "first");
    fs::create_dir_all(root.join("authored")).unwrap();
    fs::write(root.join("authored/media-a.png"), vec![7; 100_000]).unwrap();
    backup(&app, "create", Some(&file));
    save(&app, "second");
    let before = contents(&root);
    let whole = fs::read(&file).unwrap();

    let edited = |backup: &[u8], from: &str, to: &str| {
        rewritten(backup, |name, bytes| {
            let bytes = if name == "mlearn-backup.json" {
                String::from_utf8(bytes)
                    .unwrap()
                    .replace(from, to)
                    .into_bytes()
            } else {
                bytes
            };
            Some((name.replace(from, to), bytes))
        })
    };
    let mut flipped = whole.clone();
    let picture = whole.windows(64).position(|part| part == [7; 64]).unwrap();
    flipped[picture + 10] ^= 1;
    let digests = std::cell::RefCell::new((String::new(), String::new()));
    let newer_profile = rewritten(&whole, |name, mut bytes| {
        if name == "profile.sqlite3" {
            let old = format!("{:x}", Sha256::digest(&bytes));
            // Bytes 60..64 of a database file hold its schema number.
            bytes[60..64].copy_from_slice(&9999_u32.to_be_bytes());
            *digests.borrow_mut() = (old, format!("{:x}", Sha256::digest(&bytes)));
        }
        Some((name, bytes))
    });
    let (old, new) = digests.into_inner();
    let newer_profile = edited(&newer_profile, &old, &new);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "cut short",
            whole[..whole.len() / 2].to_vec(),
            "backup_damaged",
        ),
        (
            "last byte missing",
            whole[..whole.len() - 1].to_vec(),
            "backup_damaged",
        ),
        ("empty", vec![], "backup_damaged"),
        ("one bit changed", flipped, "backup_damaged"),
        (
            "a media file missing",
            rewritten(&whole, |name, bytes| {
                (!name.starts_with("authored/")).then_some((name, bytes))
            }),
            "backup_damaged",
        ),
        (
            "a path outside the profile",
            edited(&whole, "authored/media-a.png", "authored/../../escaped"),
            "backup_damaged",
        ),
        (
            "another program's zip",
            edited(&whole, "\"mlearn-backup\"", "\"other\""),
            "backup_unsupported",
        ),
        (
            "a newer backup format",
            edited(&whole, "\"version\":1", "\"version\":2"),
            "backup_newer",
        ),
        (
            "a profile of a newer version",
            newer_profile,
            "backup_newer",
        ),
    ];
    for (case, bytes, code) in cases {
        let path = directory.path().join("bad.mlearnbackup");
        fs::write(&path, bytes).unwrap();
        for command in ["check", "restore"] {
            let answer = backup(&app, command, Some(&path));
            assert_eq!(answer["code"], code, "{command} {case}: {answer}");
        }
        assert_eq!(contents(&root), before, "{case} changed the profile");
        assert!(backup(&app, "status", None)["result"]["previousAtMs"].is_null());
    }
    assert!(!directory.path().join("escaped").exists());
}
