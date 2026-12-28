//! The setups of the note types: found, chosen by the learner, kept, and found again when a package
//! arrives. Staged notes and those that are already here go through the same functions.
use crate::{
    Runtime,
    anki_recognize::{ENOUGH, Found, Group, Readers, SAMPLE, cut},
    execution::Failure,
};
use mlearn_core::{
    AnkiDeck, AnkiFields, AnkiFinding, AnkiLanguage, AnkiLayout, AnkiLayoutState, AnkiPart,
    AnkiReason, AnkiSetup,
};
use mlearn_storage::{
    KeptLayout, LayoutKey, SETUP_CHARS, StorageError,
    anki_collection::OWN_FIELDS,
    anki_front,
    anki_source::{AnkiKind, AnkiSource, SourceNote},
    anki_text,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
    time::Instant,
};

const EXAMPLES: usize = 3;
const EXAMPLE_BYTES: usize = 240;
/// Many wide note types show shorter examples, so that the list still fits in one reply.
const VIEW_BYTES: usize = 480 * 1024;
/// More note types and decks than this are no learner's collection.
const LAYOUTS: usize = 1_000;
const NAME_CHARS: usize = 128;
/// So many decks are read by one package before the next one wakes.
const TOGETHER: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout(pub KeptLayout);

impl std::ops::Deref for Layout {
    type Target = KeptLayout;

    fn deref(&self) -> &KeptLayout {
        &self.0
    }
}

pub(crate) type Layouts = BTreeMap<LayoutKey, Layout>;

pub(crate) fn stored(error: StorageError) -> Failure {
    Failure::Operation(error.to_string())
}

fn refused(message: &str) -> Failure {
    Failure::Protocol("invalid_exchange", message.into())
}

impl Layout {
    /// A deck whose language is unsure is shown by itself: nothing says that it is like another one.
    fn found((setup, findings): Found, packages: &[String]) -> Self {
        let is_sure = |one: &AnkiFinding| one.part == AnkiPart::Language && one.sure;
        Self(KeptLayout {
            alone: !findings.iter().any(is_sure),
            setup,
            findings,
            packages: packages.to_vec(),
        })
    }

    pub fn split(&self) -> Self {
        Self(KeptLayout {
            alone: true,
            ..self.0.clone()
        })
    }

    /// Its package failed on the notes, so the learner is asked about them again.
    pub fn doubted(&self) -> Self {
        let mut layout = self.0.clone();
        for one in &mut layout.findings {
            if one.part == AnkiPart::Language {
                (one.sure, one.reason) = (false, AnkiReason::Unread);
            }
        }
        layout.alone = true;
        Self(layout)
    }

    /// Nobody decided anything about its deck. mLearn only knew every note in it.
    pub fn is_own(&self) -> bool {
        let mut all = self.findings.iter();
        all.all(|one| one.reason == AnkiReason::Own)
    }

    fn package(&self) -> Option<&String> {
        self.setup.language.as_ref()?.package_id.as_ref()
    }

    /// Whether the notes of another deck are surely read like these: nothing that is sure about them
    /// says something else, and the same is asked.
    fn covers(&self, other: &Self) -> bool {
        let agrees = |one: &AnkiFinding| {
            let (mine, theirs) = (field(&self.setup, one.part), field(&other.setup, one.part));
            let is_asked = one.part == AnkiPart::Word
                || one.part == AnkiPart::Sentence && other.setup.fields.word.is_none();
            mine == theirs || !is_asked && (!one.sure || theirs == Some(&None))
        };
        self.is_sure(AnkiPart::Language)
            && other.is_sure(AnkiPart::Language)
            && self.package() == other.package()
            && other.findings.iter().all(agrees)
    }

    /// The same notes, asked about with this setup filled in.
    fn proposing(&self, setup: &AnkiSetup) -> Self {
        let mut layout = self.0.clone();
        layout.setup.clone_from(setup);
        for one in &mut layout.findings {
            one.sure = false;
            one.reason = match field(setup, one.part) {
                None => AnkiReason::Few,
                Some(Some(_)) => AnkiReason::Read,
                Some(None) => AnkiReason::NothingLeft,
            };
        }
        layout.alone = true;
        Self(layout)
    }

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

    /// Names everything that decides what becomes of a note: the setup first, then the package.
    /// Another mark: it is worked out again. What the cards show is no part of it, because each review
    /// keeps the look it came with. Only a filter that says how to read a field changes the note.
    pub fn mark(&self, kind: &AnkiKind, readers: &Readers) -> Result<String, Failure> {
        let language = self.setup.language.as_ref();
        let reader = language.and_then(|one| readers.get(one.package_id.as_deref()?));
        let revision = reader
            .map(|reader| reader.work.package.revision())
            .transpose()?;
        let names = kind.look.fields.iter();
        let annotated: Vec<_> = names
            .filter(|name| anki_front::is_annotated(kind.fronts(), name))
            .collect();
        let setup = serde_json::to_vec(&(&self.setup, &kind.look.fields, annotated))
            .map_err(|error| Failure::Operation(error.to_string()))?;
        let short = |bytes: &[u8]| {
            let mut name = format!("{:x}", Sha256::digest(bytes));
            name.truncate(SETUP_CHARS);
            name
        };
        let package = short(revision.unwrap_or_default().as_bytes());
        Ok(format!("{}.{package}", short(&setup)))
    }
}

pub(crate) fn field_names(kind: &AnkiKind, width: usize) -> Vec<String> {
    let mut names = kind.look.fields.clone();
    names.extend((names.len()..width).map(|at| format!("Field {}", at + 1)));
    names
}

pub(crate) fn group(kind: &AnkiKind, notes: &[SourceNote]) -> Group {
    let width = notes.iter().map(|note| note.values.len()).max();
    let names = field_names(kind, width.unwrap_or(0));
    let front = kind.look.fronts.values().next();
    let front = front.map_or_else(Vec::new, |front| anki_front::names(front));
    Group {
        front: front.into_iter().map(str::to_owned).collect(),
        rows: notes
            .iter()
            .map(|note| anki_front::values(kind.fronts(), &names, &note.values))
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

    /// How many note types have a layout in each of their decks, and how many there are.
    pub fn read(&self, layouts: &Layouts) -> (usize, usize) {
        let kinds = |keys: &mut dyn Iterator<Item = (i64, i64)>| -> BTreeSet<_> {
            keys.map(|(kind, _)| kind).collect()
        };
        let is_open = |(kind, deck): &(i64, i64)| {
            !layouts.contains_key(&LayoutKey {
                kind: *kind,
                deck: *deck,
            })
        };
        let all = kinds(&mut self.0.keys().copied()).len();
        let open = kinds(&mut self.0.keys().copied().filter(is_open)).len();
        (all - open, all)
    }

    fn of_kind(&self, kind: i64) -> Vec<(i64, u32, &[SourceNote])> {
        let decks = self.0.range((kind, i64::MIN)..=(kind, i64::MAX));
        let decks = decks.map(|((_, deck), (count, notes))| (*deck, *count, notes.as_slice()));
        let mut decks: Vec<_> = decks.collect();
        decks.sort_by_key(|(deck, count, _)| (std::cmp::Reverse(*count), *deck));
        decks
    }

    /// Some notes of decks that are read alike, spread over all of them, with how many there are.
    pub fn of(&self, keys: &[LayoutKey]) -> (u32, Vec<SourceNote>) {
        let found = keys
            .iter()
            .filter_map(|key| self.0.get(&(key.kind, key.deck)));
        let found: Vec<_> = found.collect();
        let all: Vec<_> = found.iter().flat_map(|(_, notes)| notes).collect();
        let some = spread(&all).into_iter().cloned().collect();
        (found.iter().map(|(count, _)| count).sum(), some)
    }
}

pub(crate) fn lock(
    runtime: &Mutex<Runtime>,
) -> Result<std::sync::MutexGuard<'_, Runtime>, Failure> {
    runtime
        .lock()
        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
}

/// Finds a setup for the notes of every type in every deck. What is known stays. A new deck that is
/// surely read like a known one gets the same setup, with what the learner chose for it. After
/// `until` it stops, and goes on from there with what it found.
pub(crate) fn find(
    readers: &Readers,
    source: &AnkiSource,
    samples: &Samples,
    known: Layouts,
    until: Option<Instant>,
) -> Result<Layouts, Failure> {
    if samples.0.len() > LAYOUTS {
        return Err(refused("The collection holds more than one import accepts"));
    }
    let kinds: BTreeSet<_> = samples.0.keys().map(|(kind, _)| *kind).collect();
    let packages = readers.revisions()?;
    let mut layouts = known;
    // That all notes of a deck were from here says nothing about the ones that came since.
    let is_own = |layout: &Layout| {
        let mut all = layout.findings.iter();
        !layout.setup.left_out && all.all(|one| one.reason == AnkiReason::Own)
    };
    layouts.retain(|key, layout| kinds.contains(&key.kind) && !is_own(layout));
    let mut open = Vec::new();
    for id in kinds {
        let mine = layouts.iter().filter(|(key, _)| key.kind == id);
        let mine: Vec<_> = mine.map(|(_, layout)| layout).collect();
        // The whole type was left out, so nobody has to be asked about another deck of it.
        let is_unwanted = |layout: &&Layout| layout.setup.left_out && !layout.alone;
        let unwanted = mine.first().filter(|_| mine.iter().all(is_unwanted));
        let unwanted = unwanted.map(|layout| (*layout).clone());
        for (deck, _, notes) in samples.of_kind(id) {
            let key = LayoutKey { kind: id, deck };
            match &unwanted {
                _ if layouts.contains_key(&key) => {}
                Some(layout) => drop(layouts.insert(key, layout.clone())),
                None => open.push((key, notes)),
            }
        }
    }
    for some in open.chunks(TOGETHER) {
        let groups = some.iter().map(|(key, notes)| {
            let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
            group(&kind, notes)
        });
        let found = readers.recognize_all(&groups.collect::<Vec<_>>(), None)?;
        for ((key, _), found) in some.iter().zip(found) {
            let found = Layout::found(found, &packages);
            let mut mine = layouts.iter().filter(|(known, _)| known.kind == key.kind);
            let like = mine.find(|(_, layout)| !layout.setup.left_out && layout.covers(&found));
            let like = like.map(|(_, layout)| KeptLayout {
                alone: false,
                ..layout.0.clone()
            });
            layouts.insert(*key, like.map_or(found, Layout));
        }
        if until.is_some_and(|until| Instant::now() >= until) {
            break;
        }
    }
    Ok(layouts)
}

/// What the learner said about one deck proves nothing for another one of its type. A deck with too few
/// notes to be read by itself is asked about with that setup filled in, so that one tap is enough,
/// unless its own notes speak for another language or the type is read in several ways.
pub(crate) fn propose(readers: &Readers, samples: &Samples, layouts: &mut Layouts) {
    let is_open = |layout: &Layout| {
        let mut all = layout.findings.iter();
        !layout.setup.left_out
            && !layout.is_sure(AnkiPart::Language)
            && all.all(|one| one.reason != AnkiReason::Chosen)
    };
    let is_small = |key: &LayoutKey| {
        let notes = samples.0.get(&(key.kind, key.deck));
        notes.is_some_and(|(count, _)| (*count as usize) < ENOUGH)
    };
    let open = layouts.iter().filter(|(_, layout)| is_open(layout));
    let open: Vec<_> = open.map(|(key, _)| *key).filter(is_small).collect();
    for key in open {
        let mut others = layouts
            .iter()
            .filter(|(other, layout)| other.kind == key.kind && layout.is_importable(readers));
        let Some((_, one)) = others.next() else {
            continue;
        };
        let own = layouts[&key].package();
        let is_same = others.all(|(_, other)| other.setup == one.setup);
        if is_same && (own.is_none() || own == one.package()) {
            let proposed = layouts[&key].proposing(&one.setup);
            layouts.insert(key, proposed);
        }
    }
}

/// How notes of another type are read that are all items of this package here, if the type is read as
/// this package anywhere.
pub(crate) fn known(
    readers: &Readers,
    layouts: &Layouts,
    kind: i64,
    package: &str,
) -> Result<Option<Layout>, Failure> {
    let mut like = layouts.iter().filter(|(key, layout)| {
        let is_here = layout.package().is_some_and(|own| own == package);
        key.kind == kind && is_here && layout.is_importable(readers)
    });
    let like = like.next().map(|(_, layout)| layout.setup.clone());
    like.map(|setup| certain(readers, setup)).transpose()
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
    certain(readers, setup).map(Some)
}

/// Nothing about notes that are items here already has to be asked.
fn certain(readers: &Readers, setup: AnkiSetup) -> Result<Layout, Failure> {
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
    let packages = readers.revisions()?;
    Ok(Layout::found((setup, findings.into()), &packages))
}

/// The decks of each row: those that are surely read alike together, every other one by itself.
fn rows(samples: &Samples, layouts: &Layouts) -> Vec<Vec<LayoutKey>> {
    let mut rows: Vec<Vec<LayoutKey>> = Vec::new();
    for (key, layout) in layouts {
        if !samples.0.contains_key(&(key.kind, key.deck)) {
            continue;
        }
        let can_join = |layout: &Layout| !layout.alone && layout.is_sure(AnkiPart::Language);
        let is_alike = |row: &&mut Vec<LayoutKey>| {
            let other = &layouts[&row[0]];
            row[0].kind == key.kind
                && can_join(layout)
                && can_join(other)
                && (&other.setup, &other.findings) == (&layout.setup, &layout.findings)
        };
        match rows.iter_mut().find(is_alike) {
            Some(row) => row.push(*key),
            None => rows.push(vec![*key]),
        }
    }
    rows
}

/// The layouts as a screen shows them, what is unsure first.
pub(crate) fn view(
    readers: &Readers,
    source: &AnkiSource,
    samples: &Samples,
    layouts: &Layouts,
) -> Result<Vec<AnkiLayout>, Failure> {
    let rows = rows(samples, layouts);
    let mut views = Vec::with_capacity(rows.len());
    for keys in rows {
        let (key, layout) = (keys[0], &layouts[&keys[0]]);
        let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
        let (notes, some) = samples.of(&keys);
        let decks = keys.iter().map(|key| AnkiDeck {
            id: key.deck.to_string(),
            name: source.decks.get(&key.deck).cloned().unwrap_or_default(),
        });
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
            let values = anki_front::values(kind.fronts(), &names, &note.values);
            values.iter().map(recorded).collect()
        });
        let examples = examples.collect();
        views.push(AnkiLayout {
            note_type: key.kind.to_string(),
            note_type_name: kind.name.clone(),
            decks: decks.collect(),
            field_names: names,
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
        return Ok(Layout(KeptLayout {
            setup,
            ..before.0.clone()
        }));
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
    Ok(Layout(KeptLayout {
        findings: findings.collect(),
        setup,
        ..before.0.clone()
    }))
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
        let (count, notes) = samples.of(&[*key]);
        // Another device can decide about notes that are not here yet.
        if layout.packages == packages || count == 0 {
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
                let (setup, mut findings) = readers.recognize(&group(&kind, &notes), None)?;
                if let Some(language) = findings.first_mut().filter(|one| one.sure) {
                    (language.sure, language.reason) = (false, AnkiReason::Close);
                    renewed.insert(*key, Layout::found((setup, findings), &packages));
                }
                continue;
            }
            (None, None) => None,
        };
        let is_new = |one: &AnkiFinding| is_unread(one) || arrived.is_some() && !one.sure;
        if layout.setup.left_out || !layout.findings.iter().any(is_new) {
            if arrived.is_some() {
                let mut layout = layout.clone();
                layout.0.setup.language = language;
                renewed.insert(*key, layout);
            }
            continue;
        }
        let kind = source.kinds.get(&key.kind).cloned().unwrap_or_default();
        let group = group(&kind, &notes);
        let (mut setup, mut findings) = readers.recognize(&group, language.as_ref())?;
        for (one, before) in findings.iter_mut().zip(&layout.findings) {
            if before.reason == AnkiReason::Chosen && before.part != AnkiPart::Language {
                let value = field(&layout.setup, before.part).cloned().flatten();
                set(&mut setup, before.part, value);
                *one = before.clone();
            }
        }
        let mut found = Layout::found((setup, findings), &packages);
        found.0.alone |= layout.alone && layout.is_sure(AnkiPart::Language);
        renewed.insert(*key, found);
    }
    for layout in renewed.values_mut() {
        layout.0.packages.clone_from(&packages);
    }
    propose(readers, samples, &mut renewed);
    Ok(renewed)
}

impl Runtime {
    pub(crate) fn anki_layouts(&self) -> Result<Layouts, Failure> {
        let layouts = self.store.anki_layouts().map_err(stored)?;
        let layouts = layouts.into_iter();
        Ok(layouts.map(|(key, layout)| (key, Layout(layout))).collect())
    }

    /// `decided`: what the learner said about these just now holds on every device.
    pub(crate) fn save_anki_layouts(
        &mut self,
        layouts: &Layouts,
        decided: &BTreeSet<LayoutKey>,
    ) -> Result<(), Failure> {
        let kept = layouts.iter().map(|(key, layout)| (*key, layout.0.clone()));
        let saved = self.store.save_anki_layouts(&kept.collect(), decided);
        saved.map_err(stored)
    }
}
