//! Writes Material to an mLearn archive or an Anki package. The runtime is locked one page at a
//! time; the destination appears only once the whole file has been written.
use crate::{
    Runtime,
    exchange_archive::{
        ArchiveItem, ArchiveMedia, ArchiveOrigin, ArchiveReview, FORMAT, MANIFEST, VERSION,
    },
    exchange_source::io,
    execution::Failure,
    material_media::asset_path,
};
use mlearn_core::{
    ExchangeExportFormat, ExchangeExported, ExchangeFormat, MaterialId, MaterialMediaKind,
};
use mlearn_storage::{
    ExchangeEntry,
    anki_collection::{
        AnkiDeckExport, AnkiNote, OWN_FIELDS, OWN_TYPE, own_kind, write_anki_collection,
    },
    anki_source::SourceNote,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use zip::{CompressionMethod, write::SimpleFileOptions};

const PAGE: u32 = 200;

fn lock(runtime: &Arc<Mutex<Runtime>>) -> Result<std::sync::MutexGuard<'_, Runtime>, Failure> {
    runtime
        .lock()
        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
}

fn zipped(error: zip::result::ZipError) -> Failure {
    Failure::Operation(format!("Export failed: {error}"))
}

fn pages(
    runtime: &Arc<Mutex<Runtime>>,
    mut each: impl FnMut(ExchangeEntry, &Runtime) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let mut after: Option<String> = None;
    loop {
        let guard = lock(runtime)?;
        let page = guard
            .store
            .exchange_export_page(after.as_deref(), PAGE)
            .map_err(|e| Failure::Operation(e.to_string()))?;
        let Some(last) = page.last() else {
            return Ok(());
        };
        after = Some(last.material.id.0.clone());
        for entry in page {
            each(entry, &guard)?;
        }
    }
}

fn media_file(kind: MaterialMediaKind, id: &str, name: &str) -> String {
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or(match kind {
            MaterialMediaKind::Image => "img",
            MaterialMediaKind::Audio => "audio",
            MaterialMediaKind::Video => "video",
        });
    let stem: String = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(40)
        .collect();
    format!("{stem}.{extension}")
}

fn archive(runtime: &Arc<Mutex<Runtime>>, output: fs::File) -> Result<ExchangeExported, Failure> {
    let mut zip = zip::ZipWriter::new(output);
    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    zip.start_file(MANIFEST, deflated).map_err(zipped)?;
    write!(
        zip,
        "{{\"format\":\"{FORMAT}\",\"version\":{VERSION},\"items\":["
    )
    .map_err(io)?;
    let mut media: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut counts = ExchangeExported {
        items: 0,
        media: 0,
        reviews: 0,
    };
    pages(runtime, |entry, guard| {
        let mut files = Vec::new();
        for asset in entry.material.files() {
            let file = media_file(asset.kind, &asset.id.0, &asset.name);
            media
                .entry(file.clone())
                .or_insert(asset_path(&guard.root, asset)?);
            files.push(ArchiveMedia {
                file,
                kind: asset.kind,
                name: asset.name.clone(),
            });
        }
        counts.reviews += entry.reviews.len() as u32;
        let item = ArchiveItem {
            id: entry.material.id.0,
            content: entry.material.content,
            media: files,
            origins: entry
                .origins
                .into_iter()
                .map(|(origin, format, payload)| ArchiveOrigin {
                    origin,
                    format,
                    payload,
                })
                .collect(),
            reviews: entry
                .reviews
                .into_iter()
                .map(|(origin, id, review)| ArchiveReview { origin, id, review })
                .collect(),
        };
        if counts.items > 0 {
            zip.write_all(b",").map_err(io)?;
        }
        serde_json::to_writer(&mut zip, &item).map_err(|e| Failure::Operation(e.to_string()))?;
        counts.items += 1;
        Ok(())
    })?;
    zip.write_all(b"]}").map_err(io)?;
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true);
    for (file, path) in media {
        zip.start_file(format!("media/{file}"), stored)
            .map_err(zipped)?;
        std::io::copy(&mut fs::File::open(path).map_err(io)?, &mut zip).map_err(io)?;
        counts.media += 1;
    }
    zip.finish().map_err(zipped)?.sync_all().map_err(io)?;
    Ok(counts)
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// The number and the mark of the note that an item becomes. They follow from the item alone, so an
/// import knows it again on every device that has the item.
fn own_note(item: &str) -> (i64, String) {
    let digest = Sha256::digest(item.as_bytes());
    let number = i64::from_be_bytes(digest[..8].try_into().unwrap_or_default());
    let mark = format!("{digest:x}")[..10].to_owned();
    (
        1_000_000_000_000 + number.rem_euclid(1_000_000_000_000),
        mark,
    )
}

/// The items here by the notes that they become in an export.
pub(crate) struct Written {
    numbers: BTreeMap<i64, MaterialId>,
    marks: BTreeMap<String, MaterialId>,
}

impl Written {
    pub fn read(runtime: &Mutex<Runtime>) -> Result<Self, Failure> {
        let items = {
            let runtime = runtime
                .lock()
                .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?;
            runtime.store.material_ids()
        };
        let items = items.map_err(|error| Failure::Operation(error.to_string()))?;
        let (mut numbers, mut marks) = (BTreeMap::new(), BTreeMap::new());
        for item in items {
            let (number, mark) = own_note(&item.0);
            numbers.insert(number, item.clone());
            marks.insert(mark, item);
        }
        Ok(Self { numbers, marks })
    }

    /// Whether a note looks like one of these. Most do not, and then no item has to be looked at.
    pub fn is_possible(note: &SourceNote) -> bool {
        let is_sign = |sign: u8| sign.is_ascii_digit() || (b'a'..=b'f').contains(&sign);
        note.kind == own_kind() || note.guid.len() == 10 && note.guid.bytes().all(is_sign)
    }

    /// The item that a note was written from. A running Anki does not tell the mark, so there the
    /// number counts, and only for the note type of mLearn: other notes could have it by chance.
    pub fn item(&self, note: &SourceNote) -> Option<&MaterialId> {
        if note.guid.is_empty() {
            self.numbers
                .get(&note.id)
                .filter(|_| note.kind == own_kind())
        } else {
            self.marks.get(&note.guid)
        }
    }
}

fn anki_note(
    entry: ExchangeEntry,
    media: &mut BTreeMap<String, PathBuf>,
    root: &Path,
    now: i64,
) -> Result<AnkiNote, Failure> {
    let anki = entry
        .origins
        .iter()
        .find(|(_, format, _)| *format == ExchangeFormat::Anki);
    let (own_id, own_guid) = own_note(&entry.material.id.0);
    let id = anki
        .and_then(|(origin, _, _)| origin.strip_prefix("anki:note:")?.parse().ok())
        .unwrap_or(own_id);
    let guid = anki
        .and_then(|(_, _, payload)| payload["guid"].as_str().map(str::to_owned))
        .filter(|guid| !guid.is_empty())
        .unwrap_or(own_guid);
    let tags = anki
        .and_then(|(_, _, payload)| {
            payload["tags"].as_array().map(|tags| {
                tags.iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect()
            })
        })
        .unwrap_or_else(|| vec!["mlearn".to_owned()]);
    let mut references = String::new();
    for asset in entry.material.files() {
        let name = media_file(asset.kind, &asset.id.0, &asset.name);
        references.push_str(&match asset.kind {
            MaterialMediaKind::Image => format!("<img src=\"{name}\">"),
            MaterialMediaKind::Audio | MaterialMediaKind::Video => format!("[sound:{name}]"),
        });
        if !media.contains_key(&name) {
            let path = asset_path(root, asset)?;
            media.insert(name, path);
        }
    }
    let content = &entry.material.content;
    let reviews = entry
        .reviews
        .into_iter()
        .map(|(_, review_id, review)| {
            let id = review_id
                .strip_prefix("anki:revlog:")
                .and_then(|id| id.parse().ok())
                .unwrap_or(review.answered_at_ms);
            (id, review)
        })
        .collect();
    Ok(AnkiNote {
        id,
        guid,
        note_type: OWN_TYPE.into(),
        fields: vec![
            ("Phrase".into(), escape(&content.phrase)),
            ("Reading".into(), escape(&content.sound)),
            ("Meaning".into(), escape(&content.meaning)),
            ("Context".into(), escape(&content.context)),
            ("Notes".into(), escape(&content.notes)),
            (
                "Examples".into(),
                content
                    .examples
                    .iter()
                    .map(|e| escape(e))
                    .collect::<Vec<_>>()
                    .join("<br>"),
            ),
            ("Media".into(), references),
        ],
        tags,
        modified: now / 1000,
        reviews,
    })
}

fn anki(
    runtime: &Arc<Mutex<Runtime>>,
    output: fs::File,
    now: i64,
) -> Result<ExchangeExported, Failure> {
    let mut notes = Vec::new();
    let mut media = BTreeMap::new();
    pages(runtime, |entry, guard| {
        notes.push(anki_note(entry, &mut media, &guard.root, now)?);
        Ok(())
    })?;
    let directory = tempfile::tempdir().map_err(io)?;
    let collection = directory.path().join("collection.anki2");
    let deck = AnkiDeckExport {
        deck: "mLearn".into(),
        note_type: OWN_TYPE.into(),
        field_names: OWN_FIELDS.map(str::to_owned).to_vec(),
        notes,
    };
    write_anki_collection(&collection, &deck, now)
        .map_err(|e| Failure::Operation(e.to_string()))?;
    let mut zip = zip::ZipWriter::new(output);
    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    zip.start_file("collection.anki2", deflated)
        .map_err(zipped)?;
    std::io::copy(&mut fs::File::open(&collection).map_err(io)?, &mut zip).map_err(io)?;
    let names: BTreeMap<String, String> = media
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (index.to_string(), name.clone()))
        .collect();
    zip.start_file("media", deflated).map_err(zipped)?;
    serde_json::to_writer(&mut zip, &names).map_err(|e| Failure::Operation(e.to_string()))?;
    for (index, (_, path)) in media.iter().enumerate() {
        zip.start_file(index.to_string(), deflated)
            .map_err(zipped)?;
        std::io::copy(&mut fs::File::open(path).map_err(io)?, &mut zip).map_err(io)?;
    }
    zip.finish().map_err(zipped)?.sync_all().map_err(io)?;
    Ok(ExchangeExported {
        items: deck.notes.len() as u32,
        media: media.len() as u32,
        reviews: deck
            .notes
            .iter()
            .map(|note| note.reviews.len() as u32)
            .sum(),
    })
}

pub(crate) fn export(
    runtime: &Arc<Mutex<Runtime>>,
    path: &str,
    format: ExchangeExportFormat,
    now: i64,
) -> Result<ExchangeExported, Failure> {
    let destination = Path::new(path);
    let parent = destination
        .parent()
        .filter(|parent| !path.is_empty() && path.len() <= 4096 && parent.is_dir())
        .ok_or_else(|| {
            Failure::Protocol(
                "exchange_rejected",
                "Choose a folder to save the export in".into(),
            )
        })?;
    let temporary = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
    let output = temporary.reopen().map_err(io)?;
    let exported = match format {
        ExchangeExportFormat::MlearnArchive => archive(runtime, output)?,
        ExchangeExportFormat::AnkiPackage | ExchangeExportFormat::AnkiCollection => {
            anki(runtime, output, now)?
        }
    };
    temporary
        .persist(destination)
        .map_err(|error| io(error.error))?;
    Ok(exported)
}
