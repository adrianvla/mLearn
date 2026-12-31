//! The files of items, sent over the direct connection once the changes are across. The device that
//! misses a file asks for it part by part, so an interrupted one goes on where it stopped. The relay
//! has no room for files and never carries one.
use crate::{
    devices::{Channel, Profile, invalid, profile},
    material_media::asset_path,
    media_file::ASSET_BYTES,
};
use mlearn_core::{AuthoredMedia, AuthoredMediaId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread::JoinHandle,
};
use tokio::sync::oneshot;

/// All that is ever in memory of a file. With its seal it fits one transport message.
pub(crate) const PART: usize = 240 * 1024;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Want {
    id: AuthoredMediaId,
    pub from: u64,
}

/// The connections that still send files. They go on while the learner does something else.
#[derive(Default)]
pub(crate) struct Files(Mutex<HashMap<String, Session>>);
struct Session {
    cancel: oneshot::Sender<()>,
    worker: JoinHandle<()>,
}

impl Session {
    fn stop(self) {
        // An error means that it has ended by itself.
        let _ = self.cancel.send(());
        let _ = self.worker.join();
    }
}

impl Files {
    /// Takes over a connection whose changes are across. An earlier one to the same device ends.
    pub(crate) fn start(
        &self,
        runtime: &Profile,
        network: tokio::runtime::Runtime,
        mut channel: Channel,
        peer: String,
        client: bool,
    ) -> io::Result<()> {
        self.end(&peer)?;
        let mut sessions = self.0.lock().map_err(|_| invalid())?;
        sessions.retain(|_, session| !session.worker.is_finished());
        let (cancel, stopped) = oneshot::channel();
        let (runtime, id) = (runtime.clone(), peer.clone());
        let worker = std::thread::Builder::new().spawn(move || {
            network.block_on(async {
                tokio::select! {
                    _ = stopped => {}
                    result = exchange(&runtime, &mut channel, &id, client) => {
                        if let Err(error) = result {
                            eprintln!("Files wait for the next direct connection: {error}");
                        }
                    }
                }
            });
        })?;
        sessions.insert(peer, Session { cancel, worker });
        Ok(())
    }

    pub(crate) fn end(&self, peer: &str) -> io::Result<()> {
        if let Some(session) = self.0.lock().map_err(|_| invalid())?.remove(peer) {
            session.stop();
        }
        Ok(())
    }

    pub(crate) fn stop(&self) {
        let sessions = self.0.lock().map(|mut open| std::mem::take(&mut *open));
        for (_, session) in sessions.unwrap_or_default() {
            session.stop();
        }
    }

    #[cfg(test)]
    pub(crate) fn finish(&self) {
        for (_, session) in std::mem::take(&mut *self.0.lock().unwrap()) {
            session.worker.join().unwrap();
        }
    }
}

async fn exchange(
    runtime: &Profile,
    channel: &mut Channel,
    peer: &str,
    client: bool,
) -> io::Result<()> {
    if client {
        fetch(runtime, channel, peer).await?;
        serve(runtime, channel).await
    } else {
        serve(runtime, channel).await?;
        fetch(runtime, channel, peer).await
    }
}

/// Each peer has a folder of its own for parts, because two can send the same file at once.
fn folder(root: &Path, peer: &str) -> PathBuf {
    root.join("incoming").join(peer)
}

pub(crate) fn forget(runtime: &Profile, peer: &str) -> io::Result<()> {
    let folder = folder(&profile(runtime)?.root, peer);
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Asks for every file that items here still miss.
pub(crate) async fn fetch(runtime: &Profile, channel: &mut Channel, peer: &str) -> io::Result<()> {
    let (folder, mut wanted) = {
        let runtime = profile(runtime)?;
        let awaited = runtime.store.awaited_media().map_err(io::Error::other)?;
        (folder(&runtime.root, peer), awaited)
    };
    // What another device says about a file is checked before anything is written.
    wanted.retain(|media| {
        (1..=ASSET_BYTES).contains(&u64::from(media.byte_length))
            && asset_path(Path::new(""), media).is_ok()
    });
    fs::create_dir_all(&folder)?;
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        if !wanted.iter().any(|media| *media.id.0 == *entry.file_name()) {
            fs::remove_file(entry.path())?;
        }
    }
    for media in &wanted {
        fetch_one(runtime, channel, &folder, media).await?;
    }
    channel.send(serde_json::to_vec(&None::<Want>)?).await
}

async fn fetch_one(
    runtime: &Profile,
    channel: &mut Channel,
    folder: &Path,
    media: &AuthoredMedia,
) -> io::Result<()> {
    let path = folder.join(&media.id.0);
    let size = u64::from(media.byte_length);
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let mut here = file.metadata()?.len();
    while here < size {
        let want = Want {
            id: media.id.clone(),
            from: here,
        };
        channel.send(serde_json::to_vec(&Some(want))?).await?;
        let part = channel.read().await?;
        if part.is_empty() {
            // That device does not have it either. The parts stay for the next connection.
            return Ok(());
        }
        file.write_all(&part)?;
        here += part.len() as u64;
    }
    file.sync_all()?;
    drop(file);
    if here != size || digest(&path)? != media.id.0 {
        eprintln!("A received file did not match its name and is asked for again");
        return fs::remove_file(path);
    }
    // Under the lock that an import or a restore holds, so neither comes in between.
    let mut runtime = profile(runtime)?;
    if !runtime
        .store
        .awaits_media(&media.id)
        .map_err(io::Error::other)?
    {
        return fs::remove_file(path);
    }
    let destination = asset_path(&runtime.root, media).map_err(io::Error::other)?;
    fs::create_dir_all(runtime.root.join("authored"))?;
    fs::rename(path, destination)?;
    let registered = runtime.store.register_authored_media(media);
    registered.map_err(io::Error::other)
}

fn digest(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(format!("media-{:x}", hash.finalize()))
}

/// Answers until the other device wants nothing more.
pub(crate) async fn serve(runtime: &Profile, channel: &mut Channel) -> io::Result<()> {
    while let Some(want) = serde_json::from_slice::<Option<Want>>(&channel.read().await?)? {
        let part = read_part(runtime, &want)?;
        channel.send(part).await?;
    }
    Ok(())
}

/// Empty when the file is not here.
fn read_part(runtime: &Profile, want: &Want) -> io::Result<Vec<u8>> {
    let path = {
        let runtime = profile(runtime)?;
        let media = runtime.store.find_authored_media(&want.id);
        let media = media.map_err(io::Error::other)?;
        let path = media.map(|media| asset_path(&runtime.root, &media));
        path.transpose().map_err(io::Error::other)?
    };
    let mut part = Vec::new();
    let Some(path) = path else { return Ok(part) };
    match fs::File::open(path) {
        Ok(mut file) => {
            file.seek(SeekFrom::Start(want.from))?;
            file.take(PART as u64).read_to_end(&mut part)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(part)
}
