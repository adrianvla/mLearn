//! Optional relay route for paired devices: a mailbox per direction holding sealed messages. The
//! relay can drop any of them, so what was left there counts only when the other device has
//! confirmed it, through its own mailbox. The relay (tools/sync-relay.mjs) sees mailbox
//! identifiers and opaque blobs only; the mailbox identifier and key both derive from the pairing
//! secret it never learns.
use crate::devices::{Profile, invalid, profile, receive};
use base64::{Engine, engine::general_purpose::STANDARD};
use mlearn_storage::device_messages;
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
/// More than the largest entry needs, and less than a mailbox holds.
const MESSAGES: usize = 200;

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
    Held {
        #[serde(rename = "box")]
        mailbox: &'a str,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    Stored,
    Blobs { items: Vec<Item> },
    Acked,
    Held { count: u64 },
    Error { code: String },
}

#[derive(Deserialize)]
struct Item {
    seq: u64,
    blob: String,
}

/// What is sealed in one message.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Letter {
    /// The numbers of a run have no gaps, so a message that was lost shows.
    Changes {
        run: String,
        number: i64,
        entries: Vec<Value>,
    },
    /// Everything of this run up to this number has arrived.
    Received { run: String, through: i64 },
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
    fn seal(&self, letter: &Letter) -> io::Result<String> {
        let mut bytes = serde_json::to_vec(letter)?;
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

    fn open(&self, blob: &str) -> io::Result<Letter> {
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
        let letter = serde_json::from_slice(plain)?;
        match &letter {
            Letter::Changes { entries, .. } if entries.len() > BATCH_ENTRIES => Err(invalid()),
            Letter::Changes { .. } | Letter::Received { .. } => Ok(letter),
        }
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

/// Reads before it posts, so two full mailboxes empty each other.
fn exchange(runtime: &Profile, relay: &mut Relay, peer: &str) -> io::Result<()> {
    let (secret, joined) = profile(runtime)?
        .store
        .device_key(peer)
        .map_err(io::Error::other)?;
    let outbox = mailbox(&secret, joined)?;
    let inbox = mailbox(&secret, !joined)?;
    // Looked at first: what the other device takes out from here on may still be confirmed.
    let Reply::Held { count } = relay.call(&Request::Held {
        mailbox: &outbox.id,
    })?
    else {
        return Err(invalid());
    };
    let came = collect(runtime, relay, peer, &inbox)?;
    let receipt = {
        let store = &mut profile(runtime)?.store;
        if count == 0 {
            store.relay_lost(peer).map_err(io::Error::other)?;
        }
        if came {
            store.apply_held().map_err(io::Error::other)?;
            store.relay_receipt(peer).map_err(io::Error::other)?
        } else {
            None
        }
    };
    if let Some((run, through)) = receipt
        && !put(relay, &outbox, &Letter::Received { run, through })?
    {
        return Ok(());
    }
    if post(runtime, relay, peer, &outbox)? {
        profile(runtime)?
            .store
            .relay_posted_all(peer)
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// Whether changes came. What was read is stored before the relay may forget it.
fn collect(runtime: &Profile, relay: &mut Relay, peer: &str, inbox: &Mailbox) -> io::Result<bool> {
    let mut came = false;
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
            // One that cannot be read now never can be. It is not confirmed, so it is sent again.
            let Ok(letter) = inbox.open(&item.blob) else {
                eprintln!("An unreadable relay message was skipped");
                continue;
            };
            match letter {
                Letter::Changes {
                    run,
                    number,
                    entries,
                } => {
                    for value in &entries {
                        receive(runtime, peer, value)?;
                    }
                    let store = &profile(runtime)?.store;
                    let noted = store.relay_received(peer, &run, number);
                    noted.map_err(io::Error::other)?;
                    came = true;
                }
                Letter::Received { run, through } => {
                    let store = &profile(runtime)?.store;
                    let noted = store.relay_confirmed(peer, &run, through);
                    noted.map_err(io::Error::other)?;
                }
            }
        }
        clear(relay, inbox, last)?;
    }
    Ok(came)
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
fn put(relay: &mut Relay, outbox: &Mailbox, letter: &Letter) -> io::Result<bool> {
    match relay.call(&Request::Put {
        mailbox: &outbox.id,
        blob: outbox.seal(letter)?,
    })? {
        Reply::Stored => Ok(true),
        Reply::Error { .. } => Ok(false),
        Reply::Blobs { .. } | Reply::Acked | Reply::Held { .. } => Err(invalid()),
    }
}

/// Whether everything there is was posted.
fn post(runtime: &Profile, relay: &mut Relay, peer: &str, outbox: &Mailbox) -> io::Result<bool> {
    for _ in 0..ROUNDS {
        let (end, batch) = {
            let store = &profile(runtime)?.store;
            store.device_batch(peer, true).map_err(io::Error::other)?
        };
        if batch.is_empty() {
            return Ok(true);
        }
        let messages = device_messages(&batch).map_err(io::Error::other)?;
        if messages.len() > MESSAGES {
            return Err(io::Error::other("One change is too large for the relay"));
        }
        for message in messages {
            // Counted before it is posted: an interrupted post leaves a gap, never two messages
            // with one number.
            let (run, number) = profile(runtime)?
                .store
                .relay_number(peer)
                .map_err(io::Error::other)?;
            let letter = Letter::Changes {
                run,
                number,
                entries: serde_json::from_slice(&message)?,
            };
            if !put(relay, outbox, &letter)? {
                profile(runtime)?
                    .store
                    .relay_refused(peer)
                    .map_err(io::Error::other)?;
                return Ok(false);
            }
        }
        profile(runtime)?
            .store
            .relay_posted(peer, end)
            .map_err(io::Error::other)?;
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Runtime, native_test_profile::NativeTestProfile};
    use mlearn_language_host::CodePolicy;
    use mlearn_storage::JournalEntry;
    use serde_json::json;
    use std::{
        collections::HashMap,
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    type Boxes = Arc<Mutex<HashMap<String, Vec<(u64, String)>>>>;

    /// A relay that a test can make lose or damage what it holds.
    fn relay() -> (String, Boxes) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let boxes = Boxes::default();
        let held = Arc::clone(&boxes);
        std::thread::spawn(move || {
            let mut next = 0;
            for socket in listener.incoming() {
                let mut socket = socket.unwrap();
                for line in BufReader::new(socket.try_clone().unwrap()).lines() {
                    let Ok(line) = line else { break };
                    let request: Value = serde_json::from_str(&line).unwrap();
                    let mut held = held.lock().unwrap();
                    let items = held.entry(request["box"].to_string()).or_default();
                    let reply = match request["type"].as_str().unwrap() {
                        "put" => {
                            next += 1;
                            items.push((next, request["blob"].as_str().unwrap().into()));
                            json!({"type":"stored"})
                        }
                        "take" => {
                            let items = items.iter().take(BATCH_ENTRIES);
                            let items = items.map(|(seq, blob)| json!({"seq":seq,"blob":blob}));
                            json!({"type":"blobs","items":items.collect::<Vec<_>>()})
                        }
                        "held" => json!({"type":"held","count":items.len()}),
                        _ => {
                            items.retain(|item| item.0 > request["through"].as_u64().unwrap());
                            json!({"type":"acked"})
                        }
                    };
                    writeln!(socket, "{reply}").unwrap();
                }
            }
        });
        (address, boxes)
    }

    fn save(profile: &Profile, phrase: &str) -> String {
        let request = json!({"type":"create_material","command":{
            "commandId":phrase,"distinct":true,
            "content":{"packageId":"example.language","targetId":null,"packageRevision":null,
                "sense":null,"phrase":phrase,"sound":"","meaning":"","context":"","notes":"",
                "examples":[],"source":null,"attachments":[]}
        }});
        let reply = profile.lock().unwrap().execute(&request.to_string());
        let reply: Value = serde_json::from_str(&reply).unwrap();
        reply["outcome"]["material"]["id"].as_str().unwrap().into()
    }

    #[test]
    fn what_the_relay_lost_or_damaged_is_sent_again_until_it_is_confirmed() {
        let losses: [fn(&Boxes); 2] = [
            |boxes| boxes.lock().unwrap().clear(),
            |boxes| {
                let mut boxes = boxes.lock().unwrap();
                for (_, blob) in boxes.values_mut().flatten() {
                    *blob = "AAAA".into();
                }
            },
        ];
        for lose in losses {
            let root = NativeTestProfile::new();
            let other = NativeTestProfile::beside(&root);
            let secret = [5; 32];
            let peer = format!("{:x}", Sha256::digest(secret));
            let [a, b] = [(&root, false), (&other, true)].map(|(root, joined)| {
                let runtime = Runtime::open(root.path(), CodePolicy::MobileBundled, None, vec![]);
                let runtime = runtime.unwrap();
                runtime.store.pair_device(&peer, &secret, joined).unwrap();
                Arc::new(Mutex::new(runtime))
            });
            let synced = |profile: &Profile| {
                let peers = profile.lock().unwrap().store.device_peers().unwrap();
                peers[0].last_sync.is_some()
            };
            let has = |profile: &Profile, id: &str| {
                let id = mlearn_core::MaterialId(id.into());
                profile.lock().unwrap().store.material(&id).is_ok()
            };
            let (address, boxes) = relay();
            let first = save(&a, "first");
            sync(&a, &address).unwrap();
            assert!(!synced(&a), "posted counted as received");
            lose(&boxes);
            sync(&b, &address).unwrap();
            let second = save(&a, "second");
            sync(&a, &address).unwrap();
            sync(&b, &address).unwrap();
            assert!(has(&b, &first), "what was lost was never sent again");
            assert!(has(&b, &second));
            assert!(!synced(&a), "nothing was confirmed yet");
            sync(&a, &address).unwrap();
            assert!(synced(&a));
            // Everything is confirmed, so nothing is sent any more.
            sync(&b, &address).unwrap();
            sync(&a, &address).unwrap();
            assert!(boxes.lock().unwrap().values().all(Vec::is_empty));
        }
    }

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
        let letter = Letter::Changes {
            run: "run".into(),
            number: 1,
            entries: vec![serde_json::to_value(entry).unwrap()],
        };
        let blob = outbox.seal(&letter).unwrap();
        assert_eq!(mailbox(&secret, true).unwrap().open(&blob).unwrap(), letter);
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
