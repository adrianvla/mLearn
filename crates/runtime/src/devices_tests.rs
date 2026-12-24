use super::*;
use crate::native_test_profile::NativeTestProfile;
use mlearn_language_host::CodePolicy;
use rusqlite::Connection;
use std::{path::Path, sync::mpsc, thread};

const PIN: &str = "12345678";

fn open(root: &Path) -> Profile {
    let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, vec![]);
    Arc::new(Mutex::new(runtime.unwrap()))
}

/// The other end of a connection with the right PIN that says `first` where a greeting belongs.
fn other_device(first: Vec<u8>) -> (String, mpsc::Receiver<bool>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (ended, end) = mpsc::channel();
    thread::spawn(move || {
        let left = network().unwrap().block_on(async {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let (mut socket, _) = listener.accept().await?;
            let (state, hello) = Spake2::<Ed25519Group>::start_b(
                &Password::new(PIN),
                &Identity::new(b"mlearn-client-v1"),
                &Identity::new(b"mlearn-host-v1"),
            );
            socket.write_all(&hello).await?;
            let mut remote = vec![0; hello.len()];
            socket.read_exact(&mut remote).await?;
            let session = state.finish(&remote).map_err(|_| invalid())?;
            let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &session);
            let mut channel = Channel {
                socket,
                key: aead::LessSafeKey::new(key.map_err(|_| invalid())?),
                outgoing: 0,
                incoming: 1,
            };
            channel.send(first).await?;
            channel.read().await?;
            // From here on it has nothing to give and takes everything.
            loop {
                let message = channel.read().await?;
                channel.send(b"saved".to_vec()).await?;
                if message == b"[]" {
                    break;
                }
            }
            channel.send(b"[]".to_vec()).await?;
            channel.read().await
        });
        ended.send(left.is_err()).unwrap();
    });
    (address, end)
}

fn connect(profile: &Profile, address: String) -> io::Result<DeviceStatus> {
    Devices::default().handle(
        profile,
        DeviceCommand::Connect {
            address,
            peer: None,
            pin: Some(PIN.into()),
        },
    )
}

#[test]
fn another_version_is_refused_at_once_with_its_own_reason_and_nothing_is_paired() {
    let root = NativeTestProfile::new();
    let profile = open(root.path());
    // What devices said before the greeting had a name and a clock.
    let (address, end) = other_device(b"confirm".to_vec());
    let status = connect(&profile, address).unwrap();
    assert!(status.failed && status.other_version);
    assert!(status.peers.is_empty());
    assert!(
        end.recv_timeout(Duration::from_secs(10)).unwrap(),
        "the other device is let go instead of waiting"
    );
}

#[test]
fn a_greeting_above_its_bound_is_refused_before_it_is_read() {
    let root = NativeTestProfile::new();
    let profile = open(root.path());
    let name = "x".repeat(HELLO_BYTES);
    let whole = serde_json::to_vec(&Hello { name, t: 0 }).unwrap();
    assert_eq!(
        Told::read(&whole, 0).err().map(|error| error.kind()),
        Some(io::ErrorKind::InvalidData)
    );
    let (address, _end) = other_device(whole);
    assert!(connect(&profile, address).is_err());
    assert!(
        profile
            .lock()
            .unwrap()
            .store
            .device_peers()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_greeting_gives_a_readable_name_and_a_clock_only_when_it_is_off() {
    let told = |name: &str, t: i64| {
        let hello = Hello {
            name: name.into(),
            t,
        };
        Told::read(&serde_json::to_vec(&hello).unwrap(), 0)
            .map(|told| (told.name, told.clock_ahead))
    };
    assert_eq!(
        told(" Pho\nne ", 8_100_000).unwrap(),
        ("Phone".into(), Some(135))
    );
    assert_eq!(told("Phone", 8_099_990).unwrap().1, Some(135));
    assert_eq!(told("Phone", -59_999).unwrap(), ("Phone".into(), None));
    assert!(
        told("Phone", i64::MIN)
            .unwrap()
            .1
            .is_some_and(|ahead| ahead < 0)
    );
    assert_eq!(told(&"x".repeat(65), 0).unwrap().0.len(), 64);
    assert!(told("\n ", 0).is_err());
}

fn stored(root: &Path) -> (u32, Vec<String>, u32) {
    let db = Connection::open(root.join("profile.sqlite3")).unwrap();
    let mut tables = db
        .prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name")
        .unwrap();
    let tables = tables
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    (
        db.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap(),
        tables,
        db.query_row("SELECT count(*) FROM event", [], |r| r.get(0))
            .unwrap(),
    )
}

#[test]
fn names_are_shown_after_a_sync_and_leave_nothing_in_the_profile() {
    let root = NativeTestProfile::new();
    let profile = open(root.path());
    let before = stored(root.path());
    let hello = Hello {
        name: "Phone".into(),
        t: now_ms().unwrap() + 135 * MINUTE_MS,
    };
    let (address, _end) = other_device(serde_json::to_vec(&hello).unwrap());
    let devices = Devices::default();
    let command = DeviceCommand::Connect {
        address,
        peer: None,
        pin: Some(PIN.into()),
    };
    let status = devices.handle(&profile, command).unwrap();
    assert!(!status.failed && !status.other_version);
    assert_eq!(status.peers[0].name.as_deref(), Some("Phone"));
    assert_eq!(status.peers[0].clock_ahead, Some(135));
    assert_eq!(stored(root.path()), before);
    // The app starts again: the device is still paired, and says who it is with the next sync.
    let restarted = Devices::default().handle(&profile, DeviceCommand::Status);
    let [peer] = &restarted.unwrap().peers[..] else {
        panic!("one device is paired")
    };
    assert_eq!((&peer.name, peer.clock_ahead), (&None, None));
    assert!(peer.last_sync.is_some());
}
