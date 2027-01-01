//! Watch Together session owner: at most one party per runtime. Rust holds the party
//! state and decides what playback the learner follows; hosts only present it.
use crate::changes::{Changes, Watched};
use crate::execution::Failure;
use crate::watch_together_transport::{
    Inbox, LineRelay, Outbox, PeerMessage, RelayMessage, Transport,
};
use mlearn_core::{
    PLAYBACK_RATES, Response, SharedPlayback, SourceRecord, Topic, WATCH_TOGETHER_CODE_BYTES,
    WATCH_TOGETHER_POSITION_MS, WatchTogetherCommand, WatchTogetherConnection,
    WatchTogetherSession, WatchTogetherSource,
};
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::VecDeque;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub(crate) type SourceLookup<'a> = &'a dyn Fn(&str) -> Result<Option<SourceRecord>, Failure>;

const PUBLISH_PER_SECOND: usize = 20;

struct Followed {
    revision: u32,
    playing: bool,
    position_ms: u32,
    rate: f64,
    own: bool,
    at: Instant,
}

struct Party {
    code: String,
    peer: String,
    hosting: bool,
    connection: WatchTogetherConnection,
    participants: u32,
    source: WatchTogetherSource,
    local_source_id: Option<String>,
    playback: Option<Followed>,
}

struct Session {
    party: Arc<Watched<Party>>,
    outbox: Arc<Mutex<Box<dyn Outbox>>>,
    stop: mpsc::Sender<()>,
    reader: Option<JoinHandle<()>>,
    published: VecDeque<Instant>,
}

pub(crate) struct WatchTogetherOwner {
    transport: Option<Arc<dyn Transport>>,
    retry: Vec<Duration>,
    session: Watched<Option<Session>>,
    changes: Changes,
}

fn unavailable() -> Failure {
    Failure::Told(mlearn_core::Failure::Unreachable {
        service: mlearn_core::Service::WatchTogether,
        why: mlearn_core::Reach::NotHere,
    })
}
fn unreachable() -> Failure {
    Failure::Told(mlearn_core::Failure::Unreachable {
        service: mlearn_core::Service::WatchTogether,
        why: mlearn_core::Reach::Silent,
    })
}
fn invalid(message: &str) -> Failure {
    Failure::Declined(message.into())
}
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn secret() -> Result<String, Failure> {
    let mut bytes = [0; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Failure::Operation("This device has no source of random numbers".into()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn invite_code(value: &str) -> Result<String, Failure> {
    let code: String = value
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if code.len() < 4
        || code.len() > WATCH_TOGETHER_CODE_BYTES
        || !code.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(invalid("Enter the invite code you were given"));
    }
    Ok(code)
}

impl Followed {
    fn projected(&self, duration_ms: u32) -> u32 {
        let mut position = f64::from(self.position_ms);
        if self.playing {
            position += self.at.elapsed().as_secs_f64() * 1000.0 * self.rate;
        }
        let end = if duration_ms > 0 { duration_ms } else { WATCH_TOGETHER_POSITION_MS };
        position.min(f64::from(end)) as u32
    }
}

impl Party {
    fn view(&self) -> WatchTogetherSession {
        WatchTogetherSession {
            invite_code: self.code.clone(),
            hosting: self.hosting,
            connection: self.connection,
            participants: self.participants,
            source: self.source.clone(),
            local_source_id: self.local_source_id.clone(),
            playback: self.playback.as_ref().map(|followed| SharedPlayback {
                revision: followed.revision,
                playing: followed.playing,
                position_ms: followed.projected(self.source.duration_ms),
                playback_rate: followed.rate,
                own: followed.own,
            }),
        }
    }
    fn apply(&mut self, message: RelayMessage) {
        match message {
            RelayMessage::Joined {
                participants,
                playback,
                ..
            } => {
                self.connection = WatchTogetherConnection::Connected;
                self.participants = participants;
                if let Some(playback) = playback {
                    self.apply(RelayMessage::Playback(playback));
                }
            }
            RelayMessage::Participants { count } => self.participants = count,
            RelayMessage::Playback(playback) => {
                if self
                    .playback
                    .as_ref()
                    .is_some_and(|current| current.revision >= playback.revision)
                {
                    return;
                }
                let age = Duration::from_millis(u64::from(playback.age_ms));
                self.playback = Some(Followed {
                    revision: playback.revision,
                    playing: playback.playing,
                    position_ms: playback.position_ms.min(WATCH_TOGETHER_POSITION_MS),
                    rate: playback.playback_rate.clamp(*PLAYBACK_RATES.start(), *PLAYBACK_RATES.end()),
                    own: playback.from == self.peer,
                    at: Instant::now().checked_sub(age).unwrap_or_else(Instant::now),
                });
            }
            RelayMessage::Ping | RelayMessage::Error { .. } => {}
        }
    }
}

struct Follower {
    party: Arc<Watched<Party>>,
    outbox: Arc<Mutex<Box<dyn Outbox>>>,
    transport: Arc<dyn Transport>,
    rejoin: PeerMessage,
    retry: Vec<Duration>,
    stop: mpsc::Receiver<()>,
}

impl Follower {
    fn stopped(&self) -> bool {
        !matches!(self.stop.try_recv(), Err(TryRecvError::Empty))
    }
    fn run(self, mut inbox: Box<dyn Inbox>) {
        loop {
            match inbox.next() {
                Ok(message) => self.party.lock().apply(message),
                Err(_) if self.stopped() => return,
                Err(_) => {
                    self.party.lock().connection = WatchTogetherConnection::Reconnecting;
                    match self.reconnect() {
                        Some(next) => inbox = next,
                        None => {
                            self.party.lock().connection = WatchTogetherConnection::Lost;
                            return;
                        }
                    }
                }
            }
        }
    }
    fn reconnect(&self) -> Option<Box<dyn Inbox>> {
        for delay in &self.retry {
            if !matches!(self.stop.recv_timeout(*delay), Err(RecvTimeoutError::Timeout)) {
                return None;
            }
            let Ok((outbox, mut inbox)) = self.transport.connect() else {
                continue;
            };
            *lock(&self.outbox) = outbox;
            if self.stopped() {
                lock(&self.outbox).close();
                return None;
            }
            if lock(&self.outbox).send(&self.rejoin).is_err() {
                continue;
            }
            match inbox.next() {
                Ok(message @ RelayMessage::Joined { .. }) => {
                    self.party.lock().apply(message);
                    return Some(inbox);
                }
                Ok(RelayMessage::Error { .. }) => return None,
                _ => {}
            }
        }
        None
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let mut outbox = lock(&self.outbox);
        let _ = outbox.send(&PeerMessage::Leave);
        outbox.close();
        drop(outbox);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl WatchTogetherOwner {
    pub(crate) fn configured(changes: &Changes) -> Self {
        let retry = [250, 500, 1000, 2000, 4000, 4000, 4000, 4000];
        Self::new(
            LineRelay::configured().map(|relay| Arc::new(relay) as Arc<dyn Transport>),
            retry.into_iter().map(Duration::from_millis).collect(),
            changes,
        )
    }

    pub(crate) fn new(
        transport: Option<Arc<dyn Transport>>,
        retry: Vec<Duration>,
        changes: &Changes,
    ) -> Self {
        Self {
            transport,
            retry,
            session: Watched::new(changes, Topic::WatchTogether, None),
            changes: changes.clone(),
        }
    }

    pub(crate) fn execute(
        &self,
        command: WatchTogetherCommand,
        lookup: SourceLookup<'_>,
    ) -> Result<Response, Failure> {
        let session = match command {
            WatchTogetherCommand::Create { source_id } => {
                let source = lookup(&source_id)?
                    .ok_or_else(|| invalid("This video isn't in your library"))?;
                let shared = WatchTogetherSource {
                    content_revision: source.media_revision,
                    title: source.title,
                    duration_ms: source.duration_ms,
                };
                Some(self.start(true, |peer, token| PeerMessage::Create { peer, token, source: shared }, lookup)?)
            }
            WatchTogetherCommand::Join { invite_code: code } => {
                let party = invite_code(&code)?;
                Some(self.start(false, |peer, token| PeerMessage::Join { party, peer, token }, lookup)?)
            }
            WatchTogetherCommand::Publish {
                playing,
                position_ms,
                playback_rate,
            } => Some(self.publish(playing, position_ms, playback_rate)?),
            WatchTogetherCommand::State => self.state(lookup)?,
            WatchTogetherCommand::Leave => {
                self.session.lock().take();
                None
            }
        };
        Ok(Response::WatchTogether { session })
    }

    fn start(
        &self,
        hosting: bool,
        hello: impl FnOnce(String, String) -> PeerMessage,
        lookup: SourceLookup<'_>,
    ) -> Result<WatchTogetherSession, Failure> {
        let transport = self.transport.clone().ok_or_else(unavailable)?;
        let (peer, token) = (secret()?, secret()?);
        self.session.lock().take();
        let first = hello(peer.clone(), token.clone());
        let (mut outbox, mut inbox) = transport.connect().map_err(|_| unreachable())?;
        outbox.send(&first).map_err(|_| unreachable())?;
        let joined = inbox.next().map_err(|_| unreachable())?;
        let (code, source) = match &joined {
            RelayMessage::Joined { party, source, .. } => (party.clone(), source.clone()),
            RelayMessage::Error { code } if code == "party_not_found" => {
                return Err(Failure::Told(mlearn_core::Failure::Missing {
                    what: mlearn_core::Thing::WatchParty,
                }));
            }
            RelayMessage::Error { code } if code == "party_full" => {
                return Err(Failure::Told(mlearn_core::Failure::TooMuch {
                    what: mlearn_core::Limit::WatchParty,
                }));
            }
            _ => return Err(unreachable()),
        };
        let local_source_id = local_copy(&source, lookup)?;
        let party = Party {
            code: code.clone(),
            peer: peer.clone(),
            hosting,
            connection: WatchTogetherConnection::Connected,
            participants: 0,
            source,
            local_source_id,
            playback: None,
        };
        let party = Arc::new(Watched::new(&self.changes, Topic::WatchTogether, party));
        party.lock().apply(joined);
        let outbox = Arc::new(Mutex::new(outbox));
        let (stop, stopped) = mpsc::channel();
        let follower = Follower {
            party: party.clone(),
            outbox: outbox.clone(),
            transport,
            rejoin: PeerMessage::Join { party: code, peer, token },
            retry: self.retry.clone(),
            stop: stopped,
        };
        let reader = std::thread::Builder::new()
            .name("watch-together".into())
            .spawn(move || follower.run(inbox))
            .map_err(|error| Failure::Operation(error.to_string()))?;
        let view = party.lock().view();
        *self.session.lock() = Some(Session {
            party,
            outbox,
            stop,
            reader: Some(reader),
            published: VecDeque::new(),
        });
        Ok(view)
    }

    fn publish(&self, playing: bool, position_ms: u32, rate: f64) -> Result<WatchTogetherSession, Failure> {
        if position_ms > WATCH_TOGETHER_POSITION_MS || !PLAYBACK_RATES.contains(&rate) {
            return Err(invalid("Playback is outside the shared range"));
        }
        let mut guard = self.session.lock();
        let session = guard
            .as_mut()
            .ok_or_else(|| Failure::Told(mlearn_core::Failure::Missing {
                what: mlearn_core::Thing::Session,
            }))?;
        let now = Instant::now();
        while session.published.front().is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(1)) {
            session.published.pop_front();
        }
        if session.published.len() >= PUBLISH_PER_SECOND {
            return Err(Failure::Told(mlearn_core::Failure::Unreachable {
                service: mlearn_core::Service::WatchTogether,
                why: mlearn_core::Reach::TooFast,
            }));
        }
        session.published.push_back(now);
        let message = PeerMessage::Playback { playing, position_ms, playback_rate: rate };
        let mut party = session.party.lock();
        if lock(&session.outbox).send(&message).is_ok() {
            let revision = party.playback.as_ref().map_or(0, |current| current.revision);
            party.playback = Some(Followed { revision, playing, position_ms, rate, own: true, at: now });
        } else {
            party.connection = WatchTogetherConnection::Reconnecting;
        }
        Ok(party.view())
    }

    fn state(&self, lookup: SourceLookup<'_>) -> Result<Option<WatchTogetherSession>, Failure> {
        let guard = self.session.lock();
        let Some(session) = guard.as_ref() else {
            return Ok(None);
        };
        let missing = {
            let party = session.party.lock();
            party.local_source_id.is_none().then(|| party.source.clone())
        };
        if let Some(source) = missing {
            if let Some(found) = local_copy(&source, lookup)? {
                session.party.lock().local_source_id = Some(found);
            }
        }
        Ok(Some(session.party.lock().view()))
    }
}

/// A learner's own copy is the stored video with the party's content identity.
fn local_copy(source: &WatchTogetherSource, lookup: SourceLookup<'_>) -> Result<Option<String>, Failure> {
    Ok(lookup(&format!("video-{}", source.content_revision))?
        .filter(|record| record.media_revision == source.content_revision)
        .map(|record| record.id))
}

#[cfg(test)]
#[path = "watch_together_tests.rs"]
mod tests;
