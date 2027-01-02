#[path = "support/words.rs"]
mod words;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use mlearn_runtime::catalog::{Artifact, verify_artifact, verify_catalog};
use sha2::{Digest, Sha256};

mod readiness {
    use super::*;
    use mlearn_language_host::{AssetMap, CodePolicy, CompiledPlugin};
    use mlearn_runtime::{
        Runtime, RuntimeExecutor,
        catalog::{CatalogTrust, Manifest},
    };
    use serde_json::{Value, json};
    use std::{
        collections::BTreeMap,
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        path::PathBuf,
        sync::{
            Arc, Mutex,
            atomic::{AtomicU32, Ordering},
            mpsc,
        },
        thread,
    };

    struct Catalog {
        address: std::net::SocketAddr,
        replies: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
        hold: Arc<Mutex<Option<StreamHold>>>,
        server: Option<thread::JoinHandle<()>>,
    }
    struct StreamHold {
        path: String,
        entered: mpsc::SyncSender<()>,
        release: mpsc::Receiver<()>,
    }
    struct StreamGate {
        entered: mpsc::Receiver<()>,
        release: mpsc::SyncSender<()>,
    }
    impl Drop for StreamGate {
        fn drop(&mut self) {
            if let Err(error) = self.release.send(()) {
                eprintln!("Stream gate already closed: {error}");
            }
        }
    }
    impl Catalog {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let replies = Arc::new(Mutex::new(BTreeMap::<String, Vec<u8>>::new()));
            let responses = replies.clone();
            let hold = Arc::new(Mutex::new(None::<StreamHold>));
            let held = hold.clone();
            let server = thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while !request.ends_with(b"\r\n\r\n") {
                        assert!(request.len() < 16384);
                        stream.read_exact(&mut byte).unwrap();
                        request.push(byte[0]);
                    }
                    let request = String::from_utf8(request).unwrap();
                    let path = request.split_whitespace().nth(1).unwrap();
                    if path == "/shutdown" {
                        break;
                    }
                    let body = responses.lock().unwrap().get(path).unwrap().clone();
                    let barrier = {
                        let mut held = held.lock().unwrap();
                        if held.as_ref().is_some_and(|hold| hold.path == path) {
                            held.take()
                        } else {
                            None
                        }
                    };
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .unwrap();
                    if let Some(barrier) = barrier {
                        stream.write_all(&body[..1]).unwrap();
                        stream.flush().unwrap();
                        barrier.entered.send(()).unwrap();
                        barrier
                            .release
                            .recv_timeout(std::time::Duration::from_secs(10))
                            .unwrap();
                        if let Err(error) = stream.write_all(&body[1..]) {
                            eprintln!("Cancelled stream closed: {error}");
                        }
                    } else {
                        stream.write_all(&body).unwrap();
                    }
                }
            });
            Self {
                address,
                replies,
                hold,
                server: Some(server),
            }
        }
        fn hold(&self, path: &str) -> StreamGate {
            let (entered, ready) = mpsc::sync_channel(1);
            let (release, resumed) = mpsc::sync_channel(1);
            *self.hold.lock().unwrap() = Some(StreamHold {
                path: format!("/{path}"),
                entered,
                release: resumed,
            });
            StreamGate {
                entered: ready,
                release,
            }
        }
        fn trust(&self) -> CatalogTrust {
            CatalogTrust {
                url: format!("http://{}/catalog.json", self.address),
                public_key: STANDARD
                    .encode(SigningKey::from_bytes(&[42; 32]).verifying_key().to_bytes()),
            }
        }
        fn publish(&self, manifest: &Manifest, code: &[u8], assets: &BTreeMap<String, Vec<u8>>) {
            let payload = serde_json::to_vec(&json!({
                "schemaVersion":1, "expiresAt":4102444800_u64, "plugins":[manifest],
            }))
            .unwrap();
            let envelope = serde_json::to_vec(&json!({
                "payload":STANDARD.encode(&payload),
                "signature":STANDARD.encode(SigningKey::from_bytes(&[42; 32]).sign(&payload).to_bytes()),
            })).unwrap();
            let mut replies = self.replies.lock().unwrap();
            replies.insert("/catalog.json".into(), envelope);
            replies.insert(format!("/{}", manifest.code.path), code.to_vec());
            for (key, artifact) in &manifest.assets {
                replies.insert(format!("/{}", artifact.path), assets[key].clone());
            }
        }
    }
    impl Drop for Catalog {
        fn drop(&mut self) {
            let mut stream = TcpStream::connect(self.address).unwrap();
            stream
                .write_all(b"GET /shutdown HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .unwrap();
            self.server.take().unwrap().join().unwrap();
        }
    }
    fn bundle(id: &str) -> (Manifest, Vec<u8>, BTreeMap<String, Vec<u8>>) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
        let manifests: Vec<Manifest> =
            serde_json::from_slice(&std::fs::read(root.join("bundle.json")).unwrap()).unwrap();
        let manifest = manifests.into_iter().find(|m| m.id == id).unwrap();
        let code = std::fs::read(root.join(&manifest.code.path)).unwrap();
        let assets = manifest
            .assets
            .iter()
            .map(|(key, artifact)| {
                (
                    key.clone(),
                    std::fs::read(root.join(&artifact.path)).unwrap(),
                )
            })
            .collect();
        (manifest, code, assets)
    }
    fn artifact(bytes: &[u8]) -> Artifact {
        let digest = format!("{:x}", Sha256::digest(bytes));
        Artifact {
            path: format!("objects/{digest}.bin"),
            sha256: digest,
            byte_length: bytes.len(),
        }
    }
    fn call(runtime: &mut Runtime, request: Value) -> Value {
        serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
    }
    fn install(runtime: &mut Runtime, id: &str) -> Value {
        static INSTALLS: AtomicU32 = AtomicU32::new(0);
        let command = format!("install-{}", INSTALLS.fetch_add(1, Ordering::Relaxed));
        call(
            runtime,
            json!({"type":"install_package","command":{"packageId":id,"commandId":command}}),
        )
    }
    fn hello(runtime: &mut Runtime) -> Value {
        call(
            runtime,
            json!({"type":"invoke_plugin","packageId":"example.hello",
            "capability":"example::hello","input":{"name":"still installed"}}),
        )
    }
    fn execute(executor: &RuntimeExecutor, request: Value) -> Value {
        serde_json::from_str(&executor.execute(&request.to_string())).unwrap()
    }

    #[test]
    fn real_lists_page_in_a_fixed_order_and_name_only_what_the_package_declares() {
        use mlearn_core::{
            Request, Response,
            package::{LinksPage, LinksRequest},
        };
        use mlearn_runtime::BundledPackage;
        use std::collections::BTreeSet;

        for id in ["org.mlearn.english", "org.mlearn.japanese"] {
            let directory = tempfile::tempdir().unwrap();
            let (manifest, code, assets) = bundle(id);
            let assets = assets.into_iter().map(|(key, bytes)| (key, bytes.into()));
            let mut runtime = Runtime::open(
                &directory.path().join("profile"),
                CodePolicy::MobileBundled,
                None,
                vec![BundledPackage {
                    manifest,
                    code,
                    assets: assets.collect(),
                }],
            )
            .unwrap();
            let mut ask = |request: Request| {
                let raw = call(&mut runtime, serde_json::to_value(request).unwrap());
                serde_json::from_value::<Response>(raw).unwrap()
            };
            let Response::Language { description } = ask(Request::DescribeLanguage {
                package_id: id.into(),
            }) else {
                panic!("a language")
            };
            let catalog = description.catalog.as_ref().expect("a list to browse");
            let mut links = |request: LinksRequest| -> LinksPage {
                let Response::PluginResult { output } = ask(Request::InvokePlugin {
                    package_id: id.into(),
                    capability: "links".into(),
                    input: serde_json::to_value(request).unwrap(),
                }) else {
                    panic!("links")
                };
                serde_json::from_value(output).unwrap()
            };
            let first = links(LinksRequest::Page {
                after: None,
                limit: 3,
            });
            assert!((1..=3).contains(&first.items.len()));
            assert!(first.total.unwrap() > 6);
            assert_eq!(
                links(LinksRequest::Page {
                    after: None,
                    limit: 3
                }),
                first
            );
            let after = first.next.clone();
            assert!(after.is_some());
            let second = links(LinksRequest::Page { after, limit: 3 });
            assert_eq!((second.items.len(), second.total), (3, first.total));
            let mut seen = BTreeSet::new();
            for listed in first.items.iter().chain(&second.items) {
                assert!(seen.insert(&listed.item));
                let place = listed.listed.as_ref().expect("a place in the list");
                assert!(catalog.kinds.iter().any(|kind| kind.id == place.kind));
                let abilities = description.abilities.iter().map(|ability| &ability.id);
                let abilities: BTreeSet<_> = abilities.collect();
                assert!(listed.main.keys().all(|id| abilities.contains(id)));
                let declared = |level: &mlearn_core::CollectionLevelMembership| {
                    let mut choices = catalog.levels.iter();
                    choices.any(|choice| {
                        choice.scale_id == level.scale_id && choice.level == level.level
                    })
                };
                assert!(place.levels.iter().all(declared));
                // Looking the entry up later names the same links.
                let again = links(LinksRequest::Items {
                    items: vec![listed.item.clone()],
                    seen: vec![],
                    hints: vec![],
                });
                assert_eq!(again.items[0].main, listed.main);
                assert_eq!(again.items[0].shown, listed.shown);
            }
        }
    }

    #[test]
    fn authenticated_transfer_reports_progress_cancels_without_activation_and_retries() {
        // Given an installed real language package, claim and saved source.
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (original, code, assets) = bundle("org.mlearn.english");
        catalog.publish(&original, &code, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        assert_eq!(install(&mut runtime, &original.id)["type"], "installed");
        let video = directory.path().join("fixture.mp4");
        let subtitles = directory.path().join("fixture.srt");
        std::fs::write(&video, b"isolated source; no playback assertion").unwrap();
        std::fs::write(
            &subtitles,
            "1\n00:00:00,000 --> 00:00:10,000\nChildren walked home.\n",
        )
        .unwrap();
        let opened = call(
            &mut runtime,
            json!({"type":"open_source","path":video,"packageId":original.id}),
        );
        let source_id = opened["window"]["source"]["id"].clone();
        assert!(source_id.is_string(), "{opened}");
        call(
            &mut runtime,
            json!({"type":"attach_subtitles","sourceId":source_id,"path":subtitles}),
        );
        let analyzed = call(
            &mut runtime,
            json!({"type":"analyze_source","sourceId":source_id,"positionMs":0}),
        );
        let word = words::first(&analyzed["batch"]["cues"][0]["tokens"][0]);
        let claim = call(
            &mut runtime,
            words::tap("retained", &original.id, &word, "known"),
        );
        assert_eq!(claim["type"], "item", "{claim}");
        call(
            &mut runtime,
            json!({"type":"save_position","sourceId":source_id,"positionMs":1234,"durationMs":10000}),
        );
        let executor = Arc::new(RuntimeExecutor::new(runtime));
        let before = execute(
            &executor,
            json!({"type":"resume_source","sourceId":source_id}),
        );
        let mut candidate = original.clone();
        candidate.version = "explicit-retry".into();
        catalog.publish(&candidate, &code, &assets);

        // When the signed package body is held after headers and its first byte,
        // the completed code response is already counted, but the transfer is not.
        let asset = candidate.assets.values().next().unwrap();
        let gate = catalog.hold(&asset.path);
        let command = json!({"packageId":candidate.id,"commandId":"cancel-this-install"});
        let (finished, result) = mpsc::sync_channel(1);
        let installing = executor.clone();
        let request = json!({"type":"install_package","command":command});
        let worker = thread::spawn(move || finished.send(execute(&installing, request)).unwrap());
        gate.entered
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        let status = execute(
            &executor,
            json!({"type":"package_install_status","commandId":"cancel-this-install"}),
        );
        assert_eq!(status["status"]["phase"], "downloading", "{status}");
        let downloaded = status["status"]["downloadedBytes"].as_u64().unwrap();
        let total = candidate.code.byte_length
            + candidate
                .assets
                .values()
                .map(|artifact| artifact.byte_length)
                .sum::<usize>();
        assert!(
            downloaded >= candidate.code.byte_length as u64 && downloaded < total as u64,
            "{status}"
        );
        assert_eq!(status["status"]["totalBytes"], total);
        assert!(
            std::fs::read_dir(directory.path().join("plugin-blobs"))
                .unwrap()
                .any(|entry| {
                    entry
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".tmp")
                }),
            "The held transfer must own a pending NamedTempFile"
        );
        assert_eq!(
            execute(
                &executor,
                json!({"type":"install_package","command":{"packageId":candidate.id,"commandId":"competing-install"}})
            )["failure"]["kind"],
            "busy"
        );
        // Source cancellation has its own epoch, independent from the transfer.
        executor
            .cancellation_handle()
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            execute(
                &executor,
                json!({"type":"package_install_status","commandId":"cancel-this-install"})
            )["status"]["phase"],
            "downloading"
        );
        assert_eq!(
            execute(
                &executor,
                json!({"type":"cancel_package_install","commandId":"older-install"})
            )["status"],
            Value::Null
        );
        assert_eq!(
            execute(
                &executor,
                json!({"type":"cancel_package_install","commandId":"cancel-this-install"})
            )["status"]["command"],
            command
        );
        // Then cancellation completes while the server still withholds the body,
        // cleans NamedTempFile data and retains the previous usable owner.
        let cancelled = result
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        worker.join().unwrap();
        assert_eq!(cancelled["failure"]["kind"], "cancelled", "{cancelled}");
        assert_eq!(
            execute(
                &executor,
                json!({"type":"package_install_status","commandId":"cancel-this-install"})
            )["status"]["phase"],
            "cancelled"
        );
        assert!(
            std::fs::read_dir(directory.path().join("plugin-blobs"))
                .unwrap()
                .all(|entry| {
                    let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        );
        assert_eq!(
            execute(&executor, json!({"type":"snapshot"}))["snapshot"]["installedPackages"][0]["version"],
            original.version
        );
        assert_eq!(
            execute(
                &executor,
                json!({"type":"resume_source","sourceId":source_id})
            ),
            before
        );
        assert_eq!(
            execute(&executor, words::look_up(&original.id, &word))["item"]["states"],
            claim["item"]["states"]
        );
        let retained = execute(
            &executor,
            json!({"type":"analyze_source","sourceId":source_id,"positionMs":0}),
        );
        assert_eq!(retained["batch"]["cues"], analyzed["batch"]["cues"]);
        assert_eq!(retained["batch"]["packageVersion"], original.version);
        drop(gate);

        // Explicit retry has a new identity; a late old cancel cannot hit it.
        let retry_gate = catalog.hold(&asset.path);
        let retry = json!({"type":"install_package","command":{"packageId":candidate.id,"commandId":"explicit-retry"}});
        let running = executor.clone();
        let retry_request = retry.clone();
        let worker = thread::spawn(move || execute(&running, retry_request));
        retry_gate
            .entered
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        assert_eq!(
            execute(
                &executor,
                json!({"type":"cancel_package_install","commandId":"cancel-this-install"})
            )["status"],
            Value::Null
        );
        assert_eq!(
            execute(
                &executor,
                json!({"type":"package_install_status","commandId":"explicit-retry"})
            )["status"]["phase"],
            "downloading"
        );
        // Whoever waits hears of it until it is done, and hears nothing twice.
        let changes = |after: Value| {
            let wait = json!({"type":"next_change","topic":"package_install","after":after});
            execute(&executor, wait)["count"].clone()
        };
        let mut seen = changes(Value::Null);
        drop(retry_gate);
        loop {
            let status = execute(&executor, json!({"type":"current_package_install"}));
            if status["status"]["phase"] == "succeeded" {
                break;
            }
            let next = changes(seen.clone());
            assert_ne!(next, seen, "nothing changed any more: {status}");
            seen = next;
        }
        let installed = worker.join().unwrap();
        assert_eq!(installed["type"], "installed", "{installed}");
        assert_eq!(installed["package"]["version"], candidate.version);
        let succeeded = execute(
            &executor,
            json!({"type":"package_install_status","commandId":"explicit-retry"}),
        );
        assert_eq!(succeeded["status"]["phase"], "succeeded", "{succeeded}");
        assert_eq!(succeeded["status"]["downloadedBytes"], total);
        assert_eq!(execute(&executor, retry), installed);
        drop(executor);
        let mut restored = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            None,
            vec![],
        )
        .unwrap();
        assert_eq!(
            call(&mut restored, json!({"type":"snapshot"}))["snapshot"]["installedPackages"][0]["version"],
            candidate.version
        );
        assert_eq!(
            call(&mut restored, words::look_up(&original.id, &word))["item"]["states"],
            claim["item"]["states"]
        );
    }

    /// A school that keeps its first answer back until it is told to go on, for four seconds at most.
    struct SlowSchool {
        issuer: String,
        asked: mpsc::Receiver<()>,
        go: mpsc::SyncSender<()>,
        /// For each round, whether it was told to go on before it gave up waiting.
        rounds: thread::JoinHandle<Vec<bool>>,
    }
    fn slow_school(required: &'static str, rounds: usize) -> SlowSchool {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let identity = json!({"iss":issuer,"sub":"learner-1","role":"learner"});
        let policy = json!({"role":"learner","institution":"North College","provider":"local",
            "required":[required],"completion":true,"performance":true,"assignments":[]});
        let (entered, asked) = mpsc::sync_channel(1);
        let (go, told) = mpsc::sync_channel(1);
        let answer = move |body: &Value, before: &dyn Fn()| {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            before();
            let body = body.to_string();
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
        };
        let rounds = thread::spawn(move || {
            let round = |_| {
                let was_told = std::cell::Cell::new(false);
                answer(&identity, &|| {
                    entered.send(()).unwrap();
                    let limit = std::time::Duration::from_secs(4);
                    was_told.set(told.recv_timeout(limit).is_ok());
                });
                answer(&policy, &|| ());
                was_told.get()
            };
            (0..rounds).map(round).collect()
        });
        SlowSchool {
            issuer,
            asked,
            go,
            rounds,
        }
    }

    #[test]
    fn a_word_is_looked_up_while_a_slow_school_answers_and_while_its_package_arrives() {
        let limit = std::time::Duration::from_secs(10);
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (english, code, assets) = bundle("org.mlearn.english");
        catalog.publish(&english, &code, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        assert_eq!(install(&mut runtime, &english.id)["type"], "installed");
        let page = call(&mut runtime, words::read(&english.id, "children"));
        let found = &page["output"]["found"][0][0]["items"][0];
        let word = json!({"item": found["item"], "seen": found["dots"]});
        let (required, code, assets) = bundle("example.hello");
        catalog.publish(&required, &code, &assets);
        let executor = Arc::new(RuntimeExecutor::new(runtime));
        let look_up = || {
            let looked_up = execute(&executor, words::look_up(&english.id, &word));
            assert_eq!(looked_up["type"], "item", "{looked_up}");
        };
        let ask = |action: Value| {
            let executor = executor.clone();
            thread::spawn(move || execute(&executor, json!({"type":"managed","action":action})))
        };
        let school = slow_school("example.hello", 2);

        let package = catalog.hold(&required.code.path);
        let connecting = ask(json!({"kind":"connect","issuer":school.issuer,"token":"token"}));
        school.asked.recv_timeout(limit).unwrap();
        look_up();
        school.go.send(()).unwrap();
        package.entered.recv_timeout(limit).unwrap();
        look_up();
        let installing = execute(&executor, json!({"type":"current_package_install"}));
        assert_eq!(installing["status"]["phase"], "downloading", "{installing}");
        drop(package);
        let connected = connecting.join().unwrap();
        assert_eq!(
            connected["accounts"][0]["institution"], "North College",
            "{connected}"
        );

        // A school that is left while it still has to answer does not come back with its answer.
        let id = connected["accounts"][0]["id"].clone();
        let syncing = ask(json!({"kind":"sync","id":id}));
        school.asked.recv_timeout(limit).unwrap();
        let left = ask(json!({"kind":"disconnect","id":id})).join().unwrap();
        assert_eq!(left["accounts"], json!([]), "{left}");
        school.go.send(()).unwrap();
        let synced = syncing.join().unwrap();
        assert_eq!(synced["accounts"], json!([]), "{synced}");
        assert_eq!(
            school.rounds.join().unwrap(),
            [true, true],
            "the school was still waiting"
        );
    }

    #[test]
    fn removed_package_stops_executing_frees_its_files_and_can_be_reinstalled() {
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (manifest, code, assets) = bundle("example.hello");
        catalog.publish(&manifest, &code, &assets);
        let open = || {
            Runtime::open(
                directory.path(),
                CodePolicy::DesktopDownloaded,
                Some(catalog.trust()),
                vec![],
            )
            .unwrap()
        };
        let mut runtime = open();
        assert_eq!(install(&mut runtime, "example.hello")["type"], "installed");
        assert_eq!(hello(&mut runtime)["type"], "plugin_result");
        let blob = directory
            .path()
            .join("plugin-blobs")
            .join(&manifest.code.sha256);
        assert!(blob.exists());

        let removed = call(
            &mut runtime,
            json!({"type":"remove_package","packageId":"example.hello"}),
        );
        assert_eq!(
            removed,
            json!({"type":"package_removed","packageId":"example.hello"})
        );
        assert_eq!(hello(&mut runtime)["type"], "error");
        assert!(!blob.exists(), "the removed package's code is deleted");
        let again = call(
            &mut runtime,
            json!({"type":"remove_package","packageId":"example.hello"}),
        );
        assert_eq!(again["type"], "error", "{again}");

        // Removal is durable, and the package installs again from the catalog.
        drop(runtime);
        let mut runtime = open();
        let snapshot = call(&mut runtime, json!({"type":"snapshot"}));
        assert_eq!(snapshot["snapshot"]["installedPackages"], json!([]));
        assert_eq!(install(&mut runtime, "example.hello")["type"], "installed");
        assert_eq!(hello(&mut runtime)["type"], "plugin_result");
    }

    #[test]
    fn successful_install_identity_replays_original_receipt_after_another_install_and_restart() {
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (mut manifest, code, assets) = bundle("example.hello");
        catalog.publish(&manifest, &code, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        let first_command = json!({"type":"install_package","command":{"packageId":manifest.id,"commandId":"first-durable-install"}});
        let first = call(&mut runtime, first_command.clone());
        assert_eq!(first["type"], "installed", "{first}");
        manifest.version = "0.2.0-next-explicit-install".into();
        catalog.publish(&manifest, &code, &assets);
        let second = call(
            &mut runtime,
            json!({"type":"install_package","command":{"packageId":manifest.id,"commandId":"second-durable-install"}}),
        );
        assert_eq!(second["type"], "installed", "{second}");
        drop(runtime);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        // A transport replay keeps its admitted outcome, not today's catalog.
        assert_eq!(call(&mut runtime, first_command), first);
        let snapshot = call(&mut runtime, json!({"type":"snapshot"}));
        assert_eq!(
            snapshot["snapshot"]["installedPackages"][0]["version"],
            second["package"]["version"]
        );
        assert_eq!(
            call(
                &mut runtime,
                json!({"type":"install_package","command":{"packageId":"different.package","commandId":"first-durable-install"}})
            )["type"],
            "error"
        );
    }

    #[test]
    fn failed_install_identity_replays_failure_until_explicit_new_command() {
        // Given an authenticated catalog whose body fails digest validation.
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (manifest, code, assets) = bundle("example.hello");
        let mut corrupted = code.clone();
        corrupted[0] ^= 1;
        catalog.publish(&manifest, &corrupted, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        let command = json!({"type":"install_package","command":{"packageId":manifest.id,"commandId":"failed-transfer"}});
        // When a transfer fails and the server is subsequently repaired.
        let failed = call(&mut runtime, command.clone());
        assert_eq!(failed["type"], "error");
        assert_eq!(
            call(
                &mut runtime,
                json!({"type":"package_install_status","commandId":"failed-transfer"})
            )["status"]["phase"],
            "failed"
        );
        catalog.publish(&manifest, &code, &assets);
        // Then a transport replay does not secretly retry; a new command does.
        assert_eq!(call(&mut runtime, command.clone()), failed);
        assert_eq!(
            call(
                &mut runtime,
                json!({"type":"install_package","command":{"packageId":"different.package","commandId":"failed-transfer"}})
            )["type"],
            "error"
        );
        assert_eq!(
            call(
                &mut runtime,
                json!({"type":"install_package","command":{"packageId":manifest.id,"commandId":"new-explicit-attempt"}})
            )["type"],
            "installed"
        );
        assert_eq!(
            hello(&mut runtime)["output"]["message"],
            "Hello, still installed!"
        );
        drop(runtime);
        let mut restored = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            None,
            vec![],
        )
        .unwrap();
        assert_eq!(
            call(&mut restored, command),
            failed,
            "Failed command replay must remain explicit after another install and restart"
        );
        assert_eq!(
            hello(&mut restored)["output"]["message"],
            "Hello, still installed!"
        );
    }

    #[test]
    fn unusable_authenticated_update_preserves_installed_owner_and_restart() {
        // Given a real SDK hello package installed from a signed loopback catalog.
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (manifest, code, assets) = bundle("example.hello");
        catalog.publish(&manifest, &code, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        assert_eq!(install(&mut runtime, &manifest.id)["type"], "installed");
        let expected = hello(&mut runtime);
        assert_eq!(expected["output"]["message"], "Hello, still installed!");

        // When authenticated, compilable replacements have unusable ABI/init/resources/schema.
        let mut missing_call = code.clone();
        let export = b"mlearn_call";
        let offset = missing_call
            .windows(export.len())
            .position(|w| w == export)
            .unwrap();
        missing_call[offset..offset + export.len()].copy_from_slice(b"mlearn_fail");
        CompiledPlugin::new(&missing_call, AssetMap::new()).unwrap();
        let mut missing_manifest = manifest.clone();
        missing_manifest.version = "unusable-export".into();
        missing_manifest.code = artifact(&missing_call);
        let mut initialize = manifest.clone();
        initialize.version = "unusable-initializer".into();
        initialize.execution = mlearn_language_host::ExecutionPolicy::PersistentV1;
        initialize.assets.clear();
        let (mut incompatible, japanese, _) = bundle("org.mlearn.japanese");
        incompatible.id = manifest.id.clone();
        incompatible.version = "unusable-resources".into();
        incompatible.assets = BTreeMap::from([(
            "sudachi.dic".into(),
            artifact(b"authenticated but incompatible"),
        )]);
        incompatible.resources.retain(|key, _| key == "sudachi.dic");
        let wrong_assets = BTreeMap::from([(
            "sudachi.dic".into(),
            b"authenticated but incompatible".to_vec(),
        )]);
        let mut description = manifest.clone();
        description.version = "unusable-description".into();
        description.capabilities.push("describe".into());
        let candidates = [
            (missing_manifest, missing_call, assets.clone()),
            (initialize, code.clone(), BTreeMap::new()),
            (incompatible, japanese, wrong_assets),
            (description, code, assets),
        ];
        for (candidate, code, assets) in candidates {
            catalog.publish(&candidate, &code, &assets);
            let result = install(&mut runtime, &candidate.id);
            // Then neither the live owner nor its durable manifest is retired.
            assert_eq!(
                hello(&mut runtime),
                expected,
                "retired owner for {}: {result}",
                candidate.version
            );
            let stored =
                mlearn_storage::ProfileStore::open(&directory.path().join("profile.sqlite3"))
                    .unwrap()
                    .package_manifests()
                    .unwrap();
            assert_eq!(
                stored,
                vec![(
                    manifest.id.clone(),
                    serde_json::to_string(&manifest).unwrap()
                )],
                "replaced manifest for {}",
                candidate.version
            );
            assert_eq!(result["type"], "error", "{}: {result}", candidate.version);
            eprintln!(
                "READINESS_REJECT {}: {}",
                candidate.version, result["failure"]
            );
            drop(runtime);
            runtime = Runtime::open(
                directory.path(),
                CodePolicy::DesktopDownloaded,
                None,
                vec![],
            )
            .unwrap();
            assert_eq!(hello(&mut runtime), expected);
            drop(runtime);
            runtime = Runtime::open(
                directory.path(),
                CodePolicy::DesktopDownloaded,
                Some(catalog.trust()),
                vec![],
            )
            .unwrap();
        }
    }

    #[test]
    fn same_version_replacement_does_not_reuse_previous_artifact_analysis() {
        // Given real English Wasm, dictionary, source and cached lexical analysis.
        let directory = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let (mut manifest, code, assets) = bundle("org.mlearn.english");
        catalog.publish(&manifest, &code, &assets);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            Some(catalog.trust()),
            vec![],
        )
        .unwrap();
        assert_eq!(install(&mut runtime, &manifest.id)["type"], "installed");
        let video = directory.path().join("fixture.mp4");
        let subtitles = directory.path().join("fixture.srt");
        std::fs::write(&video, b"isolated source identity; no playback assertion").unwrap();
        std::fs::write(
            &subtitles,
            "1\n00:00:00,000 --> 00:00:10,000\nChildren walked home.\n",
        )
        .unwrap();
        let opened = call(
            &mut runtime,
            json!({"type":"open_source","path":video,"packageId":manifest.id}),
        );
        let source = &opened["window"]["source"]["id"];
        assert!(source.is_string(), "{opened}");
        assert_eq!(
            call(
                &mut runtime,
                json!({"type":"attach_subtitles","sourceId":source,"path":subtitles})
            )["type"],
            "source"
        );
        let analyze = json!({"type":"analyze_source","sourceId":source,"positionMs":0});
        let before = call(&mut runtime, analyze.clone());
        assert!(before["batch"]["cues"][0]["tokens"][0]["content"]["kind"] == "word");
        assert_eq!(call(&mut runtime, analyze.clone()), before);

        // When a signed same-version module changes its lexical lookup semantics.
        // Replace only a same-length data string, preserving a real compilable SDK module.
        let mut replacement = code;
        let mut replacements = 0;
        for index in 0..replacement.len() - 6 {
            if &replacement[index..index + 6] == b"lemma/" {
                replacement[index..index + 6].copy_from_slice(b"other/");
                replacements += 1;
            }
        }
        assert!(replacements > 0);
        manifest.code = artifact(&replacement);
        catalog.publish(&manifest, &replacement, &assets);
        assert_eq!(install(&mut runtime, &manifest.id)["type"], "installed");
        let direct = call(
            &mut runtime,
            words::read(&manifest.id, "Children walked home."),
        );
        let found = direct["output"]["found"][0].as_array().unwrap();
        // It names the words, and has an entry for none.
        assert!(
            !found.is_empty() && found.iter().all(|word| word["items"] == json!([])),
            "{direct}"
        );

        // Then the existing source uses replacement output, not the prior version-only cache.
        let after = call(&mut runtime, analyze.clone());
        assert_eq!(after["type"], "analysis", "{after}");
        let tokens = after["batch"]["cues"][0]["tokens"].as_array().unwrap();
        assert!(
            tokens
                .iter()
                .all(|token| token["content"]["kind"] != "word"),
            "{after}"
        );
        assert_ne!(after["batch"]["cues"], before["batch"]["cues"]);
        drop(runtime);
        let mut runtime = Runtime::open(
            directory.path(),
            CodePolicy::DesktopDownloaded,
            None,
            vec![],
        )
        .unwrap();
        assert_eq!(call(&mut runtime, analyze), after);
    }
}

#[test]
fn signature_and_expiry_are_verified_before_accepting_catalog() {
    let key = SigningKey::from_bytes(&[42; 32]); // Test-only key, never trusted by application hosts.
    let payload = br#"{"schemaVersion":1,"expiresAt":100,"plugins":[]}"#;
    let signature = key.sign(payload);
    let envelope = serde_json::to_vec(&serde_json::json!({"payload":STANDARD.encode(payload),"signature":STANDARD.encode(signature.to_bytes())})).unwrap();
    let public = STANDARD.encode(key.verifying_key().to_bytes());
    assert!(verify_catalog(&envelope, &public, 99).is_ok());
    assert!(verify_catalog(&envelope, &public, 100).is_err());
    assert!(verify_catalog(&envelope, &STANDARD.encode([3; 32]), 99).is_err());
    let changed = serde_json::to_vec(&serde_json::json!({"payload":STANDARD.encode(b"{}"),"signature":STANDARD.encode(signature.to_bytes())})).unwrap();
    assert!(verify_catalog(&changed, &public, 99).is_err());
}

#[test]
fn catalog_reopens_after_peer_closes_while_io_runtime_is_parked() {
    use mlearn_runtime::catalog::{CatalogClient, CatalogTrust};
    use std::{
        io::{Read, Write},
        net::{Shutdown, TcpListener},
        sync::mpsc,
        time::Duration,
    };
    let key = SigningKey::from_bytes(&[42; 32]);
    let payload = serde_json::to_vec(&serde_json::json!({
        "schemaVersion":1,"expiresAt":4102444800_u64,"plugins":[],
    }))
    .unwrap();
    let body = serde_json::to_vec(&serde_json::json!({
        "payload":STANDARD.encode(&payload),"signature":STANDARD.encode(key.sign(&payload).to_bytes()),
    })).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (close, close_requested) = mpsc::sync_channel(1);
    let (closed, peer_closed) = mpsc::sync_channel(1);
    let server = std::thread::spawn(move || {
        for index in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                assert!(request.len() < 16384);
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
            stream.flush().unwrap();
            if index == 0 {
                close_requested
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                // macOS reports NotConnected when the client already closed its end;
                // the connection is closed either way, which is the state under test.
                if let Err(error) = stream.shutdown(Shutdown::Both) {
                    assert_eq!(error.kind(), std::io::ErrorKind::NotConnected);
                }
                closed.send(()).unwrap();
            }
        }
    });
    let client = CatalogClient::new(CatalogTrust {
        url: format!("http://{address}/catalog.json"),
        public_key: STANDARD.encode(key.verifying_key().to_bytes()),
    })
    .unwrap();
    assert!(client.manifests().unwrap().is_empty());
    close.send(()).unwrap();
    peer_closed.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(client.manifests().unwrap().is_empty());
    server.join().unwrap();
}

#[test]
fn digest_size_and_safe_paths_are_required() {
    let bytes = b"sample";
    let mut artifact = Artifact {
        path: "objects/sample.wasm".into(),
        sha256: format!("{:x}", Sha256::digest(bytes)),
        byte_length: bytes.len(),
    };
    assert!(verify_artifact(&artifact, bytes).is_ok());
    assert!(verify_artifact(&artifact, b"tamper").is_err());
    artifact.path = "../escape".into();
    assert!(verify_artifact(&artifact, bytes).is_err());
}

#[test]
fn streamed_artifacts_reject_truncation_overflow_and_wrong_digest() {
    use mlearn_runtime::catalog::copy_artifact;
    let bytes = vec![42; 65536 * 3 + 11];
    let artifact = Artifact {
        path: "objects/data.bin".into(),
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        byte_length: bytes.len(),
    };
    let mut output = Vec::new();
    copy_artifact(&artifact, &mut bytes.as_slice(), &mut output).unwrap();
    assert_eq!(output, bytes);
    assert!(
        copy_artifact(
            &artifact,
            &mut &bytes[..bytes.len() - 1],
            &mut std::io::sink()
        )
        .is_err()
    );
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(copy_artifact(&artifact, &mut extra.as_slice(), &mut std::io::sink()).is_err());
    extra.pop();
    extra[1] ^= 1;
    assert!(copy_artifact(&artifact, &mut extra.as_slice(), &mut std::io::sink()).is_err());
}

#[test]
fn unknown_resource_compatibility_and_unbounded_manifest_are_rejected() {
    use mlearn_runtime::catalog::Manifest;
    let artifact =
        serde_json::json!({"path":"objects/data.bin","sha256":"a".repeat(64),"byteLength":32});
    let mut value = serde_json::json!({"id":"test.package","version":"1","abiVersion":9,"capabilities":["test"],"code":artifact,"assets":{"dict":artifact},"resources":{"dict":"bytes-v1"},"execution":"persistent-v1"});
    assert!(
        serde_json::from_value::<Manifest>(value.clone())
            .unwrap()
            .validate()
            .is_ok()
    );
    value["resources"]["dict"] = "bytes-v999".into();
    assert!(serde_json::from_value::<Manifest>(value.clone()).is_err());
    value["resources"]["dict"] = "bytes-v1".into();
    value["assets"]["dict"]["byteLength"] = (128 * 1024 * 1024 + 1).into();
    assert!(
        serde_json::from_value::<Manifest>(value)
            .unwrap()
            .validate()
            .is_err()
    );
}

#[test]
fn dictionary_packs_do_not_take_the_room_of_the_language() {
    use mlearn_runtime::catalog::Manifest;
    use serde_json::json;
    const MIB: usize = 1024 * 1024;
    let fits = |files: &[(&str, &str, usize)], execution: &str| {
        let file = |size: usize| json!({"path": "data/file", "sha256": "a".repeat(64), "byteLength": size});
        let assets: serde_json::Map<_, _> = files
            .iter()
            .map(|(name, _, size)| ((*name).to_owned(), file(*size)))
            .collect();
        let kinds: serde_json::Map<_, _> = files
            .iter()
            .map(|(name, kind, _)| ((*name).to_owned(), json!(kind)))
            .collect();
        let manifest = json!({"id": "test.package", "version": "1", "abiVersion": mlearn_language_host::ABI_VERSION, "capabilities": ["read"],
            "code": file(32), "assets": assets, "resources": kinds, "execution": execution});
        serde_json::from_value::<Manifest>(manifest)
            .unwrap()
            .validate()
            .is_ok()
    };
    let (own, pack) = ("key-value-sqlite-v1", "dictionary-pack-v1");
    let language = [
        ("words", own, 128 * MIB),
        ("analyzer", "bytes-v1", 128 * MIB),
    ];
    let with = |packs: &[(&'static str, &'static str, usize)]| [&language[..], packs].concat();
    let persistent = "persistent-v1";
    assert!(fits(
        &with(&[
            ("first", pack, 64 * MIB),
            ("second", pack, 64 * MIB),
            ("school", pack, 8 * MIB)
        ]),
        persistent
    ));
    assert!(!fits(
        &with(&[
            ("first", pack, 64 * MIB),
            ("second", pack, 64 * MIB),
            ("school", pack, 8 * MIB + 1)
        ]),
        persistent
    ));
    assert!(
        !fits(&with(&[("first", pack, 64 * MIB + 1)]), persistent),
        "one pack is at most as large as its format allows"
    );
    assert!(
        !fits(&with(&[("first", own, 1)]), persistent),
        "what is no pack counts for the language"
    );
    assert!(!fits(&[("first", pack, 1)], "fresh"));
}

#[test]
fn a_plain_manifest_gets_a_fresh_host_and_small_budgets() {
    use mlearn_language_host::{ExecutionPolicy, ResourceKind};
    use mlearn_runtime::catalog::{Manifest, copy_artifact};
    let bytes = b"small";
    let artifact = serde_json::json!({"path":"objects/small.bin","sha256":format!("{:X}",Sha256::digest(bytes)),"byteLength":bytes.len()});
    let assets = (0..32)
        .map(|i| (format!("asset-{i}.json"), artifact.clone()))
        .collect::<serde_json::Map<_, _>>();
    let value = serde_json::json!({"id":"existing.package","version":"1","abiVersion":9,"capabilities":["existing"],"code":artifact,"assets":assets});
    let manifest: Manifest = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(manifest.execution, ExecutionPolicy::Fresh);
    assert!(manifest.resources.is_empty());
    manifest.validate().unwrap();
    verify_artifact(&manifest.code, bytes).unwrap();
    copy_artifact(&manifest.code, &mut bytes.as_slice(), &mut std::io::sink()).unwrap();
    let mut oversized = value;
    oversized["assets"]["asset-0.json"]["byteLength"] = (8 * 1024 * 1024 + 1).into();
    assert!(
        serde_json::from_value::<Manifest>(oversized)
            .unwrap()
            .validate()
            .is_err()
    );

    let mut indexed = manifest.clone();
    indexed.assets.clear();
    let mut index = manifest.code.clone();
    index.byte_length = 32 * 1024 * 1024;
    indexed
        .assets
        .insert("lexicon.sqlite".into(), index.clone());
    assert!(indexed.validate().is_err(), "its kind is not declared");
    let table = ResourceKind::KeyValueSqliteV1;
    indexed.resources = [("lexicon.sqlite".to_owned(), table)].into();
    indexed.validate().unwrap();
    indexed
        .assets
        .get_mut("lexicon.sqlite")
        .unwrap()
        .byte_length += 1;
    assert!(indexed.validate().is_err());

    indexed.assets.clear();
    index.byte_length = 20 * 1024 * 1024;
    indexed.assets.insert("one.sqlite".into(), index.clone());
    indexed.assets.insert("two.sqlite".into(), index);
    indexed.resources = ["one.sqlite", "two.sqlite"]
        .map(|name| (name.to_owned(), table))
        .into();
    indexed.validate().unwrap();
    indexed
        .assets
        .insert("extra.json".into(), manifest.code.clone());
    assert!(indexed.validate().is_err());
}
