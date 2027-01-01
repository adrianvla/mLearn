//! Reads the notes that Anki gave as rows of cells. Nothing behind this file knows where a row came from.
use crate::{
    Runtime,
    exchange_export::Written,
    exchange_source::Issues,
    execution::Failure,
    imported::layouts::{
        Kind, Kinds, Layout, Marked, Sample, Samples, column_names, lock, spread,
    },
    imported::recognize::SAMPLE,
    imported::work::{Files, ImportedRow, PastReview, Worked, Worker},
};
use mlearn_core::{CardSource, Cell, ImportColumns, ImportedReview, Markup, MaterialId};
use mlearn_storage::{
    ANKI_NOTE,
    anki_collection::{OWN_FIELDS, own_kind},
    anki_front,
    anki_source::{AnkiKind, AnkiReview, AnkiSource, SourceNote},
    anki_storage, anki_text,
};
use std::{cell::OnceCell, collections::BTreeMap, sync::Mutex};

pub(crate) fn kind(kind: &AnkiKind) -> Kind {
    let columns = &kind.look.fields;
    let front = kind.look.fronts.values().next();
    let front = front.map_or_else(Vec::new, |front| anki_front::names(front));
    let annotated = columns.iter();
    let annotated = annotated.filter(|name| anki_front::is_annotated(kind.fronts(), name));
    Kind {
        name: kind.name.clone(),
        columns: columns.clone(),
        front: front.into_iter().map(str::to_owned).collect(),
        annotated: annotated.cloned().collect(),
    }
}

pub(crate) fn kinds(source: &AnkiSource) -> Kinds {
    let known = source.kinds.iter();
    Kinds {
        from: CardSource::Anki,
        kinds: known.map(|(id, known)| (*id, kind(known))).collect(),
        groups: source.decks.clone(),
    }
}

/// What the fields hold that mLearn writes itself.
pub(crate) fn own_columns() -> ImportColumns {
    let [word, reading, meaning, _, _, sentence, sound] = OWN_FIELDS.map(|name| Some(name.into()));
    ImportColumns {
        word,
        reading,
        meaning,
        sound,
        sentence,
        picture: None,
    }
}

fn cells(kind: &AnkiKind, note: &SourceNote) -> Vec<Cell> {
    anki_front::cells(kind.fronts(), &kind.look.fields, &note.values)
}

/// Adds the fields of a note to the most markup that each field has, by its place.
fn note_markup(most: &mut BTreeMap<usize, Marked>, kind: &AnkiKind, fields: &[String]) {
    for (at, field) in fields.iter().enumerate() {
        let markup = anki_text::markup(field);
        if markup > most.get(&at).map_or(Markup::None, |one| one.markup) {
            let row = anki_front::cells(kind.fronts(), &kind.look.fields, fields);
            most.insert(at, Marked { markup, row });
        }
    }
}

/// Some of the staged notes of every type in every deck.
pub(crate) fn staged(source: &AnkiSource) -> Samples {
    let mut all: BTreeMap<_, Vec<&SourceNote>> = BTreeMap::new();
    for note in &source.notes {
        all.entry((note.kind, note.deck())).or_default().push(note);
    }
    let samples = all.into_iter().map(|(key, notes)| {
        let kind = source.kinds.get(&key.0).cloned().unwrap_or_default();
        let some = spread(&notes).into_iter();
        let mut markup = BTreeMap::new();
        for note in &notes {
            note_markup(&mut markup, &kind, &note.values);
        }
        let one = Sample {
            count: notes.len() as u32,
            rows: some.map(|note| cells(&kind, note)).collect(),
            markup,
        };
        (key, one)
    });
    Samples(samples.collect())
}

/// The notes that are here already. `is_read`: each of them is looked at, as a setup needs it.
pub(crate) fn kept(
    runtime: &Mutex<Runtime>,
    source: &AnkiSource,
    is_read: bool,
) -> Result<Samples, Failure> {
    let runtime = lock(runtime)?;
    let counts = runtime.store.anki_counts().map_err(Failure::from)?;
    let samples = counts.into_iter().map(|((id, deck), count)| {
        let kind = source.kinds.get(&id).cloned().unwrap_or_default();
        let some = runtime.store.anki_sample(id, deck, SAMPLE as u32);
        let some = some.map_err(Failure::from)?;
        let mut found = BTreeMap::new();
        if is_read {
            let look = |fields: &[String]| note_markup(&mut found, &kind, fields);
            runtime.store.anki_fields(id, deck, look).map_err(Failure::from)?;
        }
        let one = Sample {
            count,
            rows: some.iter().map(|note| cells(&kind, note)).collect(),
            markup: found,
        };
        Ok(((id, deck), one))
    });
    Ok(Samples(samples.collect::<Result<_, Failure>>()?))
}

/// The reviews of a note with what the front of each card showed when its review was first read.
fn history(kind: &AnkiKind, names: &[String], note: &SourceNote) -> Vec<PastReview> {
    let values = anki_front::values(kind.fronts(), names, &note.values);
    let look = |review: &AnkiReview| review.look.and_then(|id| kind.looks.get(&id));
    let shown = |review: &AnkiReview, ord: i64| {
        let look = look(review).unwrap_or(&kind.look);
        anki_front::of_note(look.fronts.get(&ord)?, &look.named(names, &values))
    };
    let origin = format!("{ANKI_NOTE}{}", note.id);
    let mut all = Vec::new();
    for card in note.cards.iter().filter(|card| !card.reviews.is_empty()) {
        let mut fronts = BTreeMap::new();
        all.extend(card.reviews.iter().map(|review| {
            let front = fronts
                .entry(review.look)
                .or_insert_with(|| shown(review, card.ord));
            let copied = ImportedReview {
                answered_at_ms: review.id,
                rating: review.ease,
                interval_days: review.interval_days,
                duration_ms: review.duration_ms,
                card: Some(card.id),
                front: front.clone(),
            };
            (origin.clone(), format!("anki:revlog:{}", review.id), copied)
        }));
    }
    all.sort_by_key(|(_, _, review)| review.answered_at_ms);
    all
}

/// Makes rows of notes, and knows which of them were written from an item here.
pub(crate) struct NoteRows<'a> {
    runtime: &'a Mutex<Runtime>,
    written: OnceCell<Written>,
}

impl<'a> NoteRows<'a> {
    pub fn new(runtime: &'a Mutex<Runtime>) -> Self {
        Self {
            runtime,
            written: OnceCell::new(),
        }
    }

    /// The item here that a new note was written from.
    fn written_from(&self, note: &SourceNote, origin: &str) -> Result<Option<MaterialId>, Failure> {
        if !Written::is_possible(note) {
            return Ok(None);
        }
        let link = lock(self.runtime)?.store.exchange_link(origin);
        if link.map_err(Failure::from)?.is_some() {
            return Ok(None);
        }
        let written = match self.written.get() {
            Some(written) => written,
            None => {
                let read = Written::read(self.runtime)?;
                self.written.get_or_init(|| read)
            }
        };
        Ok(written.item(note).cloned())
    }

    fn rows(
        &self,
        kind: &AnkiKind,
        known: &Kind,
        notes: &[SourceNote],
    ) -> Result<Vec<ImportedRow>, Failure> {
        let width = notes.iter().map(|note| note.values.len()).max();
        let names = column_names(known, width.unwrap_or(0));
        let rows = notes.iter().map(|note| {
            let origin = format!("{ANKI_NOTE}{}", note.id);
            // A file that mLearn wrote proves nothing about Anki, unless the note was answered there.
            let is_there = note.kind != own_kind()
                || note.guid.is_empty()
                || note.cards.iter().any(|card| !card.reviews.is_empty());
            Ok(ImportedRow {
                source: CardSource::Anki,
                written_from: self.written_from(note, &origin)?,
                origin,
                cells: cells(kind, note),
                raw: note.values.clone(),
                history: history(kind, &names, note),
                modified: note.modified,
                about: serde_json::json!({"guid": note.guid, "noteType": kind.name, "tags": note.tags}),
                membership: is_there.then(|| (anki_storage(), note.id.to_string())),
            })
        });
        rows.collect()
    }

    /// Makes these notes of one layout what the layout says they are, and keeps how it was done.
    pub fn work_out(
        &self,
        worker: &Worker<'_>,
        layout: &Layout,
        kind: &AnkiKind,
        notes: &[SourceNote],
        files: Option<&mut Files<'_>>,
        issues: &mut Issues,
    ) -> Result<Worked, Failure> {
        let known = self::kind(kind);
        let rows = self.rows(kind, &known, notes)?;
        let worked = worker.work_out(layout, &known, &rows, files, issues)?;
        if let Worked::Done(_) = &worked {
            let mark = layout.mark(&known, worker.readers)?;
            let ids: Vec<_> = notes.iter().map(|note| note.id).collect();
            let store = &mut lock(self.runtime)?.store;
            store.anki_worked(&ids, &mark).map_err(Failure::from)?;
        }
        Ok(worked)
    }
}
