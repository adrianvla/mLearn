//! Makes items and answers out of imported rows. The import goes through here with the files at hand,
//! and so does everything that is worked out again later.
use crate::{
    Runtime,
    exchange_source::{Issues, StagedMedia},
    exchange_write::{card_of, now_ms},
    execution::Failure,
    imported::layouts::{self, Kind, Layout, lock},
    imported::recognize::{Reader, Readers, cut},
};
use mlearn_core::{
    CardSource, Cell, CellFile, ExchangeIssueReason, ExchangeTally, ExternalStorageRef,
    ImportedReview, MaterialAudioBinding, MaterialContent, MaterialId, MaterialMediaImport,
    MaterialMediaKind,
    history::Understood,
    package::{MAX_NOTE_BYTES, NoteMatch, NoteText},
};
use mlearn_storage::{ExchangeOutcome, ExchangeRecord, ExchangeText, PAYLOAD_BYTES, Reading};
use serde_json::{Map, Value};
use std::sync::Mutex;

/// How many files of one note are taken in.
const FILES: usize = 8;
/// The answers of so many notes are saved at once. Each time the disk is waited for, and meanwhile
/// everybody else waits for the profile.
const SAVED: usize = 16;
/// Marks a card whose recordings and pictures were out of reach when it was made.
const WITHOUT_FILES: &str = "-";

/// Finds a file that a note names. Nothing if it is not there or is no picture or recording.
pub(crate) type Files<'a> = dyn FnMut(&str) -> Result<Option<StagedMedia>, Failure> + 'a;

/// One past review: the row it belongs to, its name there, and what was answered.
pub(crate) type PastReview = (String, String, ImportedReview);

/// A row as the reader of its source gives it.
pub(crate) struct ImportedRow {
    pub source: CardSource,
    /// Names the row for good, so that it comes once however often it is imported.
    pub origin: String,
    pub cells: Vec<Cell>,
    /// Each cell as it came.
    pub raw: Vec<String>,
    /// Oldest first.
    pub history: Vec<PastReview>,
    pub modified: i64,
    /// What else the source says about the row. It is kept with the item.
    pub about: Value,
    /// The item here that a new row was written from.
    pub written_from: Option<MaterialId>,
    /// Where the row lives outside, if it is surely there.
    pub membership: Option<(ExternalStorageRef, String)>,
}

/// What the cells of a row say, as its setup names them.
struct Said {
    text: ExchangeText,
    /// The first sound of the column that holds it.
    recording: Option<String>,
    /// The places of the columns that are there for their files. What they name goes before the rest.
    shown: [Option<usize>; 2],
    unmapped: Map<String, Value>,
}

fn said(layout: &Layout, names: &[String], row: &ImportedRow) -> Said {
    let columns = &layout.setup.columns;
    let place = |name: &Option<String>| names.iter().position(|own| Some(own) == name.as_ref());
    let cell = |name: &Option<String>| row.cells.get(place(name)?);
    let sounded = |name: &Option<String>| cell(name).and_then(|cell| cell.sounded.clone());
    let plain = |name: &Option<String>| cell(name).map(|cell| cell.text.clone());
    let named = [
        &columns.word,
        &columns.reading,
        &columns.meaning,
        &columns.sound,
        &columns.sentence,
        &columns.picture,
    ];
    let rest = names.iter().zip(&row.raw).filter(|(name, value)| {
        let is_named = named.iter().any(|named| named.as_ref() == Some(*name));
        !is_named && !value.trim().is_empty()
    });
    let unmapped = rest.map(|(name, value)| (name.clone(), Value::String(value.clone())));
    let sentence = plain(&columns.sentence);
    let phrase = match &columns.word {
        Some(_) => plain(&columns.word),
        None => sentence.clone(),
    };
    let lines = |text: String| text.lines().take(16).map(str::to_owned).collect();
    Said {
        recording: cell(&columns.sound)
            .and_then(|cell| cell.sounds().next())
            .map(str::to_owned),
        shown: [place(&columns.sound), place(&columns.picture)],
        text: ExchangeText {
            phrase: phrase.unwrap_or_default(),
            // The word itself can say how it sounds.
            sound: sounded(&columns.reading)
                .or_else(|| plain(&columns.reading))
                .or_else(|| sounded(&columns.word)),
            meaning: plain(&columns.meaning),
            context: None,
            notes: None,
            examples: sentence.filter(|_| columns.word.is_some()).map(lines),
        },
        unmapped: unmapped.collect(),
    }
}

/// What became of some rows of one layout.
pub(crate) enum Worked {
    Done(ExchangeTally),
    /// Nobody decided yet what they are. They stay as they are.
    Open,
    /// The package failed on them. They stay as they are.
    Unread,
}

pub(crate) struct Worker<'a> {
    pub runtime: &'a Mutex<Runtime>,
    pub readers: &'a Readers,
}

impl<'a> Worker<'a> {
    pub fn new(runtime: &'a Mutex<Runtime>, readers: &'a Readers) -> Self {
        Self { runtime, readers }
    }

    /// Which word each note is about, or nothing if the package failed on them. Only a note with a
    /// word is matched.
    fn matched(
        &self,
        reader: &Reader,
        layout: &Layout,
        all: &[Said],
    ) -> Result<Option<Vec<Option<NoteMatch>>>, Failure> {
        if layout.setup.columns.word.is_none() {
            return Ok(Some(all.iter().map(|_| None).collect()));
        }
        let short = |text: &str| cut(text, MAX_NOTE_BYTES).to_owned();
        let notes = all.iter().map(|said| NoteText {
            form: short(said.text.phrase.lines().next().unwrap_or_default()),
            sound: short(said.text.sound.as_deref().unwrap_or_default()),
            meaning: short(said.text.meaning.as_deref().unwrap_or_default()),
            text: String::new(),
        });
        match self.readers.matched(reader, notes.collect()) {
            Ok(found) => Ok(Some(found.into_iter().map(Some).collect())),
            Err(error @ (Failure::Busy | Failure::Cancelled)) => Err(error),
            Err(error) => {
                eprintln!("{} did not match imported rows: {error}", reader.id);
                Ok(None)
            }
        }
    }

    /// Makes these rows of one layout what the layout says they are.
    pub fn work_out(
        &self,
        layout: &Layout,
        kind: &Kind,
        rows: &[ImportedRow],
        mut files: Option<&mut Files<'_>>,
        issues: &mut Issues,
    ) -> Result<Worked, Failure> {
        let mut tally = ExchangeTally::default();
        let mark = layout.mark(kind, self.readers)?;
        let width = rows.iter().map(|row| row.cells.len()).max();
        let names = layouts::column_names(kind, width.unwrap_or(0));
        let all: Vec<_> = rows.iter().map(|row| said(layout, &names, row)).collect();
        if layout.setup.left_out {
            for (row, said) in rows.iter().zip(all) {
                self.leave_out(row, said, &mark)?;
            }
            return Ok(Worked::Done(tally));
        }
        let language = layout.setup.language.as_ref();
        let reader = language.and_then(|one| self.readers.get(one.package_id.as_deref()?));
        let Some(reader) = reader.filter(|_| layout.is_importable(self.readers)) else {
            return Ok(Worked::Open);
        };
        let Some(found) = self.matched(reader, layout, &all)? else {
            return Ok(Worked::Unread);
        };
        let mut readings = Vec::new();
        for ((row, said), found) in rows.iter().zip(all).zip(found) {
            if said.text.phrase.is_empty() {
                issues.add(ExchangeIssueReason::MissingField, &kind.name);
                self.leave_out(row, said, &mark)?;
                continue;
            }
            let subject: String = said.text.phrase.chars().take(60).collect();
            for name in said.unmapped.keys().filter(|_| files.is_some()) {
                issues.add(ExchangeIssueReason::Unmapped, name);
            }
            let made = Made {
                worker: self,
                reader,
                mark: &mark,
            };
            match made.card(row, said, found.as_ref(), &mut files, issues) {
                Ok((outcome, reading)) => {
                    readings.extend(reading.map(|reading| (subject.clone(), reading)));
                    if readings.len() == SAVED {
                        tally.reviews += self.save(std::mem::take(&mut readings), issues)?;
                    }
                    match outcome {
                        ExchangeOutcome::Created => tally.created += 1,
                        ExchangeOutcome::Updated { .. } => tally.updated += 1,
                        ExchangeOutcome::Reused => tally.reused += 1,
                        ExchangeOutcome::Conflict => {
                            issues.add(ExchangeIssueReason::Conflict, &subject);
                        }
                    }
                }
                Err(_) => issues.add(ExchangeIssueReason::Invalid, &subject),
            }
        }
        tally.reviews += self.save(readings, issues)?;
        Ok(Worked::Done(tally))
    }

    /// Saves the copied answers of some notes, each with what the note is called, and says how many
    /// were new. One that is refused does not cost the others.
    fn save(&self, readings: Vec<(String, Reading)>, issues: &mut Issues) -> Result<u32, Failure> {
        let together = readings.iter().map(|(_, reading)| reading.clone());
        let store = &mut lock(self.runtime)?.store;
        if let Ok(added) = store.import_readings(together.collect()) {
            return Ok(added);
        }
        let mut added = 0;
        for (subject, reading) in readings {
            match store.import_readings(vec![reading]) {
                Ok(one) => added += one,
                Err(_) => issues.add(ExchangeIssueReason::Invalid, &subject),
            }
        }
        Ok(added)
    }

    /// The item stays, is not asked, and its copied answers prove nothing. A row that has no item
    /// gets none.
    fn leave_out(&self, row: &ImportedRow, said: Said, mark: &str) -> Result<(), Failure> {
        let mut runtime = lock(self.runtime)?;
        let Some(link) = runtime.store.exchange_link(&row.origin).map_err(Failure::from)? else {
            return Ok(());
        };
        let Ok(material) = runtime.store.material(&link.material_id) else {
            return Ok(());
        };
        let read = reading(
            runtime.store.copied_reading(&material.id).map_err(Failure::from)?,
            mark,
        );
        let silent = Reading {
            item: material.id.clone(),
            read,
            answers: Vec::new(),
            meant: Vec::new(),
        };
        runtime
            .store
            .import_readings(vec![silent])
            .map_err(Failure::from)?;
        // What the learner captured from a text is theirs, whatever becomes of the deck.
        if material.content.source.is_some() {
            return Ok(());
        }
        let mut content = material.content;
        content.attachments.clear();
        let record = ExchangeRecord {
            origin: row.origin.clone(),
            format: row.source.into(),
            material_id: None,
            text: ExchangeText {
                phrase: content.phrase.clone(),
                ..ExchangeText::default()
            },
            content,
            media_imports: Vec::new(),
            payload: payload(row, said.unmapped),
            peer_modified: Some(row.modified),
            read_by: mark.to_owned(),
            linked: Vec::new(),
            membership: None,
            excluded: true,
            now_ms: now_ms(),
        };
        runtime.import_exchange_item(record).map(|_| ())
    }
}

/// What the source says beside the item. A column that says too much keeps its name only: never a part
/// of it, which would look like the whole. The row itself stays as it came where it was imported.
fn payload(row: &ImportedRow, mut unmapped: Map<String, Value>) -> Value {
    let size = |unmapped: &Map<String, Value>| {
        let size = |value: &Value| value.to_string().len();
        size(&row.about)
            + unmapped
                .iter()
                .map(|(name, value)| name.len() * 2 + size(value) + 8)
                .sum::<usize>()
    };
    while size(&unmapped) > PAYLOAD_BYTES {
        let largest = unmapped.iter_mut().filter(|(_, value)| !value.is_null());
        let Some((_, value)) = largest.max_by_key(|(_, value)| value.to_string().len()) else {
            break;
        };
        *value = Value::Null;
    }
    let mut payload = row.about.clone();
    payload["unmapped"] = Value::Object(unmapped);
    payload
}

/// The reading that comes after what is here, unless it is the same one.
fn reading(latest: Option<Understood>, mark: &str) -> Understood {
    match latest {
        Some(latest) if latest.by == mark => latest,
        latest => Understood {
            n: latest.map_or(1, |latest| latest.n + 1),
            by: mark.to_owned(),
        },
    }
}

struct Made<'a> {
    worker: &'a Worker<'a>,
    reader: &'a Reader,
    mark: &'a str,
}

impl Made<'_> {
    fn card(
        &self,
        row: &ImportedRow,
        said: Said,
        found: Option<&NoteMatch>,
        files: &mut Option<&mut Files<'_>>,
        issues: &mut Issues,
    ) -> Result<(ExchangeOutcome, Option<Reading>), Failure> {
        let package = self.reader.id.clone();
        let target = found.and_then(|found| Some(found.item.as_ref()?.to_string()));
        let mut wanted: Vec<_> = row.cells.iter().enumerate().collect();
        wanted.sort_by_key(|(at, _)| !said.shown.contains(&Some(*at)));
        let wanted: Vec<_> = wanted.iter().flat_map(|(_, cell)| &cell.files).collect();
        let mut media = Vec::new();
        for name in wanted.iter().map(|file| CellFile::name(file)) {
            let Some(files) = files else { break };
            if media.len() == FILES {
                issues.add(ExchangeIssueReason::Invalid, "more than eight media files");
                break;
            }
            match files(name)? {
                Some(file) => media.push(file),
                None => issues.add(ExchangeIssueReason::MissingMedia, name),
            }
        }
        // Only the recording of the word says the word.
        let binding = |file: &StagedMedia| {
            let is_word = file.kind == MaterialMediaKind::Audio
                && said.recording.as_ref() == Some(&file.name);
            is_word.then(|| MaterialAudioBinding {
                package_id: package.clone(),
                item_id: target.clone(),
                phrase: said.text.phrase.clone(),
            })
        };
        let media_imports = media.iter().map(|file| MaterialMediaImport {
            path: file.path.to_string_lossy().into_owned(),
            kind: file.kind,
            name: file.name.clone(),
            segment: None,
            audio_binding: binding(file),
        });
        let media_imports: Vec<_> = media_imports.collect();
        let has_files = files.is_some() || wanted.is_empty();
        let content = MaterialContent {
            package_revision: target
                .as_ref()
                .map(|_| self.reader.work.package.revision())
                .transpose()?,
            item_id: target,
            ..card_of(&said.text, package)
        };
        let record = ExchangeRecord {
            material_id: row.written_from.clone(),
            origin: row.origin.clone(),
            format: row.source.into(),
            content,
            text: said.text,
            media_imports,
            payload: payload(row, said.unmapped),
            peer_modified: Some(row.modified),
            read_by: if has_files {
                self.mark.to_owned()
            } else {
                format!("{}{WITHOUT_FILES}", self.mark)
            },
            linked: Vec::new(),
            membership: row.membership.clone(),
            excluded: false,
            now_ms: now_ms(),
        };
        let (outcome, id, too_large) = lock(self.worker.runtime)?.import_exchange_item(record)?;
        let left_out = match &outcome {
            ExchangeOutcome::Updated { left_out } => left_out.as_slice(),
            _ => &[],
        };
        for name in too_large.iter().chain(left_out) {
            issues.add(ExchangeIssueReason::MissingMedia, name);
        }
        let is_vague = found.is_some_and(|found| found.item.is_some() && found.senses.is_empty());
        Ok((outcome, self.copied(row, id, is_vague)?))
    }

    /// The past reviews of a card as they are read now.
    fn copied(
        &self,
        row: &ImportedRow,
        id: MaterialId,
        is_vague: bool,
    ) -> Result<Option<Reading>, Failure> {
        let (material, latest) = {
            let runtime = lock(self.worker.runtime)?;
            // The learner removed it. Importing again does not bring it back.
            let Ok(material) = runtime.store.material(&id) else {
                return Ok(None);
            };
            (material, runtime.store.copied_reading(&id).map_err(Failure::from)?)
        };
        if row.history.is_empty() && latest.is_none() {
            return Ok(None);
        }
        let read = reading(latest, self.mark);
        // An item that was captured here can belong to another package than the setup names.
        let package = &material.content.package_id;
        let reader = self.worker.readers.get(package).unwrap_or(self.reader);
        let (answers, meant) = {
            let _slot = self.worker.readers.turn()?;
            reader.work.copied_answers(
                &material,
                &row.history,
                Some(&read),
                // An item from here can say itself which sense it is about.
                is_vague && material.content.sense.is_none(),
            )?
        };
        Ok(Some(Reading {
            item: id,
            read,
            answers,
            meant,
        }))
    }
}
