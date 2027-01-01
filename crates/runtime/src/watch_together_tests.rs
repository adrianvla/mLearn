use super::*;
use crate::watch_together_transport::PartyPlayback;
use std::io;
use std::sync::mpsc::{Receiver, Sender};

type Sent = Arc<Mutex<Vec<PeerMessage>>>;

struct ScriptedOutbox(Sent, Sender<io::Result<RelayMessage>>);
impl Outbox for ScriptedOutbox {
    fn send(&mut self, message: &PeerMessage) -> io::Result<()> {
        lock(&self.0).push(message.clone());
        Ok(())
    }
    fn close(&mut self) {
        let _ = self.1.send(Err(io::ErrorKind::ConnectionAborted.into()));
    }
}
struct ScriptedInbox(Receiver<io::Result<RelayMessage>>);
impl Inbox for ScriptedInbox {
    fn next(&mut self) -> io::Result<RelayMessage> {
        self.0
            .recv()
            .unwrap_or_else(|_| Err(io::ErrorKind::UnexpectedEof.into()))
    }
}

/// Each connect takes the next prepared connection; none left means the relay is down.
#[derive(Default)]
struct ScriptedRelay(Mutex<VecDeque<(Sent, Sender<io::Result<RelayMessage>>, Receiver<io::Result<RelayMessage>>)>>);
impl ScriptedRelay {
    fn prepare(&self, first: RelayMessage) -> (Sent, Sender<io::Result<RelayMessage>>) {
        let (deliver, receive) = mpsc::channel();
        deliver.send(Ok(first)).unwrap();
        let sent = Sent::default();
        lock(&self.0).push_back((sent.clone(), deliver.clone(), receive));
        (sent, deliver)
    }
}
impl Transport for ScriptedRelay {
    fn connect(&self) -> io::Result<(Box<dyn Outbox>, Box<dyn Inbox>)> {
        let (sent, deliver, receive) = lock(&self.0)
            .pop_front()
            .ok_or(io::ErrorKind::ConnectionRefused)?;
        Ok((Box::new(ScriptedOutbox(sent, deliver)), Box::new(ScriptedInbox(receive))))
    }
}

fn record(id: &str, revision: &str) -> SourceRecord {
    serde_json::from_value(serde_json::json!({
        "id": id, "title": "Harbour", "mediaPath": "/media/harbour.webm", "mediaRevision": revision,
        "subtitlePath": null, "subtitleRevision": null, "packageId": "org.mlearn.english",
        "packageVersion": "0.1.0", "positionMs": 0, "durationMs": 60000,
    }))
    .unwrap()
}
fn shared() -> WatchTogetherSource {
    WatchTogetherSource {
        content_revision: "abc".into(),
        title: "Harbour".into(),
        duration_ms: 60000,
    }
}
fn joined(playback: Option<PartyPlayback>) -> RelayMessage {
    RelayMessage::Joined {
        party: "HARB0UR".into(),
        source: shared(),
        participants: 2,
        playback,
    }
}
fn playback(revision: u32, playing: bool, position_ms: u32, from: &str) -> PartyPlayback {
    PartyPlayback {
        revision,
        playing,
        position_ms,
        playback_rate: 1.0,
        age_ms: 0,
        from: from.into(),
    }
}
fn owner(relay: &Arc<ScriptedRelay>) -> WatchTogetherOwner {
    WatchTogetherOwner::new(
        Some(relay.clone() as Arc<dyn Transport>),
        vec![Duration::from_millis(1); 3],
        &Changes::default(),
    )
}
fn session(response: Result<Response, Failure>) -> Option<WatchTogetherSession> {
    match response.unwrap() {
        Response::WatchTogether { session } => session,
        other => panic!("unexpected response {other:?}"),
    }
}
fn library(found: &'static str) -> impl Fn(&str) -> Result<Option<SourceRecord>, Failure> {
    move |id| Ok((id == found).then(|| record(found, "abc")))
}
/// Waits for the follower thread, bounded, on observable session state.
fn eventually(owner: &WatchTogetherOwner, check: impl Fn(&WatchTogetherSession) -> bool) -> WatchTogetherSession {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let current = session(owner.execute(WatchTogetherCommand::State, &library("video-abc"))).unwrap();
        if check(&current) {
            return current;
        }
        assert!(Instant::now() < deadline, "session never reached the expected state: {current:?}");
        std::thread::yield_now();
    }
}

#[test]
fn host_shares_identity_only_and_follows_party_order() {
    let relay = Arc::new(ScriptedRelay::default());
    let (sent, deliver) = relay.prepare(joined(None));
    let owner = owner(&relay);
    let created = session(owner.execute(
        WatchTogetherCommand::Create { source_id: "video-abc".into() },
        &library("video-abc"),
    ))
    .unwrap();
    assert!(created.hosting);
    assert_eq!(created.local_source_id.as_deref(), Some("video-abc"));
    let first = lock(&sent)[0].clone();
    assert!(matches!(first, PeerMessage::Create { source, .. } if source == shared()));

    deliver.send(Ok(RelayMessage::Playback(playback(3, false, 9000, "other")))).unwrap();
    let followed = eventually(&owner, |s| s.playback.as_ref().is_some_and(|p| p.revision == 3));
    assert_eq!(followed.playback.as_ref().map(|p| (p.position_ms, p.own)), Some((9000, false)));

    // A late message from before revision 3 cannot move the party back.
    deliver.send(Ok(RelayMessage::Playback(playback(2, false, 1000, "other")))).unwrap();
    deliver.send(Ok(RelayMessage::Participants { count: 3 })).unwrap();
    let ordered = eventually(&owner, |s| s.participants == 3);
    assert_eq!(ordered.playback.map(|p| p.position_ms), Some(9000));

    let published = session(owner.execute(
        WatchTogetherCommand::Publish { playing: true, position_ms: 12000, playback_rate: 1.0 },
        &library("video-abc"),
    ))
    .unwrap();
    assert!(published.playback.as_ref().is_some_and(|p| p.own && p.playing));
    assert!(matches!(lock(&sent).last(), Some(PeerMessage::Playback { position_ms: 12000, .. })));
}

#[test]
fn playing_position_advances_and_paused_position_holds() {
    let relay = Arc::new(ScriptedRelay::default());
    let mut aged = playback(1, true, 1000, "other");
    aged.age_ms = 500;
    let (_sent, _deliver) = relay.prepare(joined(Some(aged)));
    let owner = owner(&relay);
    let joined = session(owner.execute(
        WatchTogetherCommand::Join { invite_code: "harb-0ur".into() },
        &library("video-abc"),
    ))
    .unwrap();
    assert_eq!(joined.invite_code, "HARB0UR");
    let shared = eventually(&owner, |s| s.playback.is_some()).playback.unwrap();
    assert!(shared.position_ms >= 1500, "age since the relay accepted it counts: {shared:?}");
    let paused = session(owner.execute(
        WatchTogetherCommand::Publish { playing: false, position_ms: 4000, playback_rate: 1.0 },
        &library("video-abc"),
    ))
    .unwrap();
    assert_eq!(paused.playback.map(|p| p.position_ms), Some(4000));
}

#[test]
fn a_party_plays_at_no_speed_that_watch_does_not_have() {
    let relay = Arc::new(ScriptedRelay::default());
    let mut fast = playback(1, false, 1000, "other");
    fast.playback_rate = 3.0;
    let (_sent, _deliver) = relay.prepare(joined(Some(fast)));
    let owner = owner(&relay);
    let joined = session(owner.execute(
        WatchTogetherCommand::Join { invite_code: "HARB0UR".into() },
        &library("video-abc"),
    ))
    .unwrap();
    assert_eq!(joined.playback.map(|p| p.playback_rate), Some(2.0));
    let publish = |playback_rate| {
        let command = WatchTogetherCommand::Publish { playing: true, position_ms: 0, playback_rate };
        owner.execute(command, &library("video-abc"))
    };
    assert!(publish(3.0).is_err());
    assert!(publish(0.5).is_ok());
}

#[test]
fn guest_without_the_source_learns_when_their_own_copy_arrives() {
    let relay = Arc::new(ScriptedRelay::default());
    let (_sent, _deliver) = relay.prepare(joined(None));
    let owner = owner(&relay);
    let joined = session(owner.execute(
        WatchTogetherCommand::Join { invite_code: "HARB0UR".into() },
        &library("video-other"),
    ))
    .unwrap();
    assert!(!joined.hosting);
    assert_eq!(joined.local_source_id, None);
    let different = session(owner.execute(WatchTogetherCommand::State, &|_: &str| {
        Ok(Some(record("video-abc", "a different file")))
    }))
    .unwrap();
    assert_eq!(different.local_source_id, None, "only the same content identity counts");
    let found = session(owner.execute(WatchTogetherCommand::State, &library("video-abc"))).unwrap();
    assert_eq!(found.local_source_id.as_deref(), Some("video-abc"));
}

#[test]
fn reconnect_resumes_the_same_seat_then_reports_a_lost_party() {
    let relay = Arc::new(ScriptedRelay::default());
    let (first, deliver) = relay.prepare(joined(None));
    let owner = owner(&relay);
    session(owner.execute(WatchTogetherCommand::Join { invite_code: "HARB0UR".into() }, &library("video-abc")));
    let (resumed, deliver_again) = relay.prepare(joined(Some(playback(7, true, 30000, "other"))));
    deliver.send(Err(io::ErrorKind::ConnectionReset.into())).unwrap();
    let back = eventually(&owner, |s| s.playback.as_ref().is_some_and(|p| p.revision == 7));
    assert_eq!(back.connection, WatchTogetherConnection::Connected);
    let (first, resumed) = (lock(&first)[0].clone(), lock(&resumed)[0].clone());
    let (PeerMessage::Join { peer, token, .. }, PeerMessage::Join { peer: again, token: same, party }) = (&first, &resumed)
    else {
        panic!("reconnect must rejoin")
    };
    assert_eq!((peer, token, party.as_str()), (again, same, "HARB0UR"));

    deliver_again.send(Err(io::ErrorKind::ConnectionReset.into())).unwrap();
    let lost = eventually(&owner, |s| s.connection == WatchTogetherConnection::Lost);
    assert_eq!(lost.playback.map(|p| p.revision), Some(7), "the last party state stays visible");
}

#[test]
fn unknown_party_unconfigured_relay_and_leave_are_explicit() {
    let relay = Arc::new(ScriptedRelay::default());
    relay.prepare(RelayMessage::Error { code: "party_not_found".into() });
    let owner = owner(&relay);
    let missing = owner.execute(WatchTogetherCommand::Join { invite_code: "NOPE1".into() }, &library("video-abc"));
    assert!(matches!(missing, Err(Failure::Protocol("party_not_found", _))));
    assert_eq!(session(owner.execute(WatchTogetherCommand::State, &library("video-abc"))), None);
    let invalid = owner.execute(WatchTogetherCommand::Join { invite_code: "a!".into() }, &library("video-abc"));
    assert!(matches!(invalid, Err(Failure::Protocol("invalid_request", _))));

    let unconfigured = WatchTogetherOwner::new(None, vec![], &Changes::default());
    let refused = unconfigured.execute(WatchTogetherCommand::Join { invite_code: "HARB0UR".into() }, &library("video-abc"));
    assert!(matches!(refused, Err(Failure::Protocol("watch_together_unavailable", _))));

    let (sent, _deliver) = relay.prepare(joined(None));
    session(owner.execute(WatchTogetherCommand::Join { invite_code: "HARB0UR".into() }, &library("video-abc")));
    assert_eq!(session(owner.execute(WatchTogetherCommand::Leave, &library("video-abc"))), None);
    assert!(matches!(lock(&sent).last(), Some(PeerMessage::Leave)));
    let outside = owner.execute(
        WatchTogetherCommand::Publish { playing: true, position_ms: 0, playback_rate: 1.0 },
        &library("video-abc"),
    );
    assert!(matches!(outside, Err(Failure::Protocol("not_in_session", _))));
}
