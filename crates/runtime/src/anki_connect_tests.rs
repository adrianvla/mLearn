use crate::anki_connect::{Peer, PeerError};
use mlearn_core::{AnkiPeer, AnkiSettings};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
};

fn settings(endpoint: String) -> AnkiSettings {
    AnkiSettings {
        revision: 1,
        endpoint,
        deck: "Vocabulary".into(),
        note_type: "Basic".into(),
        phrase_field: "Front".into(),
        reading_field: String::new(),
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
        json!({"result": 99, "error": null}),
        json!({"result": null, "error": "cannot create note because it is a duplicate"}),
    ]);
    let peer = Peer::new(&settings(address), false).unwrap();
    assert_eq!(peer.status().unwrap(), AnkiPeer::Connected { decks: vec!["Default".into(), "Vocabulary".into()], note_types: vec!["Basic".into()] });
    assert_eq!(peer.note_ids("Vocabulary").unwrap(), vec![7, 42]);
    let notes = peer.notes(&[7]).unwrap();
    assert_eq!(notes[0].fields, vec![("Front".into(), "walk".into()), ("Back".into(), "go".into())]);
    assert_eq!((notes[0].modified, notes[0].reviews.len(), notes[0].reviews[0].1.rating), (1700000000, 1, 3));
    let fields = [("Front".to_owned(), "walk".to_owned())].into();
    assert_eq!(peer.add(&settings(String::new()), fields).unwrap(), 99);
    assert!(matches!(peer.add(&settings(String::new()), [("Front".to_owned(), "walk".to_owned())].into()), Err(PeerError::Rejected(_))));
    let actions: Vec<Value> = requests.try_iter().map(|body| body["action"].clone()).collect();
    assert_eq!(actions, ["version", "deckNames", "modelNames", "findNotes", "notesInfo", "getReviewsOfCards", "addNote", "addNote"].map(Value::from).to_vec());
}

#[test]
fn a_missing_peer_or_a_phone_loopback_address_is_unavailable_not_an_error_state() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let peer = Peer::new(&settings(address.clone()), false).unwrap();
    assert_eq!(peer.status().unwrap_err().reason(), "not_running");
    assert_eq!(Peer::new(&settings(address), true).err().map(|e| e.reason()), Some("unavailable_here"));
    assert_eq!(Peer::new(&settings(String::new()), false).err().map(|e| e.reason()), Some("not_configured"));
}
