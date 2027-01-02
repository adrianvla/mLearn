use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use mlearn_language_host::{ABI_VERSION, ExecutionPolicy, ResourceKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogTrust {
    pub url: String,
    pub public_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub path: String,
    pub sha256: String,
    pub byte_length: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The writing of its texts and its name. A list shows the name before the package was ever
    /// started. The package has to describe the same one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writing: Option<mlearn_core::history::WritingTag>,
    /// A few letters of that writing. A system has a font for it only if the font has all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letters: Option<String>,
    pub version: String,
    pub abi_version: u32,
    pub capabilities: Vec<String>,
    pub code: Artifact,
    pub assets: BTreeMap<String, Artifact>,
    #[serde(default)]
    pub resources: BTreeMap<String, ResourceKind>,
    #[serde(default)]
    pub execution: ExecutionPolicy,
}
impl Manifest {
    pub fn resource_kind(&self, key: &str) -> Option<ResourceKind> {
        self.resources.get(key).copied()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 128
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("Invalid plugin package id".into());
        }
        if self.display_name.as_ref().is_some_and(|name| {
            name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control)
        }) {
            return Err("Invalid package display name".into());
        }
        if self.writing.is_some() != self.letters.is_some() {
            return Err("A writing and its sample letters belong together".into());
        }
        if self.letters.as_ref().is_some_and(|letters| {
            !(1..=64).contains(&letters.chars().count())
                || letters.chars().any(|letter| letter.is_control() || letter.is_whitespace())
        }) {
            return Err("Invalid sample letters".into());
        }
        if self.version.is_empty() || self.version.len() > 128 || self.abi_version != ABI_VERSION {
            return Err("Unsupported plugin version/ABI".into());
        }
        if self.capabilities.is_empty()
            || self.capabilities.len() > 64
            || self
                .capabilities
                .iter()
                .any(|v| v.is_empty() || v.len() > 256)
        {
            return Err("Invalid capability declarations".into());
        }
        if self.assets.len() > 32
            || self.resources.len() > 8
            || self.resources.keys().any(|k| !self.assets.contains_key(k))
        {
            return Err("Invalid resource declarations".into());
        }
        for (key, artifact) in &self.assets {
            let largest = self.execution.largest(self.resource_kind(key));
            if key.is_empty() || key.len() > 256 || artifact.byte_length > largest {
                return Err("Invalid asset declaration".into());
            }
            validate_artifact(artifact)?;
        }
        let files = self.assets.iter();
        let files = files.map(|(key, file)| (self.resource_kind(key), file.byte_length));
        if !self.execution.has_room_for(files) || self.code.byte_length > 4 * 1024 * 1024 {
            return Err("Plugin exceeds runtime resource budget".into());
        }
        if self.execution == ExecutionPolicy::PersistentV1
            && self.assets.keys().any(|k| !self.resources.contains_key(k))
        {
            return Err("Persistent packages require explicit versioned resource kinds".into());
        }
        validate_artifact(&self.code)
    }
}

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    schema_version: u32,
    expires_at: u64,
    plugins: Vec<Manifest>,
}

fn validate_artifact(artifact: &Artifact) -> Result<(), String> {
    if artifact.sha256.len() != 64
        || !artifact.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || artifact.byte_length == 0
    {
        return Err("Invalid artifact digest/size".into());
    }
    if artifact.path.is_empty()
        || artifact.path.starts_with('/')
        || artifact.path.split('/').any(|p| {
            p.is_empty()
                || p == "."
                || p == ".."
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
    {
        return Err("Artifact path must be a safe relative path".into());
    }
    Ok(())
}

pub fn verify_artifact(artifact: &Artifact, bytes: &[u8]) -> Result<(), String> {
    validate_artifact(artifact)?;
    let actual = format!("{:x}", Sha256::digest(bytes));
    if bytes.len() != artifact.byte_length || !actual.eq_ignore_ascii_case(&artifact.sha256) {
        return Err("Artifact digest or size mismatch".into());
    }
    Ok(())
}

pub fn copy_artifact(
    artifact: &Artifact,
    input: &mut impl Read,
    output: &mut impl std::io::Write,
) -> Result<(), String> {
    validate_artifact(artifact)?;
    copy_content(&artifact.sha256, artifact.byte_length, input, output)
}
pub(crate) fn copy_content(
    sha256: &str,
    byte_length: usize,
    input: &mut impl Read,
    output: &mut impl std::io::Write,
) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut bytes = [0; 65536];
    let mut total = 0usize;
    loop {
        let count = input.read(&mut bytes).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count).ok_or("Artifact size overflow")?;
        if total > byte_length {
            return Err("Artifact exceeds declared size".into());
        }
        hash.update(&bytes[..count]);
        output
            .write_all(&bytes[..count])
            .map_err(|e| e.to_string())?;
    }
    if total != byte_length || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(sha256) {
        return Err("Artifact digest or size mismatch".into());
    }
    Ok(())
}

pub fn verify_catalog(bytes: &[u8], key: &str, now: u64) -> Result<Vec<Manifest>, String> {
    let payload = signed_payload(bytes, key)?;
    let catalog: Catalog = serde_json::from_slice(&payload).map_err(|e| e.to_string())?;
    if catalog.schema_version != 1 || catalog.expires_at <= now || catalog.plugins.len() > 64 {
        return Err("Catalog expired or unsupported".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for manifest in &catalog.plugins {
        manifest.validate()?;
        if !seen.insert(&manifest.id) {
            return Err("Duplicate plugin id in catalog".into());
        }
    }
    Ok(catalog.plugins)
}

pub(crate) fn signed_payload(bytes: &[u8], key: &str) -> Result<Vec<u8>, String> {
    if bytes.len() > 512 * 1024 {
        return Err("Catalog exceeds 512 KiB".into());
    }
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let payload = STANDARD
        .decode(envelope.payload)
        .map_err(|e| e.to_string())?;
    let public: [u8; 32] = STANDARD
        .decode(key)
        .map_err(|e| e.to_string())?
        .try_into()
        .map_err(|_| "Invalid public key length")?;
    let signature = Signature::from_slice(
        &STANDARD
            .decode(envelope.signature)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    VerifyingKey::from_bytes(&public)
        .map_err(|e| e.to_string())?
        .verify_strict(&payload, &signature)
        .map_err(|_| "Catalog signature rejected")?;
    Ok(payload)
}

pub struct CatalogClient {
    trust: CatalogTrust,
    client: reqwest::Client,
    base: reqwest::Url,
    io: std::sync::Mutex<Option<tokio::runtime::Runtime>>,
}
impl CatalogClient {
    fn block_on<T>(
        &self,
        future: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        self.io
            .lock()
            .map_err(|_| "Catalog I/O lock poisoned")?
            .as_ref()
            .ok_or_else(|| "Catalog I/O is closed".to_owned())?
            .block_on(future)
    }
    pub(crate) fn native_catalog(
        &self,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<Vec<u8>, String> {
        self.block_on(self.get(self.base.clone(), 512 * 1024, transfer))
    }
    pub fn new(trust: CatalogTrust) -> Result<Self, String> {
        Self::patient(trust, Duration::from_secs(20))
    }
    /// A file may take as long as it needs on a slow line. Only a server that says nothing for this
    /// long ends a transfer.
    fn patient(trust: CatalogTrust, silence: Duration) -> Result<Self, String> {
        let base = reqwest::Url::parse(&trust.url).map_err(|e| e.to_string())?;
        let loopback = cfg!(debug_assertions)
            && base.scheme() == "http"
            && base.host_str() == Some("127.0.0.1");
        if base.scheme() != "https" && !loopback {
            return Err("Catalog requires HTTPS (debug permits numeric loopback only)".into());
        }
        if !base.username().is_empty() || base.password().is_some() || base.fragment().is_some() {
            return Err("Invalid catalog URL".into());
        }
        // Catalog transfers are serialized; do not retain idle transfer sockets.
        let client = reqwest::Client::builder()
            .read_timeout(silence)
            .pool_max_idle_per_host(0)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        // HTTP connection cleanup must keep running after a cancelled blocking
        // call returns; a parked current-thread reactor leaves its socket open.
        let io = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            trust,
            client,
            base,
            io: std::sync::Mutex::new(Some(io)),
        })
    }
    async fn response(
        &self,
        url: reqwest::Url,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<reqwest::Response, String> {
        tokio::select! {
            biased;
            () = cancelled(transfer) => Err("Package installation cancelled".into()),
            response = self.client.get(url).send() => response.map_err(|e| e.to_string()),
        }
    }
    async fn chunk(
        response: &mut reqwest::Response,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<Option<impl AsRef<[u8]>>, String> {
        tokio::select! {
            biased;
            () = cancelled(transfer) => Err("Package installation cancelled".into()),
            chunk = response.chunk() => chunk.map_err(|e| e.to_string()),
        }
    }
    /// The catalog is small, and nobody can stop a check for it: it has this long in all.
    async fn get(
        &self,
        url: reqwest::Url,
        limit: usize,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<Vec<u8>, String> {
        let whole = self.read(url, limit, transfer);
        let whole = tokio::time::timeout(Duration::from_secs(20), whole).await;
        whole.map_err(|_| "The catalog took too long")?
    }
    async fn read(
        &self,
        url: reqwest::Url,
        limit: usize,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<Vec<u8>, String> {
        let mut response = self.response(url, transfer).await?;
        if !response.status().is_success()
            || response.content_length().is_some_and(|n| n > limit as u64)
        {
            return Err("Download rejected by status/size limits".into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = Self::chunk(&mut response, transfer).await? {
            let chunk = chunk.as_ref();
            if chunk.len() > limit.saturating_sub(bytes.len()) {
                return Err("Download exceeds size limit".into());
            }
            bytes.extend_from_slice(chunk);
        }
        Ok(bytes)
    }
    pub fn manifests(&self) -> Result<Vec<Manifest>, String> {
        self.manifests_for(None)
    }
    pub(super) fn install_manifests(
        &self,
        transfer: &crate::packages::InstallTransfer,
    ) -> Result<Vec<Manifest>, String> {
        self.manifests_for(Some(transfer))
    }
    fn manifests_for(
        &self,
        transfer: Option<&crate::packages::InstallTransfer>,
    ) -> Result<Vec<Manifest>, String> {
        let bytes = self.block_on(self.get(self.base.clone(), 512 * 1024, transfer))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs();
        verify_catalog(&bytes, &self.trust.public_key, now)
    }
    pub(super) fn install_download(
        &self,
        artifact: &Artifact,
        output: &mut impl std::io::Write,
        transfer: &crate::packages::InstallTransfer,
    ) -> Result<(), String> {
        validate_artifact(artifact)?;
        let url = self.base.join(&artifact.path).map_err(|e| e.to_string())?;
        if url.origin() != self.base.origin() {
            return Err("Artifact must share the trusted catalog origin".into());
        }
        self.block_on(async {
            let mut response = self.response(url, Some(transfer)).await?;
            if !response.status().is_success()
                || response
                    .content_length()
                    .is_some_and(|n| n != artifact.byte_length as u64)
            {
                return Err("Download rejected by status/size limits".into());
            }
            let mut hash = Sha256::new();
            let mut total = 0usize;
            while let Some(chunk) = Self::chunk(&mut response, Some(transfer)).await? {
                let chunk = chunk.as_ref();
                total = total
                    .checked_add(chunk.len())
                    .ok_or("Artifact size overflow")?;
                if total > artifact.byte_length {
                    return Err("Artifact exceeds declared size".into());
                }
                for bytes in chunk.chunks(65536) {
                    transfer.check()?;
                    output.write_all(bytes).map_err(|e| e.to_string())?;
                    hash.update(bytes);
                    transfer.progress(bytes.len())?;
                }
            }
            if total != artifact.byte_length
                || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&artifact.sha256)
            {
                return Err("Artifact digest or size mismatch".into());
            }
            Ok(())
        })
    }
}

impl Drop for CatalogClient {
    fn drop(&mut self) {
        let reactor = match self.io.get_mut() {
            Ok(reactor) => reactor,
            Err(error) => {
                eprintln!("Catalog reactor cleanup after poisoned lock: {error}");
                error.into_inner()
            }
        };
        // All requests finish under the mutex; this private catalog
        // reactor owns no application work. Normal Runtime drop panics when a
        // native async host releases its final owner inside a Tokio task.
        if let Some(reactor) = reactor.take() {
            reactor.shutdown_background();
        }
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    #[tokio::test]
    async fn catalog_reactor_releases_from_an_async_native_host() {
        let client = CatalogClient::new(CatalogTrust {
            url: "http://127.0.0.1:7780/catalog.json".into(),
            public_key: String::new(),
        })
        .unwrap();
        drop(client);
    }

    /// Sends eight bytes with this pause before each, or stops after the first and says nothing more.
    fn server(pause: Duration, falls_silent: bool) -> (String, std::thread::JoinHandle<()>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/catalog.json", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n").unwrap();
            for byte in b"8 bytes!" {
                std::thread::sleep(pause);
                stream.write_all(&[*byte]).unwrap();
                if falls_silent {
                    // Ends when the other side gives up.
                    assert!(matches!(stream.read(&mut request), Ok(0) | Err(_)));
                    return;
                }
            }
        });
        (url, served)
    }

    #[test]
    fn a_slow_file_arrives_and_only_silence_ends_it() {
        let silence = Duration::from_secs(1);
        for falls_silent in [false, true] {
            // All of it takes longer than the silence that is allowed, and no pause does.
            let (url, served) = server(Duration::from_millis(200), falls_silent);
            let trust = CatalogTrust {
                url,
                public_key: String::new(),
            };
            let client = CatalogClient::patient(trust, silence).unwrap();
            let changes = crate::changes::Changes::default();
            let owner =
                crate::packages::InstallOwner::new(&changes, mlearn_core::Topic::PackageInstall);
            let command = owner.own_command("example.slow".into());
            let Ok(crate::packages::InstallStart::Started(transfer)) = owner.begin(command) else {
                panic!("the only install begins");
            };
            transfer.total_bytes(8).unwrap();
            let file = Artifact {
                path: "file".into(),
                sha256: format!("{:x}", Sha256::digest(b"8 bytes!")),
                byte_length: 8,
            };
            let mut output = Vec::new();
            let arrived = client.install_download(&file, &mut output, &transfer);
            served.join().unwrap();
            assert_eq!(arrived.is_err(), falls_silent, "{arrived:?}");
            assert_eq!(output.len(), if falls_silent { 1 } else { 8 });
        }
    }
}

async fn cancelled(transfer: Option<&crate::packages::InstallTransfer>) {
    match transfer {
        Some(transfer) => transfer.cancelled().await,
        None => std::future::pending().await,
    }
}
