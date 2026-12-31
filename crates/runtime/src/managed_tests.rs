use super::*;
use crate::native_test_profile::NativeTestProfile;
use mlearn_language_host::CodePolicy;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
};

/// A school that takes every token. It says that it was asked who the learner is, and answers when
/// it is told to.
fn school() -> (String, mpsc::Receiver<()>, mpsc::SyncSender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let identity = serde_json::json!({"iss":issuer,"sub":"learner-1","role":"learner"});
    let policy = serde_json::json!({"role":"learner","institution":"North College",
        "provider":"local","required":[],"completion":true,"performance":true,"assignments":[]});
    let (entered, asked) = mpsc::sync_channel(8);
    let (go, told) = mpsc::sync_channel(8);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let body = if request.starts_with(b"GET /userinfo ") {
                entered.send(()).unwrap();
                if told.recv().is_err() {
                    return;
                }
                identity.to_string()
            } else {
                policy.to_string()
            };
            let length = body.len();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}").unwrap();
        }
    });
    (issuer, asked, go)
}

#[test]
fn a_sync_that_waits_behind_a_connect_keeps_the_new_token() {
    let limit = Duration::from_secs(4);
    let profile = NativeTestProfile::new();
    let runtime = Runtime::open(profile.path(), CodePolicy::MobileBundled, None, vec![]);
    let runtime = Mutex::new(runtime.unwrap());
    let schools = Schools::default();
    let (issuer, asked, go) = school();
    let ask = |action| {
        let answer = schools.execute(&runtime, &|_| Ok(()), action);
        answer.unwrap_or_else(|error| panic!("{error}"))
    };
    let connect = |token: &str| ManagedAction::Connect {
        issuer: issuer.clone(),
        token: token.into(),
    };
    go.send(()).unwrap();
    ask(connect("old"));
    asked.recv_timeout(limit).unwrap();
    let id = held(&runtime).unwrap().store.managed_accounts().unwrap()[0].id.clone();

    let (waiting, waits) = mpsc::sync_channel(1);
    *schools.waiting.lock().unwrap() = Some(waiting);
    thread::scope(|scope| {
        scope.spawn(|| ask(connect("new")));
        asked.recv_timeout(limit).unwrap();
        scope.spawn(|| ask(ManagedAction::Sync { id: id.clone() }));
        waits.recv_timeout(limit).unwrap();
        go.send(()).unwrap();
        go.send(()).unwrap();
    });
    let kept = held(&runtime).unwrap().store.managed_credentials(&id);
    assert_eq!(kept.unwrap().token, "new");
}
