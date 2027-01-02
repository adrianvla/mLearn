use mlearn_language_host::CodePolicy;
use mlearn_runtime::Runtime;

#[test]
fn runtime_round_trip_is_rust_owned_and_survives_restart() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = Runtime::open(
        directory.path(),
        CodePolicy::DesktopDownloaded,
        None,
        vec![],
    )
    .unwrap();
    let response: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"snapshot"}"#)).unwrap();
    assert_eq!(response["snapshot"]["codePolicy"], "desktop-downloaded");
    let mut document = response["snapshot"]["theme"].clone();
    document["name"] = "Persisted custom theme".into();
    let command = serde_json::json!({"type":"save_theme","document":document,"expectedRevision":0,"commandId":"once"}).to_string();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&runtime.execute(&command)).unwrap()["revision"],
        1
    );
    drop(runtime);
    let mut runtime = Runtime::open(
        directory.path(),
        CodePolicy::DesktopDownloaded,
        None,
        vec![],
    )
    .unwrap();
    let response: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"snapshot"}"#)).unwrap();
    assert_eq!(
        response["snapshot"]["theme"]["name"],
        "Persisted custom theme"
    );
    assert_eq!(
        response["snapshot"]["installedPackages"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn mobile_does_not_attempt_executable_downloads() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime =
        Runtime::open(directory.path(), CodePolicy::MobileBundled, None, vec![]).unwrap();
    let reply: serde_json::Value = serde_json::from_str(&runtime.execute(
        r#"{"type":"install_package","command":{"packageId":"anything","commandId":"install"}}"#,
    ))
    .unwrap();
    assert_eq!(reply["type"], "error");
    assert_eq!(reply["failure"]["kind"], "bug");
}

#[test]
fn malformed_requests_have_explicit_errors() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime =
        Runtime::open(directory.path(), CodePolicy::MobileBundled, None, vec![]).unwrap();
    let reply: serde_json::Value = serde_json::from_str(&runtime.execute("not-json")).unwrap();
    assert_eq!(reply["failure"]["kind"], "declined");
}

#[test]
fn inline_scale_command_is_cosmetic_and_survives_runtime_restart() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime =
        Runtime::open(directory.path(), CodePolicy::MobileBundled, None, vec![]).unwrap();
    let before: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"snapshot"}"#)).unwrap();
    let command = r#"{"type":"save_inline_level_scale","scaleId":"org.example:university","expectedRevision":0,"commandId":"cosmetic-only"}"#;
    for _ in 0..2 {
        let reply: serde_json::Value = serde_json::from_str(&runtime.execute(command)).unwrap();
        assert_eq!(reply, serde_json::json!({"type":"saved","revision":1}));
    }
    let collapse = r#"{"type":"save_star_collapse","collapse":"always","expectedRevision":1,"commandId":"compact-only"}"#;
    for _ in 0..2 {
        let reply: serde_json::Value = serde_json::from_str(&runtime.execute(collapse)).unwrap();
        assert_eq!(reply, serde_json::json!({"type":"saved","revision":2}));
    }
    let invalid: serde_json::Value = serde_json::from_str(&runtime.execute(
        r#"{"type":"save_star_collapse","collapse":"unknown","expectedRevision":2,"commandId":"invalid"}"#
    )).unwrap();
    assert_eq!(invalid["failure"]["kind"], "declined");
    let contradictory: serde_json::Value = serde_json::from_str(&runtime.execute(
        r#"{"type":"save_inline_level_scale","scaleId":"org.example:university","languageDefault":true,"expectedRevision":2,"commandId":"contradictory"}"#
    )).unwrap();
    assert_eq!(contradictory["failure"]["kind"], "declined");
    drop(runtime);
    let mut runtime =
        Runtime::open(directory.path(), CodePolicy::MobileBundled, None, vec![]).unwrap();
    let mut after: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"snapshot"}"#)).unwrap();
    assert_eq!(
        after["snapshot"]["viewPreferences"],
        serde_json::json!({"revision":2,"inlineLevelScale":"org.example:university","inlineLevelScaleChosen":true,"starCollapse":"always","learningLanguage":null,"interfaceLanguage":null,"pageRail":true,
            // Every place where words are drawn, and no other.
            "marks":[
                {"environment":"reader","level":false,"reading":true,"choices":["level","reading"]},
                {"environment":"watch","level":true,"reading":true,"choices":["level","reading"]},
                {"environment":"messenger","level":false,"reading":true,"choices":["level","reading"]},
                {"environment":"knowledge","level":false,"reading":true,"choices":["level"]}
            ]})
    );
    after["snapshot"]["viewPreferences"] = before["snapshot"]["viewPreferences"].clone();
    assert_eq!(after, before);
}

#[test]
fn damaged_package_does_not_block_settings_recents_or_other_installed_code() {
    // Given two real packages and durable preferences/source state.
    let directory = tempfile::tempdir().unwrap();
    let fixture =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<mlearn_runtime::catalog::Manifest> =
        serde_json::from_slice(&std::fs::read(fixture.join("bundle.json")).unwrap()).unwrap();
    let blobs = directory.path().join("plugin-blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    let mut store =
        mlearn_storage::ProfileStore::open(&directory.path().join("profile.sqlite3")).unwrap();
    for manifest in manifests
        .iter()
        .filter(|m| m.id == "example.hello" || m.id == "org.mlearn.english")
    {
        for artifact in std::iter::once(&manifest.code).chain(manifest.assets.values()) {
            std::fs::copy(fixture.join(&artifact.path), blobs.join(&artifact.sha256)).unwrap();
        }
        store
            .activate_package(&manifest.id, &serde_json::to_string(manifest).unwrap())
            .unwrap();
    }
    let theme = mlearn_core::ThemeDocument {
        name: "Retained appearance".into(),
        ..Default::default()
    };
    store
        .save_theme(&theme, 0, "appearance-before-damage")
        .unwrap();
    let source = mlearn_core::SourceRecord {
        id: "retained-source".into(),
        title: "Retained source".into(),
        media_path: directory
            .path()
            .join("source.mp4")
            .to_string_lossy()
            .into_owned(),
        media_revision: "retained-media".into(),
        subtitle_path: None,
        subtitle_revision: None,
        package_id: "org.mlearn.english".into(),
        package_version: "0.1.0-wn30-batch1".into(),
        position_ms: 12_345,
        duration_ms: 30_000,
        subtitle_offset_ms: 0,
        subtitle_offset_revision: 0,
        playback_rate: 1.0,
        inspection_trigger: Default::default(),
        subtitle_limitations: Vec::new(),
        audio_track: None,
    };
    store.save_source(&source).unwrap();
    let stored_before = store.package_manifests().unwrap();
    drop(store);
    let damaged = manifests
        .iter()
        .find(|m| m.id == "org.mlearn.english")
        .unwrap();
    std::fs::remove_file(blobs.join(&damaged.code.sha256)).unwrap();

    // When the application restores a profile with one missing package artifact.
    let mut runtime = Runtime::open(
        directory.path(),
        CodePolicy::DesktopDownloaded,
        None,
        vec![],
    )
    .unwrap();

    // Then unrelated features work and the unavailable package remains recoverable.
    let snapshot: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"snapshot"}"#)).unwrap();
    assert_eq!(snapshot["snapshot"]["theme"]["name"], "Retained appearance");
    assert_eq!(
        snapshot["snapshot"]["installedPackages"][0]["id"],
        "example.hello"
    );
    assert_eq!(
        snapshot["snapshot"]["packageIssues"][0]["packageId"],
        damaged.id
    );
    assert_eq!(
        snapshot["snapshot"]["packageIssues"][0]["failure"]["kind"],
        "bug"
    );
    let recents: serde_json::Value =
        serde_json::from_str(&runtime.execute(r#"{"type":"recent_sources"}"#)).unwrap();
    assert_eq!(recents["sources"][0]["positionMs"], 12_345);
    let hello: serde_json::Value = serde_json::from_str(&runtime.execute(
        r#"{"type":"invoke_plugin","packageId":"example.hello","capability":"example::hello","input":{"name":"kept"}}"#,
    )).unwrap();
    assert_eq!(hello["output"]["message"], "Hello, kept!");
    let store =
        mlearn_storage::ProfileStore::open(&directory.path().join("profile.sqlite3")).unwrap();
    assert_eq!(store.package_manifests().unwrap(), stored_before);
}

/// Puts a real package into a profile that is closed, as an installation before the next start does.
fn install(profile: &std::path::Path, id: &str) {
    let fixture =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<mlearn_runtime::catalog::Manifest> =
        serde_json::from_slice(&std::fs::read(fixture.join("bundle.json")).unwrap()).unwrap();
    let manifest = manifests.iter().find(|m| m.id == id).unwrap();
    let blobs = profile.join("plugin-blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    for artifact in std::iter::once(&manifest.code).chain(manifest.assets.values()) {
        std::fs::copy(fixture.join(&artifact.path), blobs.join(&artifact.sha256)).unwrap();
    }
    mlearn_storage::ProfileStore::open(&profile.join("profile.sqlite3"))
        .unwrap()
        .activate_package(id, &serde_json::to_string(manifest).unwrap())
        .unwrap();
}

#[test]
fn what_is_drawn_around_words_follows_the_place_and_then_the_learner() {
    let directory = tempfile::tempdir().unwrap();
    let open = || {
        let path = directory.path();
        Runtime::open(path, CodePolicy::DesktopDownloaded, None, vec![]).unwrap()
    };
    let ask = |runtime: &mut Runtime, request: serde_json::Value| -> serde_json::Value {
        serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
    };
    let marks = |view: &serde_json::Value, environment: &str| {
        let all = view["marks"].as_array().unwrap();
        let one = all.iter().find(|one| one["environment"] == environment);
        let one = one.unwrap();
        (one["level"] == true, one["reading"] == true)
    };
    let mut runtime = open();
    let new = ask(&mut runtime, serde_json::json!({"type":"snapshot"}));
    let new = &new["snapshot"]["viewPreferences"];
    assert_eq!(marks(new, "watch"), (true, true));
    assert_eq!(marks(new, "reader"), (false, true));
    for (environment, mark, shown) in [
        ("reader", "level", true),
        ("reader", "reading", false),
        ("watch", "level", false),
        ("watch", "level", true),
    ] {
        let choice = serde_json::json!({"type":"show_word_mark","environment":environment,"mark":mark,"shown":shown});
        assert_eq!(ask(&mut runtime, choice)["type"], "view_preferences");
    }
    for (environment, mark) in [("review", "level"), ("knowledge", "reading")] {
        let none = serde_json::json!({"type":"show_word_mark","environment":environment,"mark":mark,"shown":true});
        assert_eq!(ask(&mut runtime, none)["failure"]["kind"], "declined");
    }
    drop(runtime);
    let kept = ask(&mut open(), serde_json::json!({"type":"snapshot"}));
    let kept = &kept["snapshot"]["viewPreferences"];
    assert_eq!(marks(kept, "reader"), (true, false));
    assert_eq!(marks(kept, "watch"), (true, true));
    assert_eq!(
        marks(kept, "messenger"),
        (false, true),
        "nobody chose there"
    );
}

#[test]
fn the_languages_and_the_page_rail_stay_as_chosen() {
    const FIRST: &str = "org.mlearn.japanese";
    const SECOND: &str = "org.mlearn.english";
    let directory = tempfile::tempdir().unwrap();
    let open = || {
        Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            None,
            vec![],
        )
        .unwrap()
    };
    let ask = |runtime: &mut Runtime, request: serde_json::Value| -> serde_json::Value {
        serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
    };
    let view = |runtime: &mut Runtime| {
        ask(runtime, serde_json::json!({"type":"snapshot"}))["snapshot"]["viewPreferences"].clone()
    };
    let new = view(&mut open());
    assert_eq!(new["learningLanguage"], serde_json::Value::Null);
    assert_eq!(new["pageRail"], true);
    assert_eq!(new["interfaceLanguage"], serde_json::Value::Null);

    // The first language is the one that is learned, also after one is installed that sorts before it.
    install(directory.path(), FIRST);
    assert_eq!(view(&mut open())["learningLanguage"], FIRST);
    install(directory.path(), SECOND);
    let mut runtime = open();
    assert_eq!(view(&mut runtime)["learningLanguage"], FIRST);

    let chosen = ask(
        &mut runtime,
        serde_json::json!({"type":"choose_learning_language","packageId":SECOND}),
    );
    assert_eq!(chosen["type"], "view_preferences");
    assert_eq!(chosen["preferences"]["learningLanguage"], SECOND);
    let closed = ask(
        &mut runtime,
        serde_json::json!({"type":"show_page_rail","shown":false}),
    );
    assert_eq!(closed["preferences"]["pageRail"], false);
    let speaks = |runtime: &mut Runtime, language: serde_json::Value| {
        let request = serde_json::json!({"type":"choose_interface_language","language":language});
        ask(runtime, request)["preferences"]["interfaceLanguage"].clone()
    };
    assert_eq!(speaks(&mut runtime, "ru".into()), "ru");
    assert_eq!(
        speaks(&mut runtime, serde_json::Value::Null),
        serde_json::Value::Null
    );
    assert_eq!(
        speaks(&mut runtime, "../de".into()),
        serde_json::Value::Null,
        "refused"
    );
    assert_eq!(speaks(&mut runtime, "de".into()), "de");
    let unknown = ask(
        &mut runtime,
        serde_json::json!({"type":"choose_learning_language","packageId":"org.mlearn.none"}),
    );
    assert_eq!(unknown["failure"]["kind"], "missing");
    let kept = view(&mut runtime);
    assert_eq!(kept["learningLanguage"], SECOND);
    assert_eq!(kept["pageRail"], false);
    assert_eq!(kept["interfaceLanguage"], "de");
    drop(runtime);
    let mut runtime = open();
    assert_eq!(view(&mut runtime), kept);

    // A language that is gone stays the chosen one until the learner takes another.
    let removed = ask(
        &mut runtime,
        serde_json::json!({"type":"remove_package","packageId":SECOND}),
    );
    assert_eq!(removed["type"], "package_removed");
    drop(runtime);
    assert_eq!(view(&mut open())["learningLanguage"], SECOND);
}
