use crate::{
    BundledPackage, Runtime, RuntimeExecutor, anki_connect::Peer, catalog::Manifest,
    native_test_profile::NativeTestProfile,
};
use anki_collections::serve;
use base64::Engine;
use mlearn_core::{
    AnkiPeer, AnkiSettings, AuthoredMedia, AuthoredMediaId, MaterialCreate, MaterialMediaKind,
    Reach,
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::PreparedAuthoredMedia;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
};

#[path = "../tests/support/anki_collections.rs"]
#[allow(dead_code)]
mod anki_collections;

const ENGLISH: &str = "org.mlearn.english";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nriver";
const WAV: &[u8] = b"RIFF\0\0\0\0WAVEriver";
const OGG: &[u8] = b"OggSriver";
/// The number Anki gives the first note that is sent to it.
const NOTE: i64 = 1_800_000_000_000;

fn settings(endpoint: String) -> AnkiSettings {
    AnkiSettings {
        revision: 1,
        endpoint,
        deck: "Vocabulary".into(),
        note_type: "Basic".into(),
    }
}

/// A running Anki with an empty deck and the usual note type.
fn empty() -> Value {
    json!({"notes": [], "cards": [], "media": {}, "decks": [{"id": 1, "name": "Default"}, {"id": 2, "name": "Vocabulary"}],
        "kinds": [{"id": 3, "name": "Basic", "fields": ["Front", "Back"], "cards": [["Card 1", "{{Front}}", "{{Back}}"]]}]})
}

#[test]
fn a_connected_peer_reports_decks_note_types_and_the_number_of_a_new_note() {
    let (address, live) = serve(empty());
    let peer = Peer::new(&settings(address), false).unwrap();
    assert_eq!(
        peer.status().unwrap(),
        AnkiPeer::Connected {
            decks: vec!["Default".into(), "Vocabulary".into()],
            note_types: vec!["Basic".into()]
        }
    );
    let fields = [("Front".to_owned(), "walk".to_owned())].into();
    assert_eq!(peer.add(&settings(String::new()), fields).unwrap(), NOTE);
    let added = live.lock().unwrap()["added"][0].clone();
    assert_eq!(
        (&added["deckName"], &added["fields"]["Front"]),
        (&json!("Vocabulary"), &json!("walk"))
    );
}

#[test]
fn a_card_in_a_filtered_deck_keeps_its_home() {
    let made = anki_collections::one("sides");
    let (address, _) = serve(made.live());
    let peer = Peer::new(&settings(address), false).unwrap();
    let mut pulling = peer.pull().unwrap();
    let mut at = 0;
    while at < pulling.total() {
        at = pulling.next(at).unwrap();
    }
    let cards = pulling.source.notes.iter().flat_map(|note| &note.cards);
    let homes: std::collections::BTreeSet<_> = cards
        .map(|card| pulling.source.decks[&card.deck].clone())
        .collect();
    assert_eq!(homes, ["Words".to_owned()].into());
}

#[test]
fn a_missing_peer_or_a_phone_loopback_address_is_unavailable_not_an_error_state() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let peer = Peer::new(&settings(address.clone()), false).unwrap();
    assert_eq!(peer.status().unwrap_err().why(), Reach::Silent);
    assert_eq!(
        Peer::new(&settings(address), true)
            .err()
            .map(|e| e.why()),
        Some(Reach::ThisDevice)
    );
    assert_eq!(
        Peer::new(&settings(String::new()), false)
            .err()
            .map(|e| e.why()),
        Some(Reach::NoAddress)
    );
}

/// The one linked note as Anki has it now.
fn tell(live: &Mutex<Value>, modified: i64, tag: &str, front: &str, back: &str) {
    let mut live = live.lock().unwrap();
    live["notes"] = json!([{"noteId": NOTE, "modelName": "Basic", "tags": [tag], "mod": modified, "cards": [70],
        "fields": {"Front": {"value": front, "order": 0}, "Back": {"value": back, "order": 1}}}]);
    live["cards"] = json!([{"cardId": 70, "note": NOTE, "ord": 0, "modelName": "Basic",
        "deckName": "Vocabulary", "home": "Vocabulary", "reviews": []}]);
}

fn hold(live: &Mutex<Value>, name: &str, bytes: &[u8]) {
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    live.lock().unwrap()["media"][name] = json!(data);
}

fn media_id(bytes: &[u8]) -> String {
    format!("media-{:x}", Sha256::digest(bytes))
}

fn execute(runtime: &RuntimeExecutor, request: Value) -> Value {
    let reply: Value = serde_json::from_str(&runtime.execute(&request.to_string())).unwrap();
    assert_ne!(reply["type"], "error", "{reply}");
    reply
}

fn item(runtime: &RuntimeExecutor) -> Value {
    let page = execute(
        runtime,
        json!({"type":"materials","query":{"after":null,"query":"","sourceId":null,"includeExcluded":true}}),
    );
    assert_eq!(page["page"]["items"].as_array().unwrap().len(), 1, "{page}");
    page["page"]["items"][0].clone()
}

fn exchange(runtime: &RuntimeExecutor, command: Value) -> Value {
    execute(runtime, json!({"type": "exchange", "command": command}))["result"].clone()
}

fn pull(runtime: &RuntimeExecutor) -> Value {
    let read = exchange(runtime, json!({"action": "pull_anki", "offset": 0}));
    let source = &read["progress"]["source"];
    let found = exchange(runtime, json!({"action": "imported_sets", "source": source}));
    let layout = &found["sets"]["sets"][0];
    if layout["importable"] == false {
        let setup = json!({"language": {"packageId": ENGLISH, "name": "English"}, "leftOut": false,
            "columns": {"word": "Front", "meaning": "Back", "reading": null, "sound": null, "sentence": null}});
        let command = json!({"action": "set_up_imported", "source": source, "kind": layout["kind"],
            "groups": [layout["groups"][0]["id"]], "setup": setup});
        let found = exchange(runtime, command);
        // Too few notes to be sure by itself, so the learner says that it is right.
        let layout = &found["sets"]["sets"][0];
        let command = json!({"action": "set_up_imported", "source": source, "kind": layout["kind"],
            "groups": [layout["groups"][0]["id"]], "setup": layout["setup"]});
        exchange(runtime, command);
    }
    exchange(
        runtime,
        json!({"action": "import_rows", "source": source, "offset": 0}),
    )["progress"]["tally"]
        .clone()
}

/// A desktop profile holding one item captured here with `media`, sent to the peer and linked by a
/// first pull. What the peer has can be changed.
fn linked_item(
    media: &[(&[u8], MaterialMediaKind, &str)],
) -> (NativeTestProfile, RuntimeExecutor, Arc<Mutex<Value>>) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let manifest = manifests
        .into_iter()
        .find(|manifest| manifest.id == ENGLISH)
        .unwrap();
    let plugin = BundledPackage {
        code: std::fs::read(artifacts.join(&manifest.code.path)).unwrap(),
        assets: manifest
            .assets
            .iter()
            .map(|(key, artifact)| {
                (
                    key.clone(),
                    std::fs::read(artifacts.join(&artifact.path))
                        .unwrap()
                        .into(),
                )
            })
            .collect(),
        manifest,
    };
    let profile = NativeTestProfile::new();
    let mut runtime = Runtime::open(
        profile.path(),
        CodePolicy::MobileBundled,
        None,
        vec![plugin],
    )
    .unwrap();
    // Only a desktop reaches a peer on this machine; the package itself is the bundled one.
    runtime.policy = CodePolicy::DesktopDownloaded;
    let target = "wn30:n:09411430:river";
    let imports: Vec<Value> = media.iter().map(|(_, kind, _)| json!({
        "path": "captured", "kind": kind, "name": "captured",
        "segment": {"sourceId": "video", "contentRevision": "one", "startMs": 1000, "endMs": 2000},
        "audioBinding": (*kind == MaterialMediaKind::Audio).then(|| json!({"packageId": ENGLISH, "itemId": target, "phrase": "river"})),
    })).collect();
    let command: MaterialCreate = serde_json::from_value(json!({
        "commandId": "capture", "distinct": true, "mediaImports": imports,
        "content": {
            "packageId": ENGLISH, "itemId": target, "packageRevision": "package-one",
            "sense": {"dot": "sense:one", "heading": "noun", "labels": ["water"], "texts": ["a large natural stream"], "examples": [], "notes": [], "language": "en", "from": null},
            "phrase": "river", "sound": "riv-er", "meaning": "a stream",
            "context": "They crossed the river.", "notes": "written here", "examples": ["The river froze."],
            "source": {"sourceId": "video", "contentRevision": "one", "packageId": ENGLISH, "packageVersion": "1", "text": "They crossed the river.",
                "locator": {"kind": "video", "subtitleRevision": "subtitles", "cueIndex": 3, "selectionStart": 17, "selectionEnd": 22,
                    "positionMs": 1200, "subtitleOffsetMs": 0, "playbackRate": 1.0}},
            "attachments": [],
        },
    })).unwrap();
    let prepared: Vec<_> = media
        .iter()
        .zip(&command.media_imports)
        .map(|((bytes, kind, mime), import)| PreparedAuthoredMedia {
            media: AuthoredMedia {
                id: AuthoredMediaId(media_id(bytes)),
                kind: *kind,
                name: "captured".into(),
                mime_type: (*mime).into(),
                byte_length: bytes.len() as u32,
            },
            segment: import.segment.clone(),
        })
        .collect();
    runtime
        .store
        .create_material_prepared(&command, &prepared)
        .unwrap();

    let (endpoint, live) = serve(empty());
    let runtime = RuntimeExecutor::new(runtime);
    exchange(
        &runtime,
        json!({"action": "save_anki", "commandId": "anki", "expectedRevision": 0, "endpoint": endpoint,
            "deck": "Vocabulary", "noteType": "Basic"}),
    );
    let sent = exchange(&runtime, json!({"action": "send_to_anki", "after": null}));
    assert_eq!(sent["sent"]["sent"], 1, "{sent}");
    let captured = item(&runtime);
    tell(&live, 100, "mlearn", "river", "a stream");
    assert_eq!(pull(&runtime)["reused"], 1);
    assert_eq!(item(&runtime), captured, "linking writes nothing");
    (profile, runtime, live)
}

#[test]
fn a_changed_note_updates_only_the_fields_it_supplies_on_an_item_captured_here() {
    let (_profile, runtime, live) = linked_item(&[
        (PNG, MaterialMediaKind::Image, "image/png"),
        (WAV, MaterialMediaKind::Audio, "audio/wav"),
    ]);
    let mut expected = item(&runtime)["content"].clone();

    // A new tag changes nothing the item holds.
    tell(&live, 200, "retagged", "river", "a stream");
    let tally = pull(&runtime);
    assert_eq!(
        (&tally["updated"], &tally["reused"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(item(&runtime)["content"], expected);

    // A new meaning and a new recording arrive; the picture the item already has is not added again.
    hold(&live, "same.png", PNG);
    hold(&live, "new.ogg", OGG);
    let back = "a broad stream<img src=\"same.png\">[sound:new.ogg]";
    tell(&live, 300, "retagged", "river", back);
    let tally = pull(&runtime);
    assert_eq!(
        (&tally["updated"], &tally["issues"]),
        (&json!(1), &json!([]))
    );
    expected["meaning"] = json!("a broad stream");
    expected["attachments"]
        .as_array_mut()
        .unwrap()
        .push(json!({"mediaId": media_id(OGG), "segment": null}));
    assert_eq!(item(&runtime)["content"], expected);
}

#[test]
fn a_mapped_field_emptied_in_anki_is_emptied_here_but_never_the_phrase() {
    let (_profile, runtime, live) = linked_item(&[(WAV, MaterialMediaKind::Audio, "audio/wav")]);
    let mut expected = item(&runtime)["content"].clone();

    tell(&live, 200, "mlearn", "river", "");
    assert_eq!(pull(&runtime)["updated"], 1);
    expected["meaning"] = json!("");
    assert_eq!(item(&runtime)["content"], expected);

    tell(&live, 300, "mlearn", "", "a stream");
    let refused = pull(&runtime);
    assert_eq!(
        (&refused["updated"], &refused["issues"][0]["reason"]),
        (&json!(0), &json!("missing_field"))
    );
    assert_eq!(item(&runtime)["content"], expected);

    // A new phrase keeps the recording but, as in the editor, not the statement that it says the old one.
    tell(&live, 400, "mlearn", "brook", "");
    assert_eq!(pull(&runtime)["updated"], 1);
    expected["phrase"] = json!("brook");
    expected["attachments"][0]
        .as_object_mut()
        .unwrap()
        .remove("audioBinding");
    assert_eq!(item(&runtime)["content"], expected);
}

#[test]
fn a_linked_note_that_gains_an_unsupported_file_still_updates_and_the_file_is_reported() {
    let (_profile, runtime, live) = linked_item(&[(PNG, MaterialMediaKind::Image, "image/png")]);
    hold(&live, "wave.gif", b"GIF89a\x01\0\x01\0river");
    let back = "a broad stream<img src=\"wave.gif\">";
    tell(&live, 200, "mlearn", "river", back);
    let mut expected = item(&runtime)["content"].clone();

    let tally = pull(&runtime);
    assert_eq!(
        (&tally["updated"], &tally["issues"]),
        (
            &json!(1),
            &json!([{"reason": "missing_media", "subject": "wave.gif", "count": 1}])
        )
    );
    expected["meaning"] = json!("a broad stream");
    assert_eq!(item(&runtime)["content"], expected);
}

#[test]
fn media_beyond_the_attachment_limit_is_reported_and_the_update_still_arrives() {
    let pictures: Vec<Vec<u8>> = (0..9u8).map(|n| [PNG, &[n]].concat()).collect();
    let held: Vec<_> = pictures[..7]
        .iter()
        .map(|bytes| (bytes.as_slice(), MaterialMediaKind::Image, "image/png"))
        .collect();
    let (_profile, runtime, live) = linked_item(&held);
    for at in [0, 7, 8] {
        hold(&live, &format!("{at}.png"), &pictures[at]);
    }
    let back = "a broad stream<img src=\"0.png\"><img src=\"7.png\"><img src=\"8.png\">";
    tell(&live, 200, "mlearn", "river", back);
    let mut expected = item(&runtime)["content"].clone();

    let tally = pull(&runtime);
    assert_eq!(
        (&tally["updated"], &tally["issues"]),
        (
            &json!(1),
            &json!([{"reason": "missing_media", "subject": "8.png", "count": 1}])
        )
    );
    expected["meaning"] = json!("a broad stream");
    expected["attachments"]
        .as_array_mut()
        .unwrap()
        .push(json!({"mediaId": media_id(&pictures[7]), "segment": null}));
    assert_eq!(item(&runtime)["content"], expected);
}
