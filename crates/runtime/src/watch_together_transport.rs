//! Provider-neutral Watch Together transport. A transport moves the party protocol
//! below and nothing else: no media, subtitles, paths or learner data.
use mlearn_core::WatchTogetherSource;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::Duration;

const LINE_BYTES: u64 = 8192;
/// The relay pings well inside this window; silence beyond it is a lost connection.
const SILENCE: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub(crate) enum PeerMessage {
    Create {
        peer: String,
        token: String,
        source: WatchTogetherSource,
    },
    /// Also resumes the same seat after a reconnect: the token identifies it.
    Join {
        party: String,
        peer: String,
        token: String,
    },
    Playback {
        playing: bool,
        position_ms: u32,
        playback_rate: f64,
    },
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PartyPlayback {
    pub revision: u32,
    pub playing: bool,
    pub position_ms: u32,
    pub playback_rate: f64,
    /// How long ago the relay accepted this state.
    pub age_ms: u32,
    pub from: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub(crate) enum RelayMessage {
    Joined {
        party: String,
        source: WatchTogetherSource,
        participants: u32,
        playback: Option<PartyPlayback>,
    },
    Participants {
        count: u32,
    },
    Playback(PartyPlayback),
    Ping,
    Error {
        code: String,
    },
}

pub(crate) trait Outbox: Send {
    fn send(&mut self, message: &PeerMessage) -> io::Result<()>;
    /// Ends the connection; a blocked `Inbox::next` returns an error.
    fn close(&mut self);
}

pub(crate) trait Inbox: Send {
    fn next(&mut self) -> io::Result<RelayMessage>;
}

pub(crate) trait Transport: Send + Sync {
    fn connect(&self) -> io::Result<(Box<dyn Outbox>, Box<dyn Inbox>)>;
}

/// Development and test relay: JSON lines over TCP (see tools/watch-relay.mjs).
pub(crate) struct LineRelay {
    address: String,
}

impl LineRelay {
    /// The relay a host configured for this process, if any. No product relay exists.
    pub(crate) fn configured() -> Option<Self> {
        let address = std::env::var("MLEARN_WATCH_TOGETHER_RELAY").ok()?;
        (!address.trim().is_empty()).then(|| Self {
            address: address.trim().to_owned(),
        })
    }
}

struct LineOutbox(TcpStream);
struct LineInbox(BufReader<TcpStream>);

impl Outbox for LineOutbox {
    fn send(&mut self, message: &PeerMessage) -> io::Result<()> {
        let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
        line.push(b'\n');
        self.0.write_all(&line)
    }
    fn close(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Inbox for LineInbox {
    fn next(&mut self) -> io::Result<RelayMessage> {
        let mut line = String::new();
        let read = self.0.by_ref().take(LINE_BYTES).read_line(&mut line)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if !line.ends_with('\n') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "relay line exceeds its bound",
            ));
        }
        serde_json::from_str(&line).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }
}

impl Transport for LineRelay {
    fn connect(&self) -> io::Result<(Box<dyn Outbox>, Box<dyn Inbox>)> {
        let address = self
            .address
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?;
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(SILENCE))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.set_nodelay(true)?;
        let reader = stream.try_clone()?;
        Ok((Box::new(LineOutbox(stream)), Box::new(LineInbox(BufReader::new(reader)))))
    }
}
