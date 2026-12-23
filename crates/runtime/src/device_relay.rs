//! Optional relay route for paired devices: a mailbox per direction holding sealed journal
//! batches. The relay (tools/sync-relay.mjs) sees mailbox identifiers and opaque blobs only;
//! the mailbox identifier and key both derive from the pairing secret it never learns.
use crate::devices::{Profile, admit_held_claims, invalid, profile, receive};
use base64::{Engine, engine::general_purpose::STANDARD};
use mlearn_storage::{device_message_current, device_messages};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const LINE_BYTES: u64 = 512 * 1024;
const ROUNDS: usize = 64;
const BATCH_ENTRIES: usize = 16;
const RATE_RETRIES: usize = 5;
/// An entry in more messages than this does not fit a mailbox. The direct route, which keeps its
/// own position, carries it.
const MESSAGES: usize = 200;
/// The largest number the relay accepts: every message of a mailbox.
const ALL: u64 = (1 << 53) - 1;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request<'a> {
    Put {
        #[serde(rename = "box")]
        mailbox: &'a str,
        blob: String,
    },
    Take {
        #[serde(rename = "box")]
        mailbox: &'a str,
    },
    Ack {
        #[serde(rename = "box")]
        mailbox: &'a str,
        through: u64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    Stored,
    Blobs { items: Vec<Item> },
    Acked,
    Error { code: String },
}

#[derive(Deserialize)]
struct Item {
    seq: u64,
    blob: String,
}

struct Relay {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Relay {
    fn connect(address: &str) -> io::Result<Self> {
        let addr = address
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        Ok(Self {
            reader: BufReader::new(stream.try_clone()?),
            writer: stream,
        })
    }

    fn call(&mut self, request: &Request<'_>) -> io::Result<Reply> {
        let mut line = serde_json::to_vec(request)?;
        line.push(b'\n');
        for _ in 0..RATE_RETRIES {
            self.writer.write_all(&line)?;
            let mut reply = String::new();
            let read = (&mut self.reader).take(LINE_BYTES).read_line(&mut reply)?;
            if read == 0 || !reply.ends_with('\n') {
                return Err(invalid());
            }
            match serde_json::from_str(&reply)? {
                // The relay counts requests per second.
                Reply::Error { code } if code == "rate_limited" => {
                    std::thread::sleep(Duration::from_secs(1));
                }
                Reply::Error { code } if code != "full" => return Err(invalid()),
                reply => return Ok(reply),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

struct Mailbox {
    id: String,
    key: aead::LessSafeKey,
}

fn mailbox(secret: &[u8], joined: bool) -> io::Result<Mailbox> {
    let derive = |label: &[u8]| {
        Sha256::new()
            .chain_update(label)
            .chain_update(secret)
            .chain_update([u8::from(joined)])
            .finalize()
    };
    let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &derive(b"mlearn-mailbox-key-v1"))
        .map_err(|_| invalid())?;
    Ok(Mailbox {
        id: format!("{:x}", derive(b"mlearn-mailbox-v1")),
        key: aead::LessSafeKey::new(key),
    })
}

impl Mailbox {
    // Random 96-bit nonces; the mailbox identifier is bound as associated data so a
    // blob cannot be moved to the other direction.
    fn seal(&self, mut bytes: Vec<u8>) -> io::Result<String> {
        let mut nonce = [0; 12];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| invalid())?;
        self.key
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(self.id.as_bytes()),
                &mut bytes,
            )
            .map_err(|_| invalid())?;
        Ok(STANDARD.encode([nonce.as_slice(), bytes.as_slice()].concat()))
    }

    fn open(&self, blob: &str) -> io::Result<(Vec<Value>, bool)> {
        let mut bytes = STANDARD.decode(blob).map_err(|_| invalid())?;
        if bytes.len() < 12 + aead::CHACHA20_POLY1305.tag_len() {
            return Err(invalid());
        }
        let (nonce, sealed) = bytes.split_at_mut(12);
        let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| invalid())?;
        let plain = self
            .key
            .open_in_place(nonce, aead::Aad::from(self.id.as_bytes()), sealed)
            .map_err(|_| invalid())?;
        let batch: Vec<Value> = serde_json::from_slice(plain)?;
        if batch.len() > BATCH_ENTRIES {
            return Err(invalid());
        }
        Ok((batch, device_message_current(plain)))
    }
}

pub(crate) fn sync(runtime: &Profile, address: &str) -> io::Result<()> {
    let peers = profile(runtime)?
        .store
        .device_peers()
        .map_err(io::Error::other)?;
    let mut relay = Relay::connect(address)?;
    // One device's trouble never keeps the others from syncing.
    let mut outcome = Ok(());
    for peer in peers {
        if let Err(error) = exchange(runtime, &mut relay, &peer.id) {
            outcome = Err(error);
        }
    }
    outcome
}

/// Reads before it posts, so two full mailboxes empty each other and a peer's version is known.
fn exchange(runtime: &Profile, relay: &mut Relay, peer: &str) -> io::Result<()> {
    let (secret, joined) = profile(runtime)?
        .store
        .device_key(peer)
        .map_err(io::Error::other)?;
    let outbox = mailbox(&secret, joined)?;
    let inbox = mailbox(&secret, !joined)?;
    collect(runtime, relay, peer, &inbox)?;
    admit_held_claims(runtime)?;
    if post(runtime, relay, peer, &outbox)? {
        profile(runtime)?
            .store
            .device_synced(peer)
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn collect(runtime: &Profile, relay: &mut Relay, peer: &str, inbox: &Mailbox) -> io::Result<()> {
    for _ in 0..ROUNDS {
        let Reply::Blobs { items } = relay.call(&Request::Take { mailbox: &inbox.id })? else {
            return Err(invalid());
        };
        let Some(last) = items.last().map(|item| item.seq) else {
            break;
        };
        if items.len() > BATCH_ENTRIES {
            return Err(invalid());
        }
        for item in &items {
            // One that cannot be read now never can be. The direct route has its own position and
            // brings what was in it.
            let Ok((batch, current)) = inbox.open(&item.blob) else {
                eprintln!("An unreadable relay message was skipped");
                continue;
            };
            for value in &batch {
                receive(runtime, peer, value)?;
            }
            profile(runtime)?
                .store
                .set_device_current(peer, current)
                .map_err(io::Error::other)?;
        }
        clear(relay, inbox, last)?;
    }
    Ok(())
}

fn clear(relay: &mut Relay, mailbox: &Mailbox, through: u64) -> io::Result<()> {
    let Reply::Acked = relay.call(&Request::Ack {
        mailbox: &mailbox.id,
        through,
    })?
    else {
        return Err(invalid());
    };
    Ok(())
}

/// False when the mailbox is full: the other device has to read it first.
fn post(runtime: &Profile, relay: &mut Relay, peer: &str, outbox: &Mailbox) -> io::Result<bool> {
    let restart = profile(runtime)?
        .store
        .relay_restarts(peer)
        .map_err(io::Error::other)?;
    if restart {
        clear(relay, outbox, ALL)?;
        profile(runtime)?
            .store
            .restart_relay(peer)
            .map_err(io::Error::other)?;
    }
    for _ in 0..ROUNDS {
        let (end, batch) = {
            let store = &profile(runtime)?.store;
            let current = store.device_current(peer).map_err(io::Error::other)?;
            store
                .device_batch(peer, true, current)
                .map_err(io::Error::other)?
        };
        if batch.is_empty() {
            break;
        }
        let messages = device_messages(&batch).map_err(io::Error::other)?;
        if messages.len() <= MESSAGES {
            for message in messages {
                let blob = outbox.seal(message)?;
                match relay.call(&Request::Put {
                    mailbox: &outbox.id,
                    blob,
                })? {
                    Reply::Stored => {}
                    Reply::Error { .. } => return Ok(false),
                    _ => return Err(invalid()),
                }
            }
        }
        profile(runtime)?
            .store
            .acknowledge_device(peer, end, true)
            .map_err(io::Error::other)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_storage::JournalEntry;

    #[test]
    fn sealed_batches_open_only_in_their_own_direction_and_unmodified() {
        let secret = [7; 32];
        let (outbox, inbox) = (
            mailbox(&secret, true).unwrap(),
            mailbox(&secret, false).unwrap(),
        );
        assert_ne!(outbox.id, inbox.id);
        let entry: JournalEntry = serde_json::from_value(serde_json::json!({
            "kind": "material_remove", "commandId": "remove", "payload": {"id": "material-1"}, "clock": 3,
        }))
        .unwrap();
        let blob = outbox.seal(serde_json::to_vec(&[&entry]).unwrap()).unwrap();
        assert_eq!(
            mailbox(&secret, true).unwrap().open(&blob).unwrap(),
            (vec![serde_json::to_value(entry).unwrap()], false)
        );
        assert!(inbox.open(&blob).is_err(), "opened in the other direction");
        assert!(
            mailbox(&[8; 32], true).unwrap().open(&blob).is_err(),
            "opened without the pairing secret"
        );
        let mut bytes = STANDARD.decode(&blob).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        assert!(
            outbox.open(&STANDARD.encode(bytes)).is_err(),
            "accepted a modified blob"
        );
    }
}
