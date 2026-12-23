//! A one-use local invitation. Discovery carries no credential or learner data.
use crate::{Runtime, execution::Failure};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use mlearn_core::{DeviceCommand, DeviceConflictReason, DeviceStatus, Response};
use mlearn_storage::{
    EntryKind, JournalEntry, StorageError, device_message_current, device_messages,
};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const SERVICE: &str = "_mlearn-sync._tcp.local.";
const SOFT_PEER_LIMIT: usize = 5;
/// The longest wait for one message. A first sync of a long history has many of them.
const STEP: Duration = Duration::from_secs(30);
pub(crate) type Profile = Arc<Mutex<Runtime>>;

struct Beacon(ServiceDaemon, Option<String>);
impl Drop for Beacon {
    // Withdraw the advertisement (a goodbye record) before stopping; otherwise peers keep
    // listing a closed invitation until their cache expires.
    fn drop(&mut self) {
        if let Some(name) = &self.1
            && let Ok(done) = self.0.unregister(name)
        {
            let _ = done.recv_timeout(Duration::from_secs(1));
        }
        let _ = self.0.shutdown();
    }
}
fn advertise(port: u16) -> Option<Beacon> {
    let name = format!("mlearn-{port}");
    let info = ServiceInfo::new(SERVICE, &name, &format!("{name}.local."), "", port, None).ok()?;
    let beacon = Beacon(
        ServiceDaemon::new().ok()?,
        Some(info.get_fullname().to_owned()),
    );
    beacon.0.register(info.enable_addr_auto()).ok()?;
    Some(beacon)
}
fn local(addr: &SocketAddr) -> bool {
    matches!(addr, SocketAddr::V4(a) if a.port() >= 1024 && (a.ip().is_private() || a.ip().is_loopback() || a.ip().is_link_local()))
}
// The interface of the default route; connecting a UDP socket sends nothing.
fn lan_address() -> std::net::IpAddr {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket
                .connect("192.0.2.1:9")
                .and_then(|()| socket.local_addr())
        })
        .map(|addr| addr.ip())
        .ok()
        .filter(|ip| local(&SocketAddr::new(*ip, 1024)))
        .unwrap_or(std::net::Ipv4Addr::LOCALHOST.into())
}
fn discover() -> io::Result<Vec<String>> {
    let daemon = Beacon(ServiceDaemon::new().map_err(io::Error::other)?, None);
    let events = daemon.0.browse(SERVICE).map_err(io::Error::other)?;
    let until = Instant::now() + Duration::from_secs(2);
    let mut nearby = Vec::new();
    while Instant::now() < until && nearby.len() < 16 {
        let Ok(event) = events.recv_timeout(until.saturating_duration_since(Instant::now())) else {
            break;
        };
        if let ServiceEvent::ServiceResolved(info) = event {
            for ip in info.get_addresses() {
                let addr = SocketAddr::new(*ip, info.get_port());
                if local(&addr) && !nearby.contains(&addr.to_string()) && nearby.len() < 16 {
                    nearby.push(addr.to_string());
                }
            }
        }
    }
    Ok(nearby)
}

pub(crate) fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Device exchange rejected")
}
pub(crate) fn profile(runtime: &Profile) -> io::Result<std::sync::MutexGuard<'_, Runtime>> {
    runtime.lock().map_err(|_| invalid())
}
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Operation(error.to_string())
    }
}

// A fresh SPAKE2 exchange on every connection, including reconnects using
// the saved high-entropy credential. Disjoint nonce spaces for each direction.
struct Channel {
    socket: TcpStream,
    key: aead::LessSafeKey,
    outgoing: u64,
    incoming: u64,
}
impl Channel {
    fn nonce(counter: &mut u64) -> aead::Nonce {
        let mut bytes = [0; 12];
        bytes[4..].copy_from_slice(&counter.to_be_bytes());
        *counter += 2;
        aead::Nonce::assume_unique_for_key(bytes)
    }
    async fn send(&mut self, mut bytes: Vec<u8>) -> io::Result<()> {
        self.key
            .seal_in_place_append_tag(
                Self::nonce(&mut self.outgoing),
                aead::Aad::empty(),
                &mut bytes,
            )
            .map_err(|_| invalid())?;
        if bytes.len() > 262144 {
            return Err(invalid());
        }
        timeout(STEP, async {
            self.socket.write_u32(bytes.len() as u32).await?;
            self.socket.write_all(&bytes).await
        })
        .await?
    }
    async fn read(&mut self) -> io::Result<Vec<u8>> {
        let mut bytes = timeout(STEP, async {
            let length = self.socket.read_u32().await?;
            if !(16..=262144).contains(&length) {
                return Err(invalid());
            }
            let mut bytes = vec![0; length as usize];
            self.socket.read_exact(&mut bytes).await?;
            Ok(bytes)
        })
        .await??;
        let n = self
            .key
            .open_in_place(
                Self::nonce(&mut self.incoming),
                aead::Aad::empty(),
                &mut bytes,
            )
            .map_err(|_| invalid())?
            .len();
        bytes.truncate(n);
        Ok(bytes)
    }
}

async fn exchange(
    runtime: &Profile,
    mut socket: TcpStream,
    client: bool,
    peer: Option<String>,
    pin: Option<String>,
) -> io::Result<()> {
    let password = match (&peer, pin) {
        (Some(id), None) => {
            profile(runtime)?
                .store
                .device_key(id)
                .map_err(io::Error::other)?
                .0
        }
        (None, Some(code)) if code.len() == 8 && code.bytes().all(|c| c.is_ascii_digit()) => {
            code.into_bytes()
        }
        _ => return Err(invalid()),
    };
    let password = Password::new(&password);
    let a = Identity::new(b"mlearn-client-v1");
    let b = Identity::new(b"mlearn-host-v1");
    let (state, hello) = if client {
        Spake2::<Ed25519Group>::start_a(&password, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_b(&password, &a, &b)
    };
    let mut remote = vec![0; hello.len()];
    timeout(STEP, async {
        socket.write_all(&hello).await?;
        socket.read_exact(&mut remote).await
    })
    .await??;
    let session = state.finish(&remote).map_err(|_| invalid())?;
    let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &session).map_err(|_| invalid())?;
    let mut channel = Channel {
        socket,
        key: aead::LessSafeKey::new(key),
        outgoing: client as u64,
        incoming: (!client) as u64,
    };
    channel.send(b"confirm".to_vec()).await?;
    if channel.read().await? != b"confirm" {
        return Err(invalid());
    }
    let id = if let Some(id) = peer {
        id
    } else {
        let secret = Sha256::new()
            .chain_update(b"mlearn-pair-v1")
            .chain_update(session)
            .finalize();
        let id = format!("{:x}", Sha256::digest(secret));
        profile(runtime)?
            .store
            .pair_device(&id, &secret, client)
            .map_err(io::Error::other)?;
        id
    };
    transfer(runtime, &mut channel, &id, client).await
}

async fn transfer(
    runtime: &Profile,
    channel: &mut Channel,
    id: &str,
    client: bool,
) -> io::Result<()> {
    let mut current = false;
    turn(runtime, channel, id, client, &mut current).await?;
    turn(runtime, channel, id, !client, &mut current).await?;
    // The connecting device spoke before it knew the other's version. Between two current
    // devices it now sends what it withheld.
    if current {
        turn(runtime, channel, id, client, &mut current).await?;
    }
    admit_held_claims(runtime)?;
    let store = &mut profile(runtime)?.store;
    store
        .set_device_current(id, current)
        .map_err(io::Error::other)?;
    store.device_synced(id).map_err(io::Error::other)
}

async fn turn(
    runtime: &Profile,
    channel: &mut Channel,
    id: &str,
    sending: bool,
    current: &mut bool,
) -> io::Result<()> {
    loop {
        if sending {
            let (end, batch) = profile(runtime)?
                .store
                .device_batch(id, false, *current)
                .map_err(io::Error::other)?;
            for message in device_messages(&batch).map_err(io::Error::other)? {
                channel.send(message).await?;
                if channel.read().await? != b"saved" {
                    return Err(invalid());
                }
            }
            if batch.is_empty() {
                return Ok(());
            }
            profile(runtime)?
                .store
                .acknowledge_device(id, end, false)
                .map_err(io::Error::other)?;
        } else {
            let message = channel.read().await?;
            *current = device_message_current(&message);
            let batch: Vec<Value> = serde_json::from_slice(&message)?;
            if batch.len() > 16 {
                return Err(invalid());
            }
            for value in &batch {
                receive(runtime, id, value)?;
            }
            channel.send(b"saved".to_vec()).await?;
            if batch.is_empty() {
                return Ok(());
            }
        }
    }
}

pub(crate) fn receive(runtime: &Profile, peer: &str, value: &Value) -> io::Result<()> {
    if value["kind"] != "piece" {
        return admit(runtime, peer, value);
    }
    let received = profile(runtime)?.store.receive_piece(peer, value);
    let joined = match received {
        Ok(joined) => joined,
        // A piece that fits nothing is kept like any other change this device cannot read.
        Err(StorageError::Invalid(_) | StorageError::Json(_)) => {
            return profile(runtime)?
                .store
                .hold_unknown(peer, value)
                .map_err(io::Error::other);
        }
        Err(error) => return Err(io::Error::other(error)),
    };
    if let Some((id, entry)) = joined {
        admit(runtime, peer, &entry)?;
        profile(runtime)?
            .store
            .forget_pieces(peer, &id)
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn admit(runtime: &Profile, peer: &str, value: &Value) -> io::Result<()> {
    let Ok(entry) = &serde_json::from_value::<JournalEntry>(value.clone()) else {
        return profile(runtime)?
            .store
            .hold_unknown(peer, value)
            .map_err(io::Error::other);
    };
    if profile(runtime)?
        .store
        .device_known(entry)
        .map_err(io::Error::other)?
    {
        return Ok(());
    }
    if entry.kind != EntryKind::Claim {
        return profile(runtime)?
            .store
            .receive_entry(peer, entry)
            .map_err(io::Error::other);
    }
    match admit_claim(runtime, peer, entry) {
        Ok(()) => Ok(()),
        Err(_) => profile(runtime)?
            .store
            .hold_entry(peer, entry, DeviceConflictReason::Unavailable)
            .map_err(io::Error::other),
    }
}

/// A received claim names a target its package must still declare, as a local claim does.
fn admit_claim(runtime: &Profile, peer: &str, entry: &JournalEntry) -> Result<(), Failure> {
    use crate::guest::{GuestWork, LanguageAction, Prepared};
    let change = entry
        .claim()
        .map_err(|error| Failure::Operation(error.to_string()))?;
    let gate = Arc::clone(&profile(runtime)?.guest);
    let _admission = gate.lock().map_err(|_| invalid())?;
    let Prepared::Work(mut work) =
        profile(runtime)?.prepare(mlearn_core::Request::ChangeClaim { change }, 0)?
    else {
        return Err(Failure::Operation("Claim was not prepared".into()));
    };
    if let GuestWork::Language(language) = &mut work
        && let LanguageAction::Claim(_, origin) = &mut language.action
    {
        *origin = Some((entry.clock, peer.to_owned()));
    }
    let mut output = work.run()?;
    profile(runtime)?.complete(&work, &mut output).map(drop)
}

/// Admits the known words that waited for a language; the others stay kept and listed.
pub(crate) fn admit_held_claims(runtime: &Profile) -> io::Result<()> {
    let held = {
        let runtime = profile(runtime)?;
        let mut held = runtime.store.held_claims().map_err(io::Error::other)?;
        held.retain(|(_, _, entry)| {
            entry
                .claim()
                .is_ok_and(|change| runtime.installed.contains_key(&change.key.package_id))
        });
        held
    };
    for (sequence, peer, entry) in held {
        if admit_claim(runtime, &peer, &entry).is_ok() {
            profile(runtime)?
                .store
                .release_held(sequence)
                .map_err(io::Error::other)?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Devices(Mutex<Option<Invitation>>);
struct Invitation {
    port: u16,
    pin: Option<String>,
    cancel: tokio::sync::oneshot::Sender<()>,
    worker: std::thread::JoinHandle<io::Result<()>>,
}
impl Drop for Devices {
    fn drop(&mut self) {
        if let Ok(Some(invite)) = self.0.get_mut().map(Option::take) {
            let _ = invite.cancel.send(());
            let _ = invite.worker.join();
        }
    }
}
fn network() -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}
impl Devices {
    pub(crate) fn execute(
        &self,
        runtime: &Profile,
        command: DeviceCommand,
    ) -> Result<Response, Failure> {
        self.handle(runtime, command)
            .map(|status| Response::Devices { status })
            .map_err(|_| {
                Failure::Operation(
                    "Device connection failed. Check both devices and try again.".into(),
                )
            })
    }
    fn handle(&self, runtime: &Profile, command: DeviceCommand) -> io::Result<DeviceStatus> {
        let mut slot = self.0.try_lock().map_err(|_| invalid())?;
        let mut status = DeviceStatus::default();
        if slot.as_ref().is_some_and(|i| i.worker.is_finished()) {
            status.failed = slot
                .take()
                .ok_or_else(invalid)?
                .worker
                .join()
                .map_err(|_| invalid())?
                .is_err();
        }
        match command {
            DeviceCommand::Status => {}
            DeviceCommand::Cancel => {
                if let Some(i) = slot.take() {
                    let _ = i.cancel.send(());
                    let _ = i.worker.join();
                }
            }
            _ if slot.is_some() => return Err(invalid()),
            DeviceCommand::Discover => status.nearby = discover()?,
            DeviceCommand::Unpair { peer } => profile(runtime)?
                .store
                .unpair_device(&peer)
                .map_err(io::Error::other)?,
            DeviceCommand::SetRelay { address } => {
                let address = address
                    .map(|a| a.trim().to_owned())
                    .filter(|a| !a.is_empty());
                if address
                    .as_ref()
                    .is_some_and(|a| a.len() > 256 || !a.contains(':'))
                {
                    return Err(invalid());
                }
                profile(runtime)?
                    .store
                    .set_device_relay(address.as_deref())
                    .map_err(io::Error::other)?;
            }
            DeviceCommand::RelaySync => {
                let address = profile(runtime)?
                    .store
                    .device_relay()
                    .map_err(io::Error::other)?
                    .ok_or_else(invalid)?;
                crate::device_relay::sync(runtime, &address)?;
            }
            DeviceCommand::Connect { address, pin, peer } => {
                let addr = address.parse::<SocketAddr>().map_err(io::Error::other)?;
                if !local(&addr) {
                    return Err(invalid());
                }
                network()?.block_on(async {
                    let socket = timeout(STEP, TcpStream::connect(addr)).await??;
                    exchange(runtime, socket, true, peer, pin).await
                })?;
            }
            DeviceCommand::Receive { peer } => {
                let listener = std::net::TcpListener::bind("0.0.0.0:0")?;
                listener.set_nonblocking(true)?;
                let port = listener.local_addr()?.port();
                let pin = if peer.is_none() {
                    let mut random = [0; 4];
                    SystemRandom::new()
                        .fill(&mut random)
                        .map_err(|_| invalid())?;
                    Some(format!("{:08}", u32::from_be_bytes(random) % 100000000))
                } else {
                    None
                };
                let code = pin.clone();
                let (cancel, stopped) = tokio::sync::oneshot::channel();
                let runtime = Arc::clone(runtime);
                let worker = std::thread::Builder::new().spawn(move || network()?.block_on(async {
                    let listener = tokio::net::TcpListener::from_std(listener)?;
                    let _beacon = advertise(port);
                    tokio::select! {
                        _ = stopped => Ok(()),
                        result = async {
                            let (socket,addr) = timeout(Duration::from_secs(120), listener.accept()).await??;
                            if !local(&addr) { return Err(invalid()); }
                            exchange(&runtime,socket,false,peer,code).await
                        } => result
                    }
                }))?;
                *slot = Some(Invitation {
                    port,
                    pin,
                    cancel,
                    worker,
                });
            }
        }
        if let Some(i) = slot.as_ref() {
            status.port = Some(i.port);
            status.address = Some(SocketAddr::new(lan_address(), i.port).to_string());
            status.pin.clone_from(&i.pin);
        }
        status.peers = profile(runtime)?
            .store
            .device_peers()
            .map_err(io::Error::other)?;
        status.relay = profile(runtime)?
            .store
            .device_relay()
            .map_err(io::Error::other)?;
        status.conflicts = profile(runtime)?
            .store
            .device_conflicts()
            .map_err(io::Error::other)?;
        status.warn_limit = status.peers.len() > SOFT_PEER_LIMIT;
        Ok(status)
    }
}
