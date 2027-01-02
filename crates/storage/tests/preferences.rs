#[path = "support/links.rs"]
mod links;
use mlearn_core::{PackageInstallCommand, PackageSummary, Response, ThemeDocument};
use mlearn_storage::{ProfileStore, StorageError};

#[test]
fn writes_survive_restart_and_same_command_has_one_effect() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let mut theme = ThemeDocument::default();
    theme.name = "My own theme".into();
    theme
        .extensions
        .insert("test::future".into(), serde_json::json!({"x": [1, 2]}));
    {
        let mut store = ProfileStore::open(&path).unwrap();
        assert_eq!(store.save_theme(&theme, 0, "command-a").unwrap(), 1);
        assert_eq!(store.save_theme(&theme, 0, "command-a").unwrap(), 1);
        assert_eq!(store.preferences().unwrap(), (1, theme.clone()));
        assert!(matches!(
            store.save_theme(&theme, 0, "command-b"),
            Err(StorageError::Conflict)
        ));
    }
    assert_eq!(
        ProfileStore::open(&path).unwrap().preferences().unwrap(),
        (1, theme)
    );
}

#[test]
fn invalid_writes_do_not_mutate_profile_and_corruption_is_not_reset() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let mut store = ProfileStore::open(&path).unwrap();
    let original = store.preferences().unwrap();
    let mut bad = original.1.clone();
    bad.colors.text = "not a color".into();
    assert!(store.save_theme(&bad, 0, "bad").is_err());
    assert_eq!(store.preferences().unwrap(), original);
    drop(store);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("UPDATE preferences SET theme='broken'", [])
        .unwrap();
    drop(db);
    assert!(ProfileStore::open(&path).is_err());
}

#[test]
fn command_id_cannot_be_reused_for_another_change() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(&directory.path().join("profile.sqlite3")).unwrap();
    let mut theme = ThemeDocument::default();
    store.save_theme(&theme, 0, "same-id").unwrap();
    theme.name = "Different".into();
    assert!(store.save_theme(&theme, 0, "same-id").is_err());
}

#[test]
fn inline_scale_is_durable_idempotent_and_changes_no_learner_or_theme_tables() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let mut store = ProfileStore::open(&path).unwrap();
    store
        .save_theme(&ThemeDocument::default(), 0, "theme")
        .unwrap();
    links::say(
        &mut store,
        "known",
        links::link("word", "meaning"),
        Some(true),
    );
    // Include every existing domain table, including review sessions, schedules,
    // evidence, progress and exclusions, rather than a selected list of owners.
    fn domain_rows(path: &std::path::Path) -> Vec<(String, Vec<String>)> {
        let db = rusqlite::Connection::open(path).unwrap();
        let tables = db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT IN ('view_preferences','view_preference_receipts','sqlite_sequence') ORDER BY name")
            .unwrap().query_map([], |row| row.get::<_,String>(0)).unwrap()
            .collect::<Result<Vec<_>,_>>().unwrap();
        tables
            .into_iter()
            .map(|name| {
                let mut statement = db
                    .prepare(&format!("SELECT * FROM \"{}\"", name.replace('"', "\"\"")))
                    .unwrap();
                let columns = statement.column_count();
                let mut values = statement
                    .query_map([], |row| {
                        Ok((0..columns)
                            .map(|column| format!("{:?}", row.get_ref(column).unwrap()))
                            .collect::<Vec<_>>()
                            .join("|"))
                    })
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                values.sort();
                (name, values)
            })
            .collect()
    }
    let before = domain_rows(&path);
    assert_eq!(store.view_preferences().unwrap().inline_level_scale, None);
    assert_eq!(
        store
            .save_inline_level_scale(Some("org.example:course-a"), 0, "scale-a")
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .save_inline_level_scale(Some("org.example:course-a"), 0, "scale-a")
            .unwrap(),
        1
    );
    assert!(
        store
            .save_inline_level_scale(Some("org.example:course-b"), 0, "scale-a")
            .is_err()
    );
    assert!(matches!(
        store.save_inline_level_scale(None, 0, "stale"),
        Err(StorageError::Conflict)
    ));
    assert!(
        store
            .save_inline_level_scale(Some("not namespaced"), 1, "invalid")
            .is_err()
    );
    assert_eq!(
        store
            .save_inline_level_scale(Some("org.example:course-b"), 1, "scale-b")
            .unwrap(),
        2
    );
    assert_eq!(domain_rows(&path), before);
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(
        store.view_preferences().unwrap(),
        mlearn_core::ViewPreferences {
            revision: 2,
            inline_level_scale: Some("org.example:course-b".into()),
            inline_level_scale_chosen: true,
            star_collapse: mlearn_core::StarCollapse::Auto,
            learning_language: None,
            page_rail: true,
            interface_language: None,
            marks: mlearn_core::Environment::every()
                .filter_map(mlearn_core::Environment::marks)
                .collect(),
        }
    );
    assert_eq!(
        store
            .save_inline_level_scale(None, 2, "hide-stars")
            .unwrap(),
        3
    );
    assert_eq!(domain_rows(&path), before);
    for (expected, mode, command) in [
        (3, mlearn_core::StarCollapse::Always, "compact"),
        (4, mlearn_core::StarCollapse::Never, "expanded"),
        (5, mlearn_core::StarCollapse::Auto, "automatic"),
    ] {
        assert_eq!(
            store.save_star_collapse(mode, expected, command).unwrap(),
            expected + 1
        );
        assert_eq!(
            store.save_star_collapse(mode, expected, command).unwrap(),
            expected + 1
        );
        assert!(
            store
                .save_inline_level_scale(None, expected, command)
                .is_err()
        );
        assert_eq!(store.view_preferences().unwrap().star_collapse, mode);
        assert_eq!(domain_rows(&path), before);
    }
}

#[test]
fn unchosen_level_marks_follow_the_language_and_no_marks_is_an_explicit_choice() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let mut store = ProfileStore::open(&path).unwrap();
    let fresh = store.view_preferences().unwrap();
    assert_eq!(
        (fresh.inline_level_scale, fresh.inline_level_scale_chosen),
        (None, false)
    );
    assert_eq!(
        store.save_inline_level_scale(None, 0, "no-marks").unwrap(),
        1
    );
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    let off = store.view_preferences().unwrap();
    assert_eq!(
        (off.inline_level_scale, off.inline_level_scale_chosen),
        (None, true)
    );
    assert_eq!(
        store
            .reset_inline_level_scale(1, "language-default")
            .unwrap(),
        2
    );
    assert_eq!(
        store
            .reset_inline_level_scale(1, "language-default")
            .unwrap(),
        2
    );
    let reset = store.view_preferences().unwrap();
    assert_eq!(
        (reset.inline_level_scale, reset.inline_level_scale_chosen),
        (None, false)
    );
    assert!(matches!(
        store.reset_inline_level_scale(1, "stale-default"),
        Err(StorageError::Conflict)
    ));
}

#[test]
fn install_receipt_commit_preserves_accepted_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profile.sqlite3");
    let mut store = ProfileStore::open(&path).unwrap();
    let theme = ThemeDocument {
        name: "Retained theme".into(),
        ..Default::default()
    };
    store.save_theme(&theme, 0, "before-migration").unwrap();
    store
        .activate_package("example.hello", r#"{"id":"example.hello","version":"one"}"#)
        .unwrap();
    drop(store);
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(store.preferences().unwrap(), (1, theme));
    assert_eq!(
        store.package_manifests().unwrap()[0].1,
        r#"{"id":"example.hello","version":"one"}"#
    );
    let command = PackageInstallCommand {
        package_id: "example.hello".into(),
        command_id: "durable-install".into(),
    };
    let package = PackageSummary {
        id: command.package_id.clone(),
        display_name: None,
        writing: None,
        version: "two".into(),
        capabilities: vec!["example::hello".into()],
    };
    let manifest = r#"{"id":"example.hello","version":"two"}"#;
    store
        .activate_package_command(&command, manifest, package)
        .unwrap();
    // A duplicate receipt failure must roll back the associated activation.
    let replacement = PackageSummary {
        id: command.package_id.clone(),
        display_name: None,
        writing: None,
        version: "three".into(),
        capabilities: vec!["example::hello".into()],
    };
    assert!(
        store
            .activate_package_command(
                &command,
                r#"{"id":"example.hello","version":"three"}"#,
                replacement
            )
            .is_err()
    );
    assert_eq!(store.package_manifests().unwrap()[0].1, manifest);
    drop(store);
    let store = ProfileStore::open(&path).unwrap();
    assert_eq!(store.package_manifests().unwrap()[0].1, manifest);
    match store.install_receipt(&command).unwrap().unwrap() {
        Response::Installed { package } => assert_eq!(package.version, "two"),
        other => panic!("Wrong durable outcome: {other:?}"),
    }
    assert!(
        store
            .install_receipt(&PackageInstallCommand {
                package_id: "different.package".into(),
                ..command
            })
            .is_err()
    );
}
