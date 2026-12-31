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
    Devices::new(&Changes::default()).handle(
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
    // What devices said before the greeting had a name and a clock, and before it had a number.
    for before in [&b"confirm"[..], br#"{"name":"Phone","t":0}"#] {
        let (address, end) = other_device(before.to_vec());
        let status = connect(&profile, address).unwrap();
        assert!(status.failed && status.other_version);
        assert!(status.peers.is_empty());
        assert!(
            end.recv_timeout(Duration::from_secs(10)).unwrap(),
            "the other device is let go instead of waiting"
        );
    }
}

#[test]
fn a_greeting_above_its_bound_is_refused_before_it_is_read() {
    let root = NativeTestProfile::new();
    let profile = open(root.path());
    let name = "x".repeat(HELLO_BYTES);
    let whole = serde_json::to_vec(&Hello {
        exchange: EXCHANGE,
        name,
        t: 0,
    })
    .unwrap();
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
            exchange: EXCHANGE,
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
        exchange: EXCHANGE,
        name: "Phone".into(),
        t: now_ms().unwrap() + 135 * MINUTE_MS,
    };
    let (address, _end) = other_device(serde_json::to_vec(&hello).unwrap());
    let devices = Devices::new(&Changes::default());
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
    let restarted = Devices::new(&Changes::default()).handle(&profile, DeviceCommand::Status);
    let [peer] = &restarted.unwrap().peers[..] else {
        panic!("one device is paired")
    };
    assert_eq!((&peer.name, peer.clock_ahead), (&None, None));
    assert!(peer.last_sync.is_some());
}

fn execute(profile: &Profile, request: serde_json::Value) -> serde_json::Value {
    let mut runtime = profile.lock().unwrap();
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}

/// One item with a picture of these bytes. Returns its id.
fn illustrated(profile: &Profile, root: &Path, bytes: &[u8]) -> String {
    let path = root.join("picked.png");
    std::fs::write(&path, bytes).unwrap();
    let saved = execute(
        profile,
        serde_json::json!({"type":"create_material","command":{
            "commandId":"illustrated","distinct":true,
            "content":{"packageId":"example.language","targetId":null,"packageRevision":null,
                "sense":null,"phrase":"lantern","sound":"","meaning":"","context":"","notes":"",
                "examples":[],"source":null,"attachments":[]},
            "mediaImports":[{"path":path,"kind":"image","name":"picked.png","segment":null}]
        }}),
    );
    let id = saved["outcome"]["material"]["id"].as_str();
    id.unwrap_or_else(|| panic!("{saved}")).to_owned()
}

/// A picture larger than one part.
fn large() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend((0..700_000_u32).map(|n| (n % 251) as u8));
    bytes
}

fn sync(host: (&Devices, &Profile), guest: (&Devices, &Profile)) {
    let command = DeviceCommand::Receive { peer: None };
    let open = host.0.handle(host.1, command).unwrap();
    let command = DeviceCommand::Connect {
        address: format!("127.0.0.1:{}", open.port.unwrap()),
        peer: None,
        pin: open.pin,
    };
    guest.0.handle(guest.1, command).unwrap();
    let invitation = host.0.invitation.lock().unwrap().take().unwrap();
    invitation.worker.join().unwrap().unwrap();
    guest.0.files.finish();
    host.0.files.finish();
}

#[test]
fn a_picture_follows_its_item_to_the_other_device() {
    let root = NativeTestProfile::new();
    let other = NativeTestProfile::beside(&root);
    let (a, b) = (open(root.path()), open(other.path()));
    let bytes = large();
    let id = illustrated(&a, root.path(), &bytes);
    let (host, guest) = (Devices::new(&Changes::default()), Devices::new(&Changes::default()));
    sync((&host, &a), (&guest, &b));
    let item = execute(&b, serde_json::json!({"type":"material","id":id}));
    let media = &item["material"]["media"][0]["id"];
    let found = execute(&b, serde_json::json!({"type":"material_media","id":media}));
    let path = found["location"]["path"].as_str();
    let path = path.unwrap_or_else(|| panic!("{item} {found}"));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

async fn channels() -> (Channel, Channel) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (near, far) = tokio::join!(TcpStream::connect(address), listener.accept());
    let channel = |socket, client: bool| Channel {
        socket,
        key: aead::LessSafeKey::new(
            aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &[7; 32]).unwrap(),
        ),
        outgoing: client.into(),
        incoming: (!client).into(),
    };
    (channel(near.unwrap(), true), channel(far.unwrap().0, false))
}

/// Sends these parts, whatever is asked for, and says where each was to begin.
async fn sends(mut channel: Channel, parts: Vec<Vec<u8>>) -> Vec<u64> {
    let mut asked = Vec::new();
    for part in parts {
        let want: Option<device_files::Want> =
            serde_json::from_slice(&channel.read().await.unwrap()).unwrap();
        asked.push(want.unwrap().from);
        channel.send(part).await.unwrap();
    }
    asked
}

#[test]
fn an_interrupted_file_goes_on_where_it_stopped_and_wrong_bytes_never_count() {
    let root = NativeTestProfile::new();
    let other = NativeTestProfile::beside(&root);
    let (a, b) = (open(root.path()), open(other.path()));
    let bytes = large();
    illustrated(&a, root.path(), &bytes);
    let secret = [5; 32];
    let peer = format!("{:x}", Sha256::digest(secret));
    for profile in [&a, &b] {
        let store = &profile.lock().unwrap().store;
        store.pair_device(&peer, &secret, false).unwrap();
    }
    let (_, batch) = a.lock().unwrap().store.device_batch(&peer, false).unwrap();
    for entry in &batch {
        b.lock().unwrap().store.receive_entry(&peer, entry).unwrap();
    }
    let missing = || b.lock().unwrap().store.awaited_media().unwrap();
    let [media] = &missing()[..] else {
        panic!("one file is missing")
    };
    let part = device_files::PART;
    network().unwrap().block_on(async {
        // The connection ends after the first part.
        let (mut near, far) = channels().await;
        let (got, asked) = tokio::join!(
            device_files::fetch(&b, &mut near, &peer),
            sends(far, vec![bytes[..part].to_vec()])
        );
        assert!(got.is_err());
        assert_eq!(asked, [0]);
        // The next one goes on behind it, and brings something else.
        let (mut near, far) = channels().await;
        let wrong = vec![0; bytes.len() - part];
        let (_, asked) = tokio::join!(
            device_files::fetch(&b, &mut near, &peer),
            sends(far, vec![wrong[..part].to_vec(), wrong[part..].to_vec()])
        );
        assert_eq!(asked, [part as u64, 2 * part as u64]);
        assert_eq!(missing().len(), 1, "wrong bytes counted");
        // So it is sent whole again.
        let (mut near, mut far) = channels().await;
        let (got, sent) = tokio::join!(
            device_files::fetch(&b, &mut near, &peer),
            device_files::serve(&a, &mut far)
        );
        got.and(sent).unwrap();
    });
    assert!(missing().is_empty());
    let path = crate::material_media::asset_path(other.path(), media).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
