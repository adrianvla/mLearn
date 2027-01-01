//! How imported rows are read: found, chosen by the learner, kept, and found again when a package
//! arrives. Staged rows and those that are already here go through the same functions.
use crate::{
    Runtime,
    execution::Failure,
    imported::recognize::{ENOUGH, Found, Group, Readers, Refused, SAMPLE, cut},
};
use mlearn_core::{
    CardSource, Cell, ColumnFinding, ColumnPart, ColumnReason, ImportColumns, ImportLanguage,
    ImportSetup, ImportedGroup, ImportedSet, ImportedSetState, Markup,
};
use mlearn_storage::{KeptLayout, LayoutKey, SETUP_CHARS, StorageError};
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
/// Stands for the sound in an example that is nothing else.
const HEARD: &str = "♪";
/// So many decks are read by one package before the next one wakes.
const TOGETHER: usize = 8;

/// Rows of one shape, such as a note type: what their columns are called.
#[derive(Clone, Debug, Default)]
pub(crate) struct Kind {
    pub name: String,
    pub columns: Vec<String>,
    /// The columns that are asked first.
    pub front: Vec<String>,
    /// The columns in which readings stand above the signs.
    pub annotated: Vec<String>,
}

/// Every kind of a source and the names of its groups.
pub(crate) struct Kinds {
    pub from: CardSource,
    pub kinds: BTreeMap<i64, Kind>,
    pub groups: BTreeMap<i64, String>,
}

impl Kinds {
    pub fn get(&self, id: i64) -> Kind {
        self.kinds.get(&id).cloned().unwrap_or_default()
    }
}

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

pub(super) fn refused(message: &str) -> Failure {
    Failure::Protocol("invalid_exchange", message.into())
}

impl Layout {
    /// A deck whose language is unsure is shown by itself: nothing says that it is like another one.
    fn found((setup, findings): Found, packages: &[String]) -> Self {
        let is_sure = |one: &ColumnFinding| one.part == ColumnPart::Language && one.sure;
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
            if one.part == ColumnPart::Language {
                (one.sure, one.reason) = (false, ColumnReason::Unread);
            }
        }
        layout.alone = true;
        Self(layout)
    }

    /// Nobody decided anything about its deck. mLearn only knew every note in it.
    pub fn is_own(&self) -> bool {
        let mut all = self.findings.iter();
        all.all(|one| one.reason == ColumnReason::Own)
    }

    fn package(&self) -> Option<&String> {
        self.setup.language.as_ref()?.package_id.as_ref()
    }

    /// Whether the notes of another deck are surely read like these: nothing that is sure about them
    /// says something else, and the same is asked.
    fn covers(&self, other: &Self) -> bool {
        let agrees = |one: &ColumnFinding| {
            let (mine, theirs) = (field(&self.setup, one.part), field(&other.setup, one.part));
            let is_asked = one.part == ColumnPart::Word
                || one.part == ColumnPart::Sentence && other.setup.columns.word.is_none();
            mine == theirs || !is_asked && (!one.sure || theirs == Some(&None))
        };
        self.is_sure(ColumnPart::Language)
            && other.is_sure(ColumnPart::Language)
            && self.package() == other.package()
            && other.findings.iter().all(agrees)
    }

    /// The same notes, asked about with this setup filled in.
    fn proposing(&self, setup: &ImportSetup) -> Self {
        let mut layout = self.0.clone();
        layout.setup.clone_from(setup);
        for one in &mut layout.findings {
            one.sure = false;
            one.reason = match field(setup, one.part) {
                None => ColumnReason::Few,
                Some(Some(_)) => ColumnReason::Read,
                Some(None) => ColumnReason::NothingLeft,
            };
        }
        layout.alone = true;
        Self(layout)
    }

    pub(super) fn is_sure(&self, part: ColumnPart) -> bool {
        self.findings.iter().any(|one| one.part == part && one.sure)
    }

    /// Whether its notes become cards. A wrong language or a wrong word would spoil every card, so
    /// both have to be sure. A wrong meaning or sentence shows, and is changed in place.
    pub fn is_importable(&self, readers: &Readers) -> bool {
        let fields = &self.setup.columns;
        let has_text = match &fields.word {
            Some(_) => self.is_sure(ColumnPart::Word),
            None => fields.sentence.is_some() && self.is_sure(ColumnPart::Sentence),
        };
        !self.setup.left_out
            && self.setup.language.is_some()
            && !self.is_waiting(readers)
            && self.is_sure(ColumnPart::Language)
            && has_text
    }

    fn is_waiting(&self, readers: &Readers) -> bool {
        let language = self.setup.language.as_ref();
        language.is_some_and(|language| {
            let package = language.package_id.as_deref();
            package.is_none_or(|id| readers.get(id).is_none())
        })
    }

    pub(super) fn state(&self, readers: &Readers) -> ImportedSetState {
        match () {
            () if self.setup.left_out => ImportedSetState::LeftOut,
            // Nobody can read the fields before the package is here, so there is nothing to ask.
            () if self.is_waiting(readers) => ImportedSetState::Waiting,
            () if !self.is_importable(readers) => ImportedSetState::Unsure,
            () if self.findings.iter().any(|one| !one.sure) => ImportedSetState::Unsure,
            () => ImportedSetState::Ready,
        }
    }

    /// Names everything that decides what becomes of a note: the setup first, then the package.
    /// Another mark: it is worked out again. What the cards show is no part of it, because each review
    /// keeps the look it came with. Only what says how to read a column changes the row.
    pub fn mark(&self, kind: &Kind, readers: &Readers) -> Result<String, Failure> {
        let language = self.setup.language.as_ref();
        let reader = language.and_then(|one| readers.get(one.package_id.as_deref()?));
        let revision = reader
            .map(|reader| reader.work.package.revision())
            .transpose()?;
        let setup = serde_json::to_vec(&(&self.setup, &kind.columns, &kind.annotated))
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

pub(crate) fn column_names(kind: &Kind, width: usize) -> Vec<String> {
    let mut names = kind.columns.clone();
    names.extend((names.len()..width).map(|at| format!("Field {}", at + 1)));
    names
}

pub(crate) fn group(kind: &Kind, rows: &[Vec<Cell>]) -> Group {
    let width = rows.iter().map(Vec::len).max();
    Group {
        names: column_names(kind, width.unwrap_or(0)),
        front: kind.front.clone(),
        rows: rows.to_vec(),
        refused: Refused::new(),
    }
}

/// Some of them, spread over all.
pub(crate) fn spread<'a, T>(all: &[&'a T]) -> Vec<&'a T> {
    let step = all.len().div_ceil(SAMPLE).max(1);
    all.iter().step_by(step).copied().collect()
}

/// The rows of one kind in one deck.
#[derive(Default)]
pub(crate) struct Sample {
    pub count: u32,
    /// Some of them, spread over all.
    pub rows: Vec<Vec<Cell>>,
    /// The most markup that each column has in any of all the rows, by its place.
    pub markup: BTreeMap<usize, Marked>,
}

/// How much markup there is, and the first row that has so much.
pub(crate) struct Marked {
    pub markup: Markup,
    pub row: Vec<Cell>,
}

/// The rows by kind and deck.
pub(crate) struct Samples(pub BTreeMap<(i64, i64), Sample>);

impl Samples {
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

    fn of_kind(&self, kind: i64) -> Vec<(i64, u32, &[Vec<Cell>])> {
        let decks = self.0.range((kind, i64::MIN)..=(kind, i64::MAX));
        let decks = decks.map(|((_, deck), one)| (*deck, one.count, one.rows.as_slice()));
        let mut decks: Vec<_> = decks.collect();
        decks.sort_by_key(|(deck, count, _)| (std::cmp::Reverse(*count), *deck));
        decks
    }

    /// How many columns the widest row of these has.
    pub fn width(&self, keys: &[LayoutKey]) -> usize {
        let found = keys
            .iter()
            .filter_map(|key| self.0.get(&(key.kind, key.deck)));
        let sampled = found.clone().flat_map(|one| one.rows.iter().map(Vec::len));
        let marked = found.flat_map(|one| one.markup.keys().map(|at| at + 1));
        sampled.chain(marked).max().unwrap_or(0)
    }

    /// Some notes of decks that are read alike, spread over all of them, with how many there are.
    pub fn of(&self, keys: &[LayoutKey]) -> (u32, Vec<Vec<Cell>>) {
        let found = keys
            .iter()
            .filter_map(|key| self.0.get(&(key.kind, key.deck)));
        let found: Vec<_> = found.collect();
        let all: Vec<_> = found.iter().flat_map(|one| &one.rows).collect();
        let some = spread(&all).into_iter().cloned().collect();
        (found.iter().map(|one| one.count).sum(), some)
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
    source: &Kinds,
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
        !layout.setup.left_out && all.all(|one| one.reason == ColumnReason::Own)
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
            let kind = source.get(key.kind);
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
            && !layout.is_sure(ColumnPart::Language)
            && all.all(|one| one.reason != ColumnReason::Chosen)
    };
    let is_small = |key: &LayoutKey| {
        let notes = samples.0.get(&(key.kind, key.deck));
        notes.is_some_and(|one| (one.count as usize) < ENOUGH)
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

/// A column with more markup than its part understands is never sure, whatever proves it, until the
/// learner says what it is. One row in all of them is enough.
pub(crate) fn doubt_markup(source: &Kinds, samples: &Samples, layouts: &mut Layouts) {
    for (key, layout) in layouts {
        let Some(one) = samples.0.get(&(key.kind, key.deck)) else {
            continue;
        };
        let width = one.markup.keys().last().map_or(0, |at| at + 1);
        let names = column_names(&source.get(key.kind), width);
        let setup = layout.0.setup.clone();
        let settled = |reason| matches!(reason, ColumnReason::Chosen | ColumnReason::Own);
        for finding in &mut layout.0.findings {
            let column = field(&setup, finding.part).and_then(Option::as_ref);
            let place = column.and_then(|column| names.iter().position(|name| name == column));
            let marked = place.and_then(|at| one.markup.get(&at));
            let is_more = marked.is_some_and(|one| one.markup > finding.part.understands());
            if finding.sure && !settled(finding.reason) && is_more {
                (finding.sure, finding.reason) = (false, ColumnReason::HoldsMore);
            }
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

/// How the rows that mLearn wrote itself are read, where all of them are items of this package here.
pub(crate) fn own(
    readers: &Readers,
    package: &str,
    columns: ImportColumns,
) -> Result<Option<Layout>, Failure> {
    let Some(reader) = readers.get(package) else {
        return Ok(None);
    };
    let setup = ImportSetup {
        left_out: false,
        language: Some(ImportLanguage {
            package_id: Some(reader.id.clone()),
            name: reader.label.clone(),
        }),
        columns,
    };
    certain(readers, setup).map(Some)
}

/// Nothing about notes that are items here already has to be asked.
fn certain(readers: &Readers, setup: ImportSetup) -> Result<Layout, Failure> {
    let parts = [
        ColumnPart::Language,
        ColumnPart::Word,
        ColumnPart::Reading,
        ColumnPart::Meaning,
        ColumnPart::Sound,
        ColumnPart::Sentence,
        ColumnPart::Picture,
    ];
    let findings = parts.map(|part| ColumnFinding {
        part,
        sure: true,
        reason: ColumnReason::Own,
    });
    let packages = readers.revisions()?;
    Ok(Layout::found((setup, findings.into()), &packages))
}

/// A cell as plain text, for somebody to look at.
pub(super) fn shown(cell: &Cell) -> String {
    match cut(&cell.text, EXAMPLE_BYTES) {
        "" if cell.sounds().next().is_some() => HEARD.to_owned(),
        text => text.to_owned(),
    }
}

/// The decks of each row: those that are surely read alike together, every other one by itself.
pub(super) fn rows(samples: &Samples, layouts: &Layouts) -> Vec<Vec<LayoutKey>> {
    let mut rows: Vec<Vec<LayoutKey>> = Vec::new();
    for (key, layout) in layouts {
        if !samples.0.contains_key(&(key.kind, key.deck)) {
            continue;
        }
        let can_join = |layout: &Layout| !layout.alone && layout.is_sure(ColumnPart::Language);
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
    source: &Kinds,
    samples: &Samples,
    layouts: &Layouts,
) -> Result<Vec<ImportedSet>, Failure> {
    let rows = rows(samples, layouts);
    let mut views = Vec::with_capacity(rows.len());
    for keys in rows {
        let (key, layout) = (keys[0], &layouts[&keys[0]]);
        let kind = source.get(key.kind);
        let (count, some) = samples.of(&keys);
        let groups = keys.iter().map(|key| ImportedGroup {
            id: key.deck.to_string(),
            name: source.groups.get(&key.deck).cloned().unwrap_or_default(),
        });
        let width = some.iter().map(Vec::len).max();
        let names = column_names(&kind, width.unwrap_or(0));
        // Rows with many filled cells say the most.
        let mut some: Vec<_> = some.iter().collect();
        let filled = |row: &&Vec<Cell>| {
            let filled = row.iter().filter(|cell| cell.filled);
            std::cmp::Reverse(filled.count())
        };
        some.sort_by_key(filled);
        let examples = some.iter().take(EXAMPLES);
        let examples = examples.map(|row| row.iter().map(shown).collect());
        let examples = examples.collect();
        views.push(ImportedSet {
            from: source.from,
            kind: key.kind.to_string(),
            name: kind.name.clone(),
            groups: groups.collect(),
            column_names: names,
            rows: count,
            setup: layout.setup.clone(),
            findings: layout.findings.clone(),
            state: layout.state(readers),
            importable: layout.is_importable(readers),
            examples,
        });
    }
    let order = |layout: &ImportedSet| match layout.state {
        ImportedSetState::Unsure if !layout.importable => 0,
        ImportedSetState::Unsure => 1,
        ImportedSetState::Ready => 2,
        ImportedSetState::Waiting => 3,
        ImportedSetState::LeftOut => 4,
    };
    views.sort_by_key(|layout| (order(layout), std::cmp::Reverse(layout.rows)));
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

pub(crate) fn field(setup: &ImportSetup, part: ColumnPart) -> Option<&Option<String>> {
    let fields = &setup.columns;
    match part {
        ColumnPart::Language => None,
        ColumnPart::Word => Some(&fields.word),
        ColumnPart::Reading => Some(&fields.reading),
        ColumnPart::Meaning => Some(&fields.meaning),
        ColumnPart::Sound => Some(&fields.sound),
        ColumnPart::Sentence => Some(&fields.sentence),
        ColumnPart::Picture => Some(&fields.picture),
    }
}

pub(super) fn set(setup: &mut ImportSetup, part: ColumnPart, value: Option<String>) {
    let fields = &mut setup.columns;
    match part {
        ColumnPart::Language => {}
        ColumnPart::Word => fields.word = value,
        ColumnPart::Reading => fields.reading = value,
        ColumnPart::Meaning => fields.meaning = value,
        ColumnPart::Sound => fields.sound = value,
        ColumnPart::Sentence => fields.sentence = value,
        ColumnPart::Picture => fields.picture = value,
    }
}

/// The column that is learned from: the word, or the text of a card without one.
pub(super) fn learned(setup: &ImportSetup) -> (ColumnPart, Option<&String>) {
    match &setup.columns.word {
        Some(word) => (ColumnPart::Word, Some(word)),
        None => (ColumnPart::Sentence, setup.columns.sentence.as_ref()),
    }
}

/// What is learned from a card is sure only if the learner confirmed it or recognition proved it, never
/// because the other columns are taken. `proven` is what recognition or the learner had settled before.
pub(super) fn doubt_learned(
    proven: &ImportSetup,
    setup: &ImportSetup,
    findings: &mut [ColumnFinding],
) {
    let (part, column) = learned(setup);
    if column.is_none() || learned(proven) == (part, column) {
        return;
    }
    for one in findings.iter_mut().filter(|one| one.part == part) {
        if one.reason != ColumnReason::Chosen {
            (one.sure, one.reason) = (false, ColumnReason::Close);
        }
    }
}

/// Whether a part was proven with the word, and so only for that word.
const fn rests_on_word(reason: ColumnReason) -> bool {
    match reason {
        ColumnReason::Agrees | ColumnReason::HoldsWord => true,
        ColumnReason::Chosen
        | ColumnReason::Own
        | ColumnReason::Read
        | ColumnReason::Recordings
        | ColumnReason::Pictures
        | ColumnReason::HoldsMore
        | ColumnReason::NothingLeft
        | ColumnReason::OnlyOneLeft
        | ColumnReason::Close
        | ColumnReason::Partly
        | ColumnReason::Unread
        | ColumnReason::Unexplained
        | ColumnReason::Few => false,
    }
}

/// What was proven with a word holds only for that word. With another one it is asked about again.
pub(super) fn doubt_beside(
    proven: &ImportSetup,
    setup: &ImportSetup,
    findings: &mut [ColumnFinding],
) {
    if learned(proven) == learned(setup) {
        return;
    }
    for one in findings.iter_mut().filter(|one| rests_on_word(one.reason)) {
        (one.sure, one.reason) = (false, ColumnReason::Close);
    }
}

/// What the learner says about a layout. What they change is chosen from then on, and so is what
/// was unsure if they change nothing, but not before there is a language. A new language is read anew, except where they chose.
pub(crate) fn choose(
    readers: &Readers,
    group: &Group,
    before: &Layout,
    wanted: ImportSetup,
) -> Result<Layout, Failure> {
    let parts = before.findings.iter().map(|one| one.part);
    let parts: Vec<_> = parts.filter(|part| *part != ColumnPart::Language).collect();
    for part in &parts {
        if let Some(Some(name)) = field(&wanted, *part)
            && !group.names.contains(name)
        {
            return Err(refused("There is no such column"));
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
        let setup = ImportSetup {
            left_out: wanted.left_out,
            ..before.setup.clone()
        };
        return Ok(Layout(KeptLayout {
            setup,
            ..before.0.clone()
        }));
    }
    let mut chosen: BTreeSet<ColumnPart> = parts
        .iter()
        .copied()
        .filter(|part| field(&wanted, *part) != field(&before.setup, *part))
        .collect();
    let was_chosen = before.findings.iter();
    let was_chosen = was_chosen.filter(|one| one.reason == ColumnReason::Chosen);
    let is_other = wanted.language != before.setup.language;
    if wanted == before.setup && wanted.language.is_some() {
        let unsure = before.findings.iter().filter(|one| !one.sure);
        chosen.extend(unsure.map(|one| one.part));
    }
    chosen.extend(was_chosen.map(|one| one.part));
    let mut proven = before.setup.clone();
    let (setup, findings): Found = match &wanted.language {
        Some(language) if is_other => {
            let (mut setup, findings) = readers.recognize(group, Some(language))?;
            proven.clone_from(&setup);
            for part in chosen.iter().filter(|part| **part != ColumnPart::Language) {
                let value = field(&wanted, *part).cloned().flatten();
                set(&mut setup, *part, value);
            }
            (setup, findings)
        }
        _ => (wanted.clone(), before.findings.clone()),
    };
    if setup.language.is_none() {
        chosen.remove(&ColumnPart::Language);
    }
    let findings = findings.into_iter().map(|one| {
        if chosen.contains(&one.part) {
            ColumnFinding {
                sure: true,
                reason: ColumnReason::Chosen,
                ..one
            }
        } else {
            one
        }
    });
    let mut findings: Vec<_> = findings.collect();
    doubt_learned(&proven, &setup, &mut findings);
    doubt_beside(&proven, &setup, &mut findings);
    Ok(Layout(KeptLayout {
        findings,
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
    source: &Kinds,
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
        let is_unread = |one: &ColumnFinding| {
            !one.sure && (one.reason == ColumnReason::Unread || one.part == ColumnPart::Language)
        };
        let is_doubted = !layout.is_sure(ColumnPart::Language);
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
            (Some(reader), _) => Some(ImportLanguage {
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
                let kind = source.get(key.kind);
                let (setup, mut findings) = readers.recognize(&group(&kind, &notes), None)?;
                if let Some(language) = findings.first_mut().filter(|one| one.sure) {
                    (language.sure, language.reason) = (false, ColumnReason::Close);
                    renewed.insert(*key, Layout::found((setup, findings), &packages));
                }
                continue;
            }
            (None, None) => None,
        };
        let is_new = |one: &ColumnFinding| is_unread(one) || arrived.is_some() && !one.sure;
        if layout.setup.left_out || !layout.findings.iter().any(is_new) {
            if arrived.is_some() {
                let mut layout = layout.clone();
                layout.0.setup.language = language;
                renewed.insert(*key, layout);
            }
            continue;
        }
        let kind = source.get(key.kind);
        let group = group(&kind, &notes);
        let (mut setup, mut findings) = readers.recognize(&group, language.as_ref())?;
        let proven = setup.clone();
        for (one, before) in findings.iter_mut().zip(&layout.findings) {
            if before.reason == ColumnReason::Chosen && before.part != ColumnPart::Language {
                let value = field(&layout.setup, before.part).cloned().flatten();
                set(&mut setup, before.part, value);
                *one = before.clone();
            }
        }
        doubt_learned(&proven, &setup, &mut findings);
        doubt_beside(&proven, &setup, &mut findings);
        let mut found = Layout::found((setup, findings), &packages);
        found.0.alone |= layout.alone && layout.is_sure(ColumnPart::Language);
        renewed.insert(*key, found);
    }
    for layout in renewed.values_mut() {
        layout.0.packages.clone_from(&packages);
    }
    propose(readers, samples, &mut renewed);
    Ok(renewed)
}
