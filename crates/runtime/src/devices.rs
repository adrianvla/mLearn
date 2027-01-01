//! A one-use local invitation. Discovery carries no credential or learner data.
use crate::{
    Runtime,
    changes::{Changes, Watched},
    device_files::{self, Files},
    execution::Failure,
};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use mlearn_core::{DeviceCommand, DeviceStatus, Response, Topic};
use mlearn_storage::{JournalEntry, StorageError, device_messages};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::{
    collections::HashMap,
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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

/// Goes up with every change to what devices say to each other. Two different ones refuse at once.
const EXCHANGE: u32 = 2;
const HELLO_BYTES: usize = 1024;
const NAME_CHARS: usize = 64;
const MINUTE_MS: i64 = 60_000;
/// A clock can be wrong by any amount; beyond a century the size says nothing more.
const MOST_MINUTES: i64 = 100 * 366 * 24 * 60;

/// The first sealed message each way. That it opens confirms the key.
#[derive(Serialize, Deserialize)]
struct Hello {
    exchange: u32,
    name: String,
    /// The sender's clock, in milliseconds.
    t: i64,
}

/// What a paired device last said about itself. It lives as long as the app runs.
#[derive(Clone)]
struct Told {
    name: String,
    clock_ahead: Option<i32>,
}
type Met = Arc<Mutex<HashMap<String, Told>>>;

impl Told {
    /// A key that fits opened the message, so what is not a greeting comes from another version.
    fn read(bytes: &[u8], now: i64) -> io::Result<Self> {
        if bytes.len() > HELLO_BYTES {
            return Err(invalid());
        }
        let hello: Hello = serde_json::from_slice(bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::Unsupported, error))?;
        if hello.exchange != EXCHANGE {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let name = readable(&hello.name);
        if name.is_empty() {
            return Err(invalid());
        }
        let most = MOST_MINUTES * MINUTE_MS;
        let ahead = hello.t.saturating_sub(now).clamp(-most, most);
        // Below a minute nobody answers on one device and then on the other.
        let clock_ahead = (ahead.abs() >= MINUTE_MS)
            .then(|| (ahead + ahead.signum() * MINUTE_MS / 2) / MINUTE_MS)
            .and_then(|minutes| i32::try_from(minutes).ok());
        Ok(Self { name, clock_ahead })
    }
}

fn readable(name: &str) -> String {
    let shown = name.chars().filter(|c| !c.is_control()).take(NAME_CHARS);
    shown.collect::<String>().trim().to_owned()
}

fn now_ms() -> io::Result<i64> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    i64::try_from(since.as_millis()).map_err(io::Error::other)
}

/// What the system calls this device.
fn system_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let given = if cfg!(target_os = "macos") {
            std::process::Command::new("/usr/sbin/scutil")
                .args(["--get", "ComputerName"])
                .output()
                .ok()
                .and_then(|out| String::from_utf8(out.stdout).ok())
        } else if cfg!(windows) {
            std::env::var("COMPUTERNAME").ok()
        } else if cfg!(target_os = "linux") {
            std::fs::read_to_string("/etc/hostname").ok()
        } else {
            None
        };
        let given = readable(&given.unwrap_or_default());
        if !given.is_empty() {
            given
        } else if cfg!(target_os = "ios") {
            "iPhone or iPad".into()
        } else if cfg!(target_os = "android") {
            "Android device".into()
        } else {
            "Computer".into()
        }
    })
}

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
        use mlearn_core::Failure::{NoPermission, NoSpace};
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => NoSpace.into(),
            io::ErrorKind::PermissionDenied => NoPermission.into(),
            _ => Self::Operation(error.to_string()),
        }
    }
}

// A fresh SPAKE2 exchange on every connection, including reconnects using
// the saved high-entropy credential. Disjoint nonce spaces for each direction.
pub(crate) struct Channel {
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
    pub(crate) async fn send(&mut self, mut bytes: Vec<u8>) -> io::Result<()> {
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
    pub(crate) async fn read(&mut self) -> io::Result<Vec<u8>> {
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

/// Brings the changes across and gives the connection back for the files.
async fn exchange(
    runtime: &Profile,
    met: &Met,
    mut socket: TcpStream,
    client: bool,
    peer: Option<String>,
    pin: Option<String>,
) -> io::Result<(Channel, String)> {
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
    let hello = Hello {
        exchange: EXCHANGE,
        name: system_name().to_owned(),
        t: now_ms()?,
    };
    channel.send(serde_json::to_vec(&hello)?).await?;
    let told = Told::read(&channel.read().await?, now_ms()?)?;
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
    met.lock().map_err(|_| invalid())?.insert(id.clone(), told);
    transfer(runtime, &mut channel, &id, client).await?;
    Ok((channel, id))
}

async fn transfer(
    runtime: &Profile,
    channel: &mut Channel,
    id: &str,
    client: bool,
) -> io::Result<()> {
    turn(runtime, channel, id, client).await?;
    turn(runtime, channel, id, !client).await?;
    let synced = profile(runtime)?.store.device_synced(id);
    synced.map_err(io::Error::other)
}

async fn turn(runtime: &Profile, channel: &mut Channel, id: &str, sending: bool) -> io::Result<()> {
    loop {
        if sending {
            let (end, batch) = profile(runtime)?
                .store
                .device_batch(id, false)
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
                .acknowledge_device(id, end)
                .map_err(io::Error::other)?;
        } else {
            let message = channel.read().await?;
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
    profile(runtime)?
        .store
        .receive_entry(peer, entry)
        .map_err(io::Error::other)
}

pub(crate) struct Devices {
    changes: Changes,
    invitation: Mutex<Option<Invitation>>,
    met: Met,
    files: Arc<Files>,
}
struct Invitation {
    port: u16,
    pin: Option<String>,
    cancel: tokio::sync::oneshot::Sender<()>,
    ended: Arc<Watched<bool>>,
    worker: std::thread::JoinHandle<io::Result<()>>,
}
/// Says that the invitation is over, however its worker ends.
struct Ending(Arc<Watched<bool>>);
impl Drop for Ending {
    fn drop(&mut self) {
        *self.0.lock() = true;
    }
}
impl Drop for Devices {
    fn drop(&mut self) {
        if let Ok(Some(invite)) = self.invitation.get_mut().map(Option::take) {
            let _ = invite.cancel.send(());
            let _ = invite.worker.join();
        }
        self.files.stop();
    }
}
fn network() -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}
fn refused(status: &mut DeviceStatus, error: &io::Error) {
    status.failed = true;
    status.other_version = error.kind() == io::ErrorKind::Unsupported;
}
impl Devices {
    pub(crate) fn new(changes: &Changes) -> Self {
        Self {
            changes: changes.clone(),
            invitation: Mutex::default(),
            met: Met::default(),
            files: Arc::default(),
        }
    }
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
        let mut slot = self.invitation.try_lock().map_err(|_| invalid())?;
        let mut status = DeviceStatus::default();
        if slot.as_ref().is_some_and(|i| *i.ended.lock()) {
            let ended = slot.take().ok_or_else(invalid)?.worker.join();
            if let Err(error) = ended.map_err(|_| invalid())? {
                refused(&mut status, &error);
            }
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
            DeviceCommand::Unpair { peer } => {
                let unpaired = profile(runtime)?.store.unpair_device(&peer);
                unpaired.map_err(io::Error::other)?;
                self.met.lock().map_err(|_| invalid())?.remove(&peer);
                self.files.end(&peer)?;
                device_files::forget(runtime, &peer)?;
            }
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
                let network = network()?;
                let done = network.block_on(async {
                    let socket = timeout(STEP, TcpStream::connect(addr)).await??;
                    exchange(runtime, &self.met, socket, true, peer, pin).await
                });
                let done = done.and_then(|(channel, id)| {
                    self.files.start(runtime, network, channel, id, true)
                });
                match done {
                    Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                        refused(&mut status, &error);
                    }
                    done => done?,
                }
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
                let met = Arc::clone(&self.met);
                let files = Arc::clone(&self.files);
                let ended = Arc::new(Watched::new(&self.changes, Topic::Devices, false));
                let ending = Ending(Arc::clone(&ended));
                let worker = std::thread::Builder::new().spawn(move || {
                    let _ending = ending;
                    let network = network()?;
                    let done = network.block_on(async {
                        let listener = tokio::net::TcpListener::from_std(listener)?;
                        let _beacon = advertise(port);
                        tokio::select! {
                            _ = stopped => Ok(None),
                            result = async {
                                let (socket,addr) = timeout(Duration::from_secs(120), listener.accept()).await??;
                                if !local(&addr) { return Err(invalid()); }
                                exchange(&runtime,&met,socket,false,peer,code).await.map(Some)
                            } => result
                        }
                    })?;
                    match done {
                        Some((channel, id)) => files.start(&runtime, network, channel, id, false),
                        None => Ok(()),
                    }
                })?;
                *slot = Some(Invitation {
                    port,
                    pin,
                    cancel,
                    ended,
                    worker,
                });
            }
        }
        if let Some(i) = slot.as_ref() {
            status.port = Some(i.port);
            status.address = Some(SocketAddr::new(lan_address(), i.port).to_string());
            status.pin.clone_from(&i.pin);
        }
        status.name = system_name().to_owned();
        status.peers = profile(runtime)?
            .store
            .device_peers()
            .map_err(io::Error::other)?;
        let met = self.met.lock().map_err(|_| invalid())?;
        for peer in &mut status.peers {
            if let Some(told) = met.get(&peer.id) {
                peer.name = Some(told.name.clone());
                peer.clock_ahead = told.clock_ahead;
            }
        }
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

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
