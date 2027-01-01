//! Notes from Anki that are staged: read from a package (.apkg/.colpkg) of either format or from a
//! running Anki, with a way to get at the files they name.
use crate::{
    anki_connect::Peer,
    anki_rows,
    exchange::peer_failure,
    exchange_source::{Issues, Source, StagedMedia, io, media_kind, rejected},
    execution::Failure,
    imported::layouts::{Layouts, Samples},
    imported::recognize::Refused,
};
use mlearn_core::{EXCHANGE_ENTRIES, EXCHANGE_ITEMS, ExchangeIssueReason};
use mlearn_storage::{
    LayoutKey,
    anki_source::{AnkiSource, media_list, package_version, read_anki_source},
    anki_text,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};
use tempfile::TempDir;

const COLLECTION_BYTES: u64 = 256 * 1024 * 1024;
const MEDIA_BYTES: u64 = 128 * 1024 * 1024;
const LIST_BYTES: u64 = 64 * 1024 * 1024;
/// The note about the version is two bytes long.
const META_BYTES: u64 = 1024;

enum Files {
    Package {
        source: Box<Source>,
        /// The name of each file with the entry that holds it.
        names: BTreeMap<String, String>,
        is_packed: bool,
    },
    Peer(Peer),
}

pub(crate) struct StagedAnki {
    pub source: AnkiSource,
    /// What is looked at of them. They do not change, so it is read once.
    pub samples: Arc<Samples>,
    /// Found the first time they are asked for.
    pub layouts: Option<Layouts>,
    /// Those that are found while there are more to find.
    pub begun: Option<Layouts>,
    /// What the learner said about these notes since they were staged. It holds once they are taken in.
    pub decided: BTreeSet<LayoutKey>,
    /// What the learner said that a column is not. It only steers what is asked next.
    pub refused: BTreeMap<LayoutKey, Refused>,
    files: Files,
    /// Holds the files of the notes that are just taken in, and is removed with this.
    directory: TempDir,
    counter: usize,
}

pub(crate) fn is_anki(source: &mut Source) -> bool {
    [
        "collection.anki2",
        "collection.anki21",
        "collection.anki21b",
        "meta",
    ]
    .iter()
    .any(|name| source.contains(name))
}

/// The collection a package means, and whether it is compressed. Newer packages also hold an old
/// collection with one invented note, so the old one is never taken in place of a missing new one.
fn collection(source: &mut Source, staging: &Path) -> Result<(&'static str, bool), Failure> {
    let note = staging.join("meta");
    if !source.extract("meta", &note, META_BYTES)? {
        if source.contains("collection.anki21b") {
            return Err(rejected("The archive is damaged"));
        }
        let name = if source.contains("collection.anki21") {
            "collection.anki21"
        } else {
            "collection.anki2"
        };
        return Ok((name, false));
    }
    match package_version(&std::fs::read(&note).map_err(io)?) {
        Some(1) => Ok(("collection.anki2", false)),
        Some(2) => Ok(("collection.anki21", false)),
        Some(3) => Ok(("collection.anki21b", true)),
        Some(_) => Err(Failure::Protocol(
            "exchange_newer_anki",
            "This file was made by a newer Anki than mLearn can read".into(),
        )),
        None => Err(rejected("The archive is damaged")),
    }
}

fn media_names(
    source: &mut Source,
    staging: &Path,
    is_packed: bool,
) -> Result<BTreeMap<String, String>, Failure> {
    if !is_packed {
        // Some programs write a package without a list.
        let Some(list) = source.text("media", staging, LIST_BYTES)? else {
            return Ok(BTreeMap::new());
        };
        let list: BTreeMap<String, String> = serde_json::from_str(&list)
            .map_err(|_| rejected("The package's media list can't be read"))?;
        return Ok(list
            .into_iter()
            .map(|(entry, name)| (name, entry))
            .collect());
    }
    let list = staging.join("media-list");
    if !source.unpack("media", &list, LIST_BYTES)? {
        return Ok(BTreeMap::new());
    }
    let names = media_list(&std::fs::read(&list).map_err(io)?, EXCHANGE_ENTRIES);
    let names = names.map_err(|error| rejected(&error.to_string()))?;
    let names = names.into_iter().enumerate();
    Ok(names
        .map(|(entry, name)| (name, entry.to_string()))
        .collect())
}

impl StagedAnki {
    pub fn package(mut source: Source, directory: TempDir) -> Result<Self, Failure> {
        let staging = directory.path();
        let (name, is_packed) = collection(&mut source, staging)?;
        let file = staging.join("collection.sqlite");
        let is_there = if is_packed {
            source.unpack(name, &file, COLLECTION_BYTES)?
        } else {
            source.extract(name, &file, COLLECTION_BYTES)?
        };
        if !is_there {
            return Err(rejected("The archive is damaged"));
        }
        let anki = read_anki_source(&file, EXCHANGE_ITEMS);
        let anki = anki.map_err(|error| rejected(&error.to_string()))?;
        std::fs::remove_file(&file).map_err(io)?;
        let names = media_names(&mut source, staging, is_packed)?;
        Ok(Self {
            samples: Arc::new(anki_rows::staged(&anki)),
            source: anki,
            layouts: None,
            begun: None,
            decided: BTreeSet::new(),
            refused: BTreeMap::new(),
            files: Files::Package {
                source: Box::new(source),
                names,
                is_packed,
            },
            directory,
            counter: 0,
        })
    }

    pub fn peer(peer: Peer, source: AnkiSource, directory: TempDir) -> Self {
        Self {
            samples: Arc::new(anki_rows::staged(&source)),
            source,
            layouts: None,
            begun: None,
            decided: BTreeSet::new(),
            refused: BTreeMap::new(),
            files: Files::Peer(peer),
            directory,
            counter: 0,
        }
    }

    /// How many files the notes name and how many reviews they have. Files that a package does not
    /// hold are reported.
    pub fn counts(&self, issues: &mut Issues) -> (u32, u32) {
        let (mut files, mut reviews) = (0, 0);
        for note in &self.source.notes {
            reviews += note
                .cards
                .iter()
                .map(|card| card.reviews.len())
                .sum::<usize>();
            for file in note.values.iter().flat_map(|value| anki_text::files(value)) {
                let name = file.name();
                let is_there = match &self.files {
                    Files::Package { names, .. } => names.contains_key(name),
                    Files::Peer(_) => true,
                };
                if is_there && media_kind(name).is_some() {
                    files += 1;
                } else {
                    issues.add(ExchangeIssueReason::MissingMedia, name);
                }
            }
        }
        (files, u32::try_from(reviews).unwrap_or(u32::MAX))
    }

    /// Gets a file that a note names.
    pub fn file(&mut self, name: &str) -> Result<Option<StagedMedia>, Failure> {
        let Some(kind) = media_kind(name) else {
            return Ok(None);
        };
        self.counter += 1;
        let path = self.directory.path().join(format!("file-{}", self.counter));
        let is_there = match &mut self.files {
            Files::Package {
                source,
                names,
                is_packed,
            } => match names.get(name) {
                Some(entry) => source.media(entry, &path, MEDIA_BYTES, *is_packed)?,
                None => false,
            },
            Files::Peer(peer) => match peer.media(name).map_err(peer_failure)? {
                Some(bytes) => {
                    std::fs::write(&path, bytes).map_err(io)?;
                    true
                }
                None => false,
            },
        };
        if !is_there {
            return Ok(None);
        }
        StagedMedia::supported(path, kind, name.to_owned())
    }

    /// The files of the notes that were just taken in are saved with their cards by now.
    pub fn clear(&mut self) -> Result<(), Failure> {
        for entry in std::fs::read_dir(self.directory.path()).map_err(io)? {
            let path = entry.map_err(io)?.path();
            if path.is_file() {
                std::fs::remove_file(path).map_err(io)?;
            }
        }
        Ok(())
    }
}
