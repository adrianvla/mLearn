//! The setups of the note types: found, chosen by the learner, kept, and found again when a package
//! arrives. Staged notes and those that are already here go through the same functions.
use crate::{
    Runtime,
    anki_recognize::{Found, Group, Readers, SAMPLE, cut},
    execution::Failure,
};
use mlearn_core::{
    AnkiFields, AnkiFinding, AnkiLanguage, AnkiLayout, AnkiLayoutState, AnkiPart, AnkiReason,
    AnkiSetup,
};
use mlearn_storage::{
    LayoutKey, StorageError,
    anki_collection::OWN_FIELDS,
    anki_front,
    anki_source::{AnkiKind, AnkiSource, SourceNote},
    anki_text,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};

const EXAMPLES: usize = 3;
const EXAMPLE_BYTES: usize = 240;
/// Many wide note types show shorter examples, so that the list still fits in one reply.
const VIEW_BYTES: usize = 480 * 1024;
/// More note types and decks than this are no learner's collection.
const LAYOUTS: usize = 1_000;
const NAME_CHARS: usize = 128;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    pub setup: AnkiSetup,
    pub findings: Vec<AnkiFinding>,
    /// The packages it was read with. Others may read the same notes differently.
    packages: Vec<String>,
}

pub(crate) type Layouts = BTreeMap<LayoutKey, Layout>;

pub(crate) fn stored(error: StorageError) -> Failure {
    Failure::Operation(error.to_string())
}

fn refused(message: &str) -> Failure {
    Failure::Protocol("invalid_exchange", message.into())
}

impl Layout {
    fn is_sure(&self, part: AnkiPart) -> bool {
        self.findings.iter().any(|one| one.part == part && one.sure)
    }

    /// Whether its notes become cards. A wrong language or a wrong word would spoil every card, so
    /// both have to be sure. A wrong meaning or sentence shows, and is changed in place.
    pub fn is_importable(&self, readers: &Readers) -> bool {
        let fields = &self.setup.fields;
        let has_text = match &fields.word {
            Some(_) => self.is_sure(AnkiPart::Word),
            None => fields.sentence.is_some() && self.is_sure(AnkiPart::Sentence),
        };
        !self.setup.left_out
            && self.setup.language.is_some()
            && !self.is_waiting(readers)
            && self.is_sure(AnkiPart::Language)
            && has_text
    }

    fn is_waiting(&self, readers: &Readers) -> bool {
        let language = self.setup.language.as_ref();
        language.is_some_and(|language| {
            let package = language.package_id.as_deref();
            package.is_none_or(|id| readers.get(id).is_none())
        })
    }

    fn state(&self, readers: &Readers) -> AnkiLayoutState {
        match () {
            () if self.setup.left_out => AnkiLayoutState::LeftOut,
            // Nobody can read the fields before the package is here, so there is nothing to ask.
            () if self.is_waiting(readers) => AnkiLayoutState::Waiting,
            () if !self.is_importable(readers) => AnkiLayoutState::Unsure,
            () if self.findings.iter().any(|one| !one.sure) => AnkiLayoutState::Unsure,
            () => AnkiLayoutState::Ready,
        }
    }

    /// Names everything that decides what becomes of a note. Another mark: it is worked out again.
    pub fn mark(&self, kind: &AnkiKind, readers: &Readers) -> Result<String, Failure> {
        let language = self.setup.language.as_ref();
        let reader = language.and_then(|one| readers.get(one.package_id.as_deref()?));
        let revision = reader
            .map(|reader| reader.work.package.revision())
            .transpose()?;
        let decides = serde_json::to_vec(&(&self.setup, revision, &kind.fields, &kind.fronts))
            .map_err(|error| Failure::Operation(error.to_string()))?;
        let mut mark = format!("{:x}", Sha256::digest(decides));
        mark.truncate(16);
        Ok(mark)
    }
}

/// The layout a note belongs to.
pub(crate) fn layout_of<T>(
    layouts: &BTreeMap<LayoutKey, T>,
    kind: i64,
    deck: i64,
) -> Option<(LayoutKey, &T)> {
    let own = LayoutKey {
        kind,
        deck: Some(deck),
    };
    let every = LayoutKey { kind, deck: None };
    [own, every]
        .into_iter()
        .find_map(|key| Some((key, layouts.get(&key)?)))
}

pub(crate) fn field_names(kind: &AnkiKind, width: usize) -> Vec<String> {
    let mut names = kind.fields.clone();
    names.extend((names.len()..width).map(|at| format!("Field {}", at + 1)));
    names
}

pub(crate) fn group(kind: &AnkiKind, notes: &[SourceNote]) -> Group {
    let width = notes.iter().map(|note| note.values.len()).max();
    let names = field_names(kind, width.unwrap_or(0));
    let front = kind.fronts.values().next();
    let front = front.map_or_else(Vec::new, |front| anki_front::names(front));
    Group {
        front: front.into_iter().map(str::to_owned).collect(),
        rows: notes
            .iter()
            .map(|note| anki_front::values(kind.fronts.values(), &names, &note.values))
            .collect(),
        names,
    }
}

/// Some of the notes, spread over all of them.
fn spread<'a>(notes: &[&'a SourceNote]) -> Vec<&'a SourceNote> {
    let step = notes.len().div_ceil(SAMPLE).max(1);
    notes.iter().step_by(step).copied().collect()
}

/// Notes by type and deck, with how many there are.
pub(crate) struct Samples(pub BTreeMap<(i64, i64), (u32, Vec<SourceNote>)>);

impl Samples {
    pub fn staged(notes: &[SourceNote]) -> Self {
        let mut all: BTreeMap<_, Vec<&SourceNote>> = BTreeMap::new();
        for note in notes {
            all.entry((note.kind, note.deck())).or_default().push(note);
        }
        let samples = all.into_iter().map(|(key, notes)| {
            let some = spread(&notes).into_iter().cloned().collect();
            (key, (notes.len() as u32, some))
        });
        Self(samples.collect())
    }

    pub fn kept(runtime: &Mutex<Runtime>) -> Result<Self, Failure> {
        let runtime = lock(runtime)?;
        let counts = runtime.store.anki_counts().map_err(stored)?;
        let samples = counts.into_iter().map(|((kind, deck), count)| {
            let some = runtime.store.anki_sample(kind, deck, SAMPLE as u32);
            Ok(((kind, deck), (count, some.map_err(stored)?)))
        });
        Ok(Self(samples.collect::<Result<_, Failure>>()?))
    }

    fn of_kind(&self, kind: i64) -> Vec<(i64, u32, &[SourceNote])> {
        let decks = self.0.range((kind, i64::MIN)..=(kind, i64::MAX));
        let decks = decks.map(|((_, deck), (count, notes))| (*deck, *count, notes.as_slice()));
        let mut decks: Vec<_> = decks.collect();
        decks.sort_by_key(|(deck, count, _)| (std::cmp::Reverse(*count), *deck));
        decks
    }

    pub fn of_layout(&self, key: LayoutKey, layouts: &Layouts) -> (u32, Vec<SourceNote>) {
        let mut found = (0, Vec::new());
        for (deck, count, notes) in self.of_kind(key.kind) {
            if layout_of(layouts, key.kind, deck).is_some_and(|(own, _)| own == key) {
                found.0 += count;
                found.1.extend(notes.iter().cloned());
            }
        }
        found
    }
}

pub(crate) fn lock(
    runtime: &Mutex<Runtime>,
) -> Result<std::sync::MutexGuard<'_, Runtime>, Failure> {
    runtime
        .lock()
        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
}

/// Finds a setup for every note type, and for a deck of it where that is read differently. What is
/// known stays; only decks that it does not cover are looked at. `here` are the note types and decks
/// that notes were taken in from before.
pub(crate) fn find(
    readers: &Readers,
    source: &AnkiSource,
    samples: &Samples,
    known: Layouts,
    here: &BTreeSet<(i64, i64)>,
) -> Result<Layouts, Failure> {
    let kinds: BTreeSet<_> = samples.0.keys().map(|(kind, _)| *kind).collect();
    if samples.0.len() > LAYOUTS {
        return Err(refused("The collection holds more than one import accepts"));
    }
    let packages = readers.revisions()?;
    let mut layouts = known;
    layouts.retain(|key, _| kinds.contains(&key.kind));
    for id in kinds {
        let kind = source.kinds.get(&id).cloned().unwrap_or_default();
        let every = LayoutKey {
            kind: id,
            deck: None,
        };
        let mut shared = Vec::new();
        let decks = samples.of_kind(id);
        let has_one = decks.len() == 1;
        for (deck, _, notes) in decks {
            let own = LayoutKey {
                kind: id,
                deck: Some(deck),
            };
            if layouts.contains_key(&own) {
                continue;
            }
            let group = group(&kind, notes);
            if let Some(base) = layouts.get(&every)
                && (base.setup.left_out
                    || here.contains(&(id, deck))
                    || readers.fits(&group, &base.setup)?)
            {
                shared.push(deck);
                continue;
            }
            let (setup, findings) = readers.recognize(&group, None)?;
            let found = Layout {
                setup,
                findings,
                packages: packages.clone(),
            };
            match layouts.get(&every) {
                None => {
                    shared.push(deck);
                    layouts.insert(every, found);
                }
                Some(base) if (&base.setup, &base.findings) == (&found.setup, &found.findings) => {
                    shared.push(deck);
                }
                Some(_) => drop(layouts.insert(own, found)),
            }
        }
        // A deck of its own is named, so that a new deck is looked at and not read like this one.
        if let ([deck], false) = (shared.as_slice(), has_one)
            && let Some(layout) = layouts.remove(&every)
        {
            let own = LayoutKey {
                kind: id,
                deck: Some(*deck),
            };
            layouts.insert(own, layout);
        }
    }
    Ok(layouts)
}

/// How the notes that mLearn wrote itself are read, where all of them are items of this package here.
pub(crate) fn own(readers: &Readers, package: &str) -> Result<Option<Layout>, Failure> {
    let Some(reader) = readers.get(package) else {
        return Ok(None);
    };
    let [word, reading, meaning, _, _, sentence, sound] = OWN_FIELDS.map(|name| Some(name.into()));
    let setup = AnkiSetup {
        left_out: false,
        language: Some(AnkiLanguage {
            package_id: Some(reader.id.clone()),
            name: reader.label.clone(),
        }),
        fields: AnkiFields {
            word,
            reading,
            meaning,
            sound,
            sentence,
        },
    };
    let parts = [
        AnkiPart::Language,
        AnkiPart::Word,
        AnkiPart::Reading,
        AnkiPart::Meaning,
        AnkiPart::Sound,
        AnkiPart::Sentence,
    ];
    let findings = parts.map(|part| AnkiFinding {
        part,
        sure: true,
        reason: AnkiReason::Own,
    });
    Ok(Some(Layout {
        setup,
        findings: findings.into(),
        packages: readers.revisions()?,
    }))
}

/// The layouts as a screen shows them, what is unsure first.
pub(crate) fn view(
    readers: &Readers,
    source: &AnkiSource,
    samples: &Samples,
    layouts: &Layouts,
) -> Result<Vec<AnkiLayout>, Failure> {
    let mut views = Vec::with_capacity(layouts.len());
    for (key, layout) in layouts {
        let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
        let (notes, some) = samples.of_layout(*key, layouts);
        if notes == 0 {
            continue;
        }
        let width = some.iter().map(|note| note.values.len()).max();
        let names = field_names(&kind, width.unwrap_or(0));
        let plain = |value: &String| cut(&anki_text::plain(value), EXAMPLE_BYTES).to_owned();
        // Notes with many filled fields say the most.
        let mut some: Vec<_> = some.iter().collect();
        let filled = |note: &&SourceNote| {
            let filled = note.values.iter().filter(|value| !value.is_empty());
            std::cmp::Reverse(filled.count())
        };
        some.sort_by_key(filled);
        let examples = some.iter().take(EXAMPLES);
        let examples = examples.map(|note| {
            let recorded = |value: &String| match plain(value) {
                text if text.is_empty() && value.contains("[sound:") => "♪".to_owned(),
                text => text,
            };
            let values = anki_front::values(kind.fronts.values(), &names, &note.values);
            values.iter().map(recorded).collect()
        });
        let examples = examples.collect();
        views.push(AnkiLayout {
            note_type: key.kind.to_string(),
            deck: key.deck.map(|deck| deck.to_string()),
            note_type_name: kind.name.clone(),
            deck_name: key
                .deck
                .map(|deck| source.decks.get(&deck).cloned().unwrap_or_default()),
            field_names: field_names(&kind, width.unwrap_or(0)),
            notes,
            setup: layout.setup.clone(),
            findings: layout.findings.clone(),
            state: layout.state(readers),
            importable: layout.is_importable(readers),
            examples,
        });
    }
    let order = |layout: &AnkiLayout| match layout.state {
        AnkiLayoutState::Unsure if !layout.importable => 0,
        AnkiLayoutState::Unsure => 1,
        AnkiLayoutState::Ready => 2,
        AnkiLayoutState::Waiting => 3,
        AnkiLayoutState::LeftOut => 4,
    };
    views.sort_by_key(|layout| (order(layout), std::cmp::Reverse(layout.notes)));
    let mut longest = EXAMPLE_BYTES;
    while longest > 0 {
        let size =
            serde_json::to_vec(&views).map_err(|error| Failure::Operation(error.to_string()))?;
        if size.len() <= VIEW_BYTES {
            break;
        }
        longest /= 2;
        for value in views
            .iter_mut()
            .flat_map(|layout| layout.examples.iter_mut().flatten())
        {
            value.truncate(cut(value, longest).len());
        }
    }
    Ok(views)
}

fn field(setup: &AnkiSetup, part: AnkiPart) -> Option<&Option<String>> {
    let fields = &setup.fields;
    match part {
        AnkiPart::Language => None,
        AnkiPart::Word => Some(&fields.word),
        AnkiPart::Reading => Some(&fields.reading),
        AnkiPart::Meaning => Some(&fields.meaning),
        AnkiPart::Sound => Some(&fields.sound),
        AnkiPart::Sentence => Some(&fields.sentence),
    }
}

fn set(setup: &mut AnkiSetup, part: AnkiPart, value: Option<String>) {
    let fields = &mut setup.fields;
    match part {
        AnkiPart::Language => {}
        AnkiPart::Word => fields.word = value,
        AnkiPart::Reading => fields.reading = value,
        AnkiPart::Meaning => fields.meaning = value,
        AnkiPart::Sound => fields.sound = value,
        AnkiPart::Sentence => fields.sentence = value,
    }
}

/// What the learner says about a layout. What they change is chosen from then on, and so is what
/// was unsure if they change nothing, but not before there is a language. A new language is read anew, except where they chose.
pub(crate) fn choose(
    readers: &Readers,
    group: &Group,
    before: &Layout,
    wanted: AnkiSetup,
) -> Result<Layout, Failure> {
    let parts = before.findings.iter().map(|one| one.part);
    let parts: Vec<_> = parts.filter(|part| *part != AnkiPart::Language).collect();
    for part in &parts {
        if let Some(Some(name)) = field(&wanted, *part)
            && !group.names.contains(name)
        {
            return Err(refused("This note type has no such field"));
        }
    }
    if let Some(language) = &wanted.language {
        let is_short = |text: &str| (1..=NAME_CHARS).contains(&text.trim().chars().count());
        let package = language.package_id.as_deref().unwrap_or("x");
        if !is_short(&language.name) || !is_short(package) {
            return Err(refused("A language needs a short name"));
        }
    }
    if wanted.left_out != before.setup.left_out {
        let setup = AnkiSetup {
            left_out: wanted.left_out,
            ..before.setup.clone()
        };
        return Ok(Layout {
            setup,
            ..before.clone()
        });
    }
    let mut chosen: BTreeSet<AnkiPart> = parts
        .iter()
        .copied()
        .filter(|part| field(&wanted, *part) != field(&before.setup, *part))
        .collect();
    let was_chosen = before.findings.iter();
    let was_chosen = was_chosen.filter(|one| one.reason == AnkiReason::Chosen);
    let is_other = wanted.language != before.setup.language;
    if wanted == before.setup && wanted.language.is_some() {
        let unsure = before.findings.iter().filter(|one| !one.sure);
        chosen.extend(unsure.map(|one| one.part));
    }
    chosen.extend(was_chosen.map(|one| one.part));
    let (setup, findings): Found = match &wanted.language {
        Some(language) if is_other => {
            let (mut setup, findings) = readers.recognize(group, Some(language))?;
            for part in chosen.iter().filter(|part| **part != AnkiPart::Language) {
                let value = field(&wanted, *part).cloned().flatten();
                set(&mut setup, *part, value);
            }
            (setup, findings)
        }
        _ => (wanted.clone(), before.findings.clone()),
    };
    if setup.language.is_none() {
        chosen.remove(&AnkiPart::Language);
    }
    let findings = findings.into_iter().map(|one| {
        if chosen.contains(&one.part) {
            AnkiFinding {
                sure: true,
                reason: AnkiReason::Chosen,
                ..one
            }
        } else {
            one
        }
    });
    Ok(Layout {
        findings: findings.collect(),
        setup,
        packages: before.packages.clone(),
    })
}

pub(crate) fn is_current(readers: &Readers, layouts: &Layouts) -> Result<bool, Failure> {
    let packages = readers.revisions()?;
    Ok(layouts.values().all(|layout| layout.packages == packages))
}

/// Looks again at the layouts that were read with other packages than the ones of now: those whose
/// language has just got a package, and those nobody could read. What the learner chose stays.
pub(crate) fn renew(
    readers: &Readers,
    source: &AnkiSource,
    samples: &Samples,
    layouts: &Layouts,
) -> Result<Layouts, Failure> {
    let packages = readers.revisions()?;
    let mut renewed = layouts.clone();
    for (key, layout) in layouts {
        if layout.packages == packages {
            continue;
        }
        let is_unread = |one: &AnkiFinding| {
            !one.sure && (one.reason == AnkiReason::Unread || one.part == AnkiPart::Language)
        };
        let is_doubted = !layout.is_sure(AnkiPart::Language);
        let language = layout.setup.language.as_ref();
        let arrived = language
            .filter(|one| one.package_id.is_none())
            .and_then(|one| {
                let name = one.name.trim().to_lowercase();
                readers
                    .list
                    .iter()
                    .find(|reader| reader.label.to_lowercase() == name)
            });
        let is_here = |id: &str| readers.get(id).is_some();
        let language = match (arrived, language) {
            (Some(reader), _) => Some(AnkiLanguage {
                package_id: Some(reader.id.clone()),
                name: reader.label.clone(),
            }),
            // Another package may read the notes better than the one that was only a guess.
            (None, Some(_)) if is_doubted => None,
            (None, Some(language)) if language.package_id.as_deref().is_some_and(is_here) => {
                Some(language.clone())
            }
            (None, Some(_)) => {
                // A package that reads the notes well may be the one that was meant by another name.
                let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
                let (_, notes) = samples.of_layout(*key, layouts);
                let group = group(&kind, &notes[..notes.len().min(SAMPLE)]);
                let (setup, mut findings) = readers.recognize(&group, None)?;
                if let Some(language) = findings.first_mut().filter(|one| one.sure) {
                    (language.sure, language.reason) = (false, AnkiReason::Close);
                    let packages = packages.clone();
                    renewed.insert(
                        *key,
                        Layout {
                            setup,
                            findings,
                            packages,
                        },
                    );
                }
                continue;
            }
            (None, None) => None,
        };
        if layout.setup.left_out || !layout.findings.iter().any(is_unread) {
            if arrived.is_some() {
                let mut layout = layout.clone();
                layout.setup.language = language;
                renewed.insert(*key, layout);
            }
            continue;
        }
        let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
        let (_, notes) = samples.of_layout(*key, layouts);
        let group = group(&kind, &notes[..notes.len().min(SAMPLE)]);
        let (mut setup, mut findings) = readers.recognize(&group, language.as_ref())?;
        for (one, before) in findings.iter_mut().zip(&layout.findings) {
            if before.reason == AnkiReason::Chosen && before.part != AnkiPart::Language {
                let value = field(&layout.setup, before.part).cloned().flatten();
                set(&mut setup, before.part, value);
                *one = before.clone();
            }
        }
        let packages = packages.clone();
        renewed.insert(
            *key,
            Layout {
                setup,
                findings,
                packages,
            },
        );
    }
    for layout in renewed.values_mut() {
        layout.packages.clone_from(&packages);
    }
    Ok(renewed)
}

impl Runtime {
    pub(crate) fn anki_layouts(&self) -> Result<Layouts, Failure> {
        let layouts = self.store.anki_layouts().map_err(stored)?;
        let layouts = layouts.into_iter().map(|(key, document)| {
            let layout = serde_json::from_str(&document);
            Ok((
                key,
                layout.map_err(|error| Failure::Operation(error.to_string()))?,
            ))
        });
        layouts.collect()
    }

    pub(crate) fn save_anki_layouts(&mut self, layouts: &Layouts) -> Result<(), Failure> {
        let documents = layouts.iter().map(|(key, layout)| {
            let document = serde_json::to_string(layout);
            Ok((
                *key,
                document.map_err(|error| Failure::Operation(error.to_string()))?,
            ))
        });
        let documents = documents.collect::<Result<BTreeMap<_, _>, Failure>>()?;
        self.store.save_anki_layouts(&documents).map_err(stored)
    }
}
