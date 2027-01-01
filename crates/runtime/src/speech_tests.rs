use crate::{Runtime, RuntimeExecutor};
use base64::{Engine, engine::general_purpose::STANDARD};
use mlearn_core::SPEECH_AUDIO_BYTES;
use mlearn_language_host::CodePolicy;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

/// A voice provider that gives these answers, one after the other, and hands on what it was sent.
fn provider(answers: Vec<(&'static str, Vec<u8>)>) -> (String, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let (send, received) = mpsc::channel();
    std::thread::spawn(move || {
        for (mime, answer) in answers {
            let mut reader = BufReader::new(listener.accept().unwrap().0);
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            send.send(body).unwrap();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answer.len()
            );
            let socket = reader.get_mut();
            socket.write_all(head.as_bytes()).unwrap();
            socket.write_all(&answer).unwrap();
        }
    });
    (endpoint, received)
}

fn send(runtime: &RuntimeExecutor, request: Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

fn speech(runtime: &RuntimeExecutor, command: Value) -> Value {
    let reply = send(runtime, json!({"type": "speech", "command": command}));
    assert_eq!(reply["type"], "speech", "{reply}");
    reply["result"].clone()
}

fn open(root: &std::path::Path, endpoint: &str) -> RuntimeExecutor {
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, vec![]).unwrap();
    let runtime = RuntimeExecutor::new(runtime);
    speech(
        &runtime,
        json!({"action": "save_settings", "commandId": "voice", "expectedRevision": 0, "endpoint": endpoint,
            "synthesisModel": "speaks", "transcriptionModel": "listens", "voice": "river"}),
    );
    runtime
}

#[test]
fn audio_passes_both_ways_up_to_its_limit_and_other_requests_keep_theirs() {
    let audio = vec![b'~'; SPEECH_AUDIO_BYTES];
    let (endpoint, received) = provider(vec![
        ("application/json", br#"{"text":"Hello"}"#.to_vec()),
        ("audio/wav", audio.clone()),
    ]);
    let root = tempfile::tempdir().unwrap();
    let runtime = open(root.path(), &endpoint);
    // The type that a caller names never reaches the provider as it was written.
    let heard = speech(
        &runtime,
        json!({"action": "transcribe", "audio": STANDARD.encode(&audio),
            "mime": "audio/webm;codecs=opus\r\nX-Added: line"}),
    );
    assert_eq!(heard["text"], "Hello");
    let sent = received.recv_timeout(Duration::from_secs(10)).unwrap();
    let part = sent.iter().position(|byte| *byte == b'~').unwrap();
    let head = std::str::from_utf8(&sent[..part]).unwrap();
    assert!(head.ends_with("\r\nContent-Type: audio/webm\r\n\r\n"), "{head}");
    assert_eq!(sent.iter().filter(|byte| **byte == b'~').count(), audio.len());

    let spoken = speech(&runtime, json!({"action": "synthesize", "text": "Hi", "voice": null}));
    assert_eq!(spoken["audio"].as_str().unwrap().len(), audio.len().div_ceil(3) * 4);

    let long = " ".repeat(262_144);
    for command in [
        json!({"type": "snapshot", "padding": long}),
        json!({"type": "speech", "command": {"action": "synthesize", "text": "Hi", "voice": long}}),
    ] {
        assert_eq!(send(&runtime, command)["failure"]["kind"], "too_much");
    }
}

#[test]
fn a_long_reply_is_spoken_part_by_part_and_no_word_is_lost() {
    let one = "Wir gehen heute an den Fluss, weil es warm ist. ";
    let sentences = one.repeat(8192 / one.len());
    // No space between sentences, and one text without any sentence.
    let unspaced = "今日は川へ行きます。".repeat(8192 / 30);
    let endless = "あ".repeat(8192 / 3);
    for (text, ends) in [(sentences, Some(". ")), (unspaced, Some("。")), (endless, None)] {
        let (endpoint, received) = provider(vec![("audio/wav", vec![1]); 32]);
        let root = tempfile::tempdir().unwrap();
        let runtime = open(root.path(), &endpoint);
        let (mut rest, mut spoken) = (text.clone(), String::new());
        while !rest.is_empty() {
            let part = speech(&runtime, json!({"action": "synthesize", "text": rest, "voice": null}));
            let sent = received.recv_timeout(Duration::from_secs(10)).unwrap();
            let sent: Value = serde_json::from_slice(&sent).unwrap();
            let sent = sent["input"].as_str().unwrap();
            assert!(sent.len() <= mlearn_core::SPEECH_TEXT_BYTES);
            assert!(ends.is_none_or(|end| sent.ends_with(end)), "{sent}");
            spoken.push_str(sent);
            rest = part["rest"].as_str().unwrap().to_owned();
        }
        assert_eq!(spoken, text);
    }
}
