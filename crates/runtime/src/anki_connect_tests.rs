use crate::{
    anki_connect::{Peer, PeerError},
    catalog::Manifest,
    native_test_profile::NativeTestProfile,
    BundledPlugin, Runtime, RuntimeExecutor,
};
use base64::Engine;
use mlearn_core::{
    AnkiPeer, AnkiSettings, AuthoredMedia, AuthoredMediaId, MaterialCreate, MaterialMediaKind,
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::PreparedAuthoredMedia;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    sync::mpsc,
};

const ENGLISH: &str = "org.mlearn.english";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nriver";
const WAV: &[u8] = b"RIFF\0\0\0\0WAVEriver";
const OGG: &[u8] = b"OggSriver";

fn settings(endpoint: String) -> AnkiSettings {
    AnkiSettings {
        revision: 1,
        endpoint,
        deck: "Vocabulary".into(),
        note_type: "Basic".into(),
        phrase_field: "Front".into(),
        sound_field: String::new(),
        meaning_field: "Back".into(),
    }
}

/// A local AnkiConnect stand-in answering `replies` in order and reporting each request body.
fn peer(replies: Vec<Value>) -> (String, mpsc::Receiver<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sender, received) = mpsc::channel();
    std::thread::spawn(move || {
        for reply in replies {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            sender.send(serde_json::from_slice(&body).unwrap()).unwrap();
            let body = reply.to_string();
            write!(reader.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (address, received)
}

#[test]
fn a_connected_peer_reports_decks_notes_history_and_new_note_identity() {
    let (address, requests) = peer(vec![
        json!({"result": 6, "error": null}),
        json!({"result": ["Default", "Vocabulary"], "error": null}),
        json!({"result": ["Basic"], "error": null}),
        json!({"result": [42, 7], "error": null}),
        json!({"result": [{"noteId": 7, "modelName": "Basic", "tags": ["t"], "mod": 1700000000,
            "fields": {"Back": {"value": "go", "order": 1}, "Front": {"value": "walk", "order": 0}}, "cards": [70]}], "error": null}),
        json!({"result": {"70": [{"id": 1700000100000_i64, "ease": 3, "ivl": 4, "time": 5000, "type": 1}]}, "error": null}),
        json!({"result": [{"cardId": 70, "question": "<style>b { color: red }</style><b>walk</b>[anki:play:q:0]"}], "error": null}),
        json!({"result": 99, "error": null}),
        json!({"result": null, "error": "cannot create note because it is a duplicate"}),
    ]);
    let peer = Peer::new(&settings(address), false).unwrap();
    assert_eq!(
        peer.status().unwrap(),
        AnkiPeer::Connected {
            decks: vec!["Default".into(), "Vocabulary".into()],
            note_types: vec!["Basic".into()]
        }
    );
    assert_eq!(peer.note_ids("Vocabulary").unwrap(), vec![7, 42]);
    let notes = peer.notes(&[7]).unwrap();
    assert_eq!(
        notes[0].fields,
        vec![
            ("Front".into(), "walk".into()),
            ("Back".into(), "go".into())
        ]
    );
    assert_eq!(
        (
            notes[0].modified,
            notes[0].reviews.len(),
            notes[0].reviews[0].1.rating
        ),
        (1700000000, 1, 3)
    );
    let review = &notes[0].reviews[0].1;
    let front = review
        .front
        .iter()
        .flatten()
        .map(|shown| (shown.ch.as_str(), shown.v.as_str()));
    assert_eq!(
        (review.card, front.collect::<Vec<_>>()),
        (Some(70), vec![("text", "walk"), ("sound", "anki:play:q:0")])
    );
    let fields = [("Front".to_owned(), "walk".to_owned())].into();
    assert_eq!(peer.add(&settings(String::new()), fields).unwrap(), 99);
    assert!(matches!(
        peer.add(
            &settings(String::new()),
            [("Front".to_owned(), "walk".to_owned())].into()
        ),
        Err(PeerError::Rejected)
    ));
    let actions: Vec<Value> = requests
        .try_iter()
        .map(|body| body["action"].clone())
        .collect();
    assert_eq!(
        actions,
        [
            "version",
            "deckNames",
            "modelNames",
            "findNotes",
            "notesInfo",
            "getReviewsOfCards",
            "cardsInfo",
            "addNote",
            "addNote"
        ]
        .map(Value::from)
        .to_vec()
    );
}

#[test]
fn a_missing_peer_or_a_phone_loopback_address_is_unavailable_not_an_error_state() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let peer = Peer::new(&settings(address.clone()), false).unwrap();
    assert_eq!(peer.status().unwrap_err().reason(), "not_running");
    assert_eq!(
        Peer::new(&settings(address), true)
            .err()
            .map(|e| e.reason()),
        Some("unavailable_here")
    );
    assert_eq!(
        Peer::new(&settings(String::new()), false)
            .err()
            .map(|e| e.reason()),
        Some("not_configured")
    );
}

fn ok(result: Value) -> Value {
    json!({"result": result, "error": null})
}

fn file(bytes: &[u8]) -> Value {
    ok(json!(
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// What the peer answers when the one linked note is pulled in this state.
fn pulled(modified: i64, tag: &str, front: &str, back: &str) -> [Value; 2] {
    [
        ok(json!([99])),
        ok(
            json!([{"noteId": 99, "modelName": "Basic", "tags": [tag], "mod": modified, "cards": [],
        "fields": {"Front": {"value": front, "order": 0}, "Back": {"value": back, "order": 1}}}]),
        ),
    ]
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

fn pull(runtime: &RuntimeExecutor) -> Value {
    execute(
        runtime,
        json!({"type":"exchange","command":{"action":"pull_anki","packageId":ENGLISH,"offset":0}}),
    )["result"]["progress"]["tally"]
        .clone()
}

/// A desktop profile holding one item captured here with `media`, sent to the peer and linked by a
/// first pull. The peer then answers `later`, for as long as its request log is held.
fn linked_item(
    media: &[(&[u8], MaterialMediaKind, &str)],
    later: Vec<Value>,
) -> (NativeTestProfile, RuntimeExecutor, mpsc::Receiver<Value>) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let manifests: Vec<Manifest> =
        serde_json::from_slice(&std::fs::read(artifacts.join("bundle.json")).unwrap()).unwrap();
    let manifest = manifests
        .into_iter()
        .find(|manifest| manifest.id == ENGLISH)
        .unwrap();
    let plugin = BundledPlugin {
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
        "audioBinding": (*kind == MaterialMediaKind::Audio).then(|| json!({"packageId": ENGLISH, "targetId": target, "phrase": "river"})),
    })).collect();
    let command: MaterialCreate = serde_json::from_value(json!({
        "commandId": "capture", "distinct": true, "mediaImports": imports,
        "content": {
            "packageId": ENGLISH, "targetId": target, "packageRevision": "package-one",
            "sense": {"heading": "noun", "labels": ["water"], "definitions": ["a large natural stream"], "notes": []},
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

    let mut replies = vec![ok(json!(99))];
    replies.extend(pulled(100, "mlearn", "river", "a stream"));
    replies.extend(later);
    let (endpoint, requests) = peer(replies);
    let runtime = RuntimeExecutor::new(runtime);
    execute(
        &runtime,
        json!({"type":"exchange","command":{"action":"save_anki","commandId":"anki","expectedRevision":0,"endpoint":endpoint,
        "deck":"Vocabulary","noteType":"Basic","phraseField":"Front","soundField":"","meaningField":"Back"}}),
    );
    let sent = execute(
        &runtime,
        json!({"type":"exchange","command":{"action":"send_to_anki","after":null}}),
    );
    assert_eq!(sent["result"]["sent"]["sent"], 1, "{sent}");
    let captured = item(&runtime);
    assert_eq!(pull(&runtime)["reused"], 1);
    assert_eq!(item(&runtime), captured, "linking writes nothing");
    (profile, runtime, requests)
}

#[test]
fn a_changed_note_updates_only_the_fields_it_supplies_on_an_item_captured_here() {
    let mut later = pulled(200, "retagged", "river", "a stream").to_vec();
    later.extend(pulled(
        300,
        "retagged",
        "river",
        "a broad stream<img src=\"same.png\">[sound:new.ogg]",
    ));
    later.extend([file(PNG), file(OGG)]);
    let (_profile, runtime, _requests) = linked_item(
        &[
            (PNG, MaterialMediaKind::Image, "image/png"),
            (WAV, MaterialMediaKind::Audio, "audio/wav"),
        ],
        later,
    );
    let mut expected = item(&runtime)["content"].clone();

    // A new tag changes nothing the item holds.
    let tally = pull(&runtime);
    assert_eq!(
        (&tally["updated"], &tally["reused"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(item(&runtime)["content"], expected);

    // A new meaning and a new recording arrive; the picture the item already has is not added again.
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
    let mut later = pulled(200, "mlearn", "river", "").to_vec();
    later.extend(pulled(300, "mlearn", "", "a stream"));
    later.extend(pulled(400, "mlearn", "brook", ""));
    let (_profile, runtime, _requests) =
        linked_item(&[(WAV, MaterialMediaKind::Audio, "audio/wav")], later);
    let mut expected = item(&runtime)["content"].clone();

    assert_eq!(pull(&runtime)["updated"], 1);
    expected["meaning"] = json!("");
    assert_eq!(item(&runtime)["content"], expected);

    let refused = pull(&runtime);
    assert_eq!(
        (&refused["updated"], &refused["issues"][0]["reason"]),
        (&json!(0), &json!("invalid"))
    );
    assert_eq!(item(&runtime)["content"], expected);

    // A new phrase keeps the recording but, as in the editor, not the statement that it says the old one.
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
    let mut later = pulled(
        200,
        "mlearn",
        "river",
        "a broad stream<img src=\"wave.gif\">",
    )
    .to_vec();
    later.push(file(b"GIF89a\x01\0\x01\0river"));
    let (_profile, runtime, _requests) =
        linked_item(&[(PNG, MaterialMediaKind::Image, "image/png")], later);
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
    let mut later = pulled(
        200,
        "mlearn",
        "river",
        "a broad stream<img src=\"0.png\"><img src=\"7.png\"><img src=\"8.png\">",
    )
    .to_vec();
    later.extend([0, 7, 8].map(|n: usize| file(&pictures[n])));
    let held: Vec<_> = pictures[..7]
        .iter()
        .map(|bytes| (bytes.as_slice(), MaterialMediaKind::Image, "image/png"))
        .collect();
    let (_profile, runtime, _requests) = linked_item(&held, later);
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
