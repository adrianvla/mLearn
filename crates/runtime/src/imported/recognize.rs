//! Finds out which column of imported rows is what, from what the rows hold. Packages say what they
//! can read; nothing here knows a language or a source, and the names of the columns decide nothing. A part is
//! sure only if something proves it: the dictionary, a text that holds the word, or a recording.
use crate::{
    Installed,
    execution::{Cancellation, Failure},
    guest::{LanguageAction, LanguageWork},
    guest_gate::{GuestGate, GuestGuard},
};
use mlearn_core::{
    Cell, ColumnFinding, ColumnPart, ColumnReason, ImportColumns, ImportLanguage, ImportSetup,
    package::{
        MAX_NOTE_BYTES, MAX_NOTES, MAX_SAMPLE, MAX_SAMPLE_BYTES, MatchPage, MatchRequest,
        NoteMatch, NoteText, SamplePage, SampleRequest,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// As many notes of a layout are looked at.
pub(crate) const SAMPLE: usize = MAX_SAMPLE;
/// Fewer notes tell nothing.
pub(crate) const ENOUGH: usize = 5;
/// How many fields are tried as the word, the best known first.
const TRIED: usize = 3;
/// Nearly all of a field.
const MOST: f32 = 0.8;
/// Glosses are worded in many ways, so not all of them have to be the same.
const AGREES: f32 = 0.4;
/// So much of a field is read if its language explains it.
const EXPLAINS: f32 = 0.6;
/// So many of the words are written as only their language writes them. Most words of a language are
/// not, and among words that another language shares there is hardly one.
const OWN: f32 = 0.2;

/// A package that can read notes.
pub(crate) struct Reader {
    pub id: String,
    pub label: String,
    pub work: LanguageWork,
}

/// Every installed package that can read notes.
pub(crate) struct Readers {
    pub list: Vec<Reader>,
    gate: Arc<GuestGate>,
}

impl Readers {
    pub fn new(
        installed: &BTreeMap<String, Installed>,
        gate: &Arc<GuestGate>,
    ) -> Result<Self, Failure> {
        let mut list = Vec::new();
        for (id, package) in installed {
            let offers = |call: &str| {
                let mut all = package.manifest.capabilities.iter();
                all.any(|one| one == call)
            };
            if !offers("sample") || !offers("match") {
                continue;
            }
            let work = LanguageWork {
                package: package.clone(),
                cancellation: Cancellation::durable(),
                action: LanguageAction::Describe,
            };
            let _slot = gate.lock_behind()?;
            let label = work.language()?.label.clone();
            list.push(Reader {
                id: id.clone(),
                label,
                work,
            });
        }
        Ok(Self {
            list,
            gate: Arc::clone(gate),
        })
    }

    /// Which packages these are. Others may read the same notes differently.
    pub fn revisions(&self) -> Result<Vec<String>, Failure> {
        let all = self.list.iter();
        all.map(|reader| reader.work.package.revision()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&Reader> {
        self.list.iter().find(|reader| reader.id == id)
    }

    /// One turn at the packages. Everybody the learner waits for goes first.
    pub fn turn(&self) -> Result<GuestGuard<'_>, Failure> {
        self.gate.lock_behind()
    }

    pub fn matched(
        &self,
        reader: &Reader,
        notes: Vec<NoteText>,
    ) -> Result<Vec<NoteMatch>, Failure> {
        let mut found = Vec::with_capacity(notes.len());
        for notes in notes.chunks(MAX_NOTES) {
            let pages = in_halves(notes, &mut |notes| {
                let notes = notes.to_vec();
                let _slot = self.turn()?;
                reader.work.matched(&MatchRequest { notes })
            })?;
            found.extend(pages.into_iter().flat_map(|page| match page {
                Some(MatchPage { notes }) => notes,
                None => vec![UNREAD],
            }));
        }
        Ok(found)
    }
}

/// What is said about a note that nobody could read.
const UNREAD: NoteMatch = NoteMatch {
    item: None,
    senses: Vec::new(),
    form: false,
    sound: None,
    meaning: None,
    held: None,
};

/// Asks about some values together. A call that costs more than it may is asked again in halves, so
/// that only a value that is too much by itself has no answer. Every other failure stays one.
fn in_halves<T, R>(
    values: &[T],
    ask: &mut impl FnMut(&[T]) -> Result<R, Failure>,
) -> Result<Vec<Option<R>>, Failure> {
    match ask(values) {
        Ok(answer) => Ok(vec![Some(answer)]),
        Err(Failure::Exhausted) if values.len() > 1 => {
            let (some, others) = values.split_at(values.len() / 2);
            let mut answers = in_halves(some, ask)?;
            answers.extend(in_halves(others, ask)?);
            Ok(answers)
        }
        Err(Failure::Exhausted) => Ok(vec![None]),
        Err(error) => Err(error),
    }
}

pub(crate) fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Rows that are read alike: the names of their columns, the ones that are asked first, and the
/// cells of some of the rows.
pub(crate) struct Group {
    pub names: Vec<String>,
    pub front: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// What the learner said that a column is not.
    pub refused: Refused,
}

pub(crate) type Refused = BTreeSet<(ColumnPart, String)>;

struct Column {
    values: Vec<String>,
    /// How each value sounds, where the field itself says it above its signs.
    sounds: Vec<Option<String>>,
    filled: usize,
    is_recording: bool,
    is_picture: bool,
    is_numbers: bool,
    is_front: bool,
    refused: Vec<ColumnPart>,
}

/// How much of a field a package can read, and as what.
#[derive(Clone, Copy, Default)]
struct Read {
    words: f32,
    sounds: f32,
    texts: f32,
    own: f32,
}

impl Read {
    fn explains(self) -> bool {
        self.words + self.texts >= EXPLAINS
    }

    fn reads(self) -> bool {
        self.explains() || self.sounds >= EXPLAINS
    }
}

/// A field, by its place, and how often it held true.
type Part = Option<(usize, f32)>;

/// How a package would read the notes.
struct Guess {
    word: Option<usize>,
    /// How much of the word, or of the sentence without one, the package knows.
    knows: f32,
    reading: Part,
    meaning: Part,
    sentence: Part,
    score: f32,
    read: Vec<Read>,
}

/// What each package makes of the notes, in the order of the packages.
#[derive(Default)]
struct Guesses {
    each: Vec<Option<Guess>>,
    /// One of them could not look at the notes, so nobody can rule its language out.
    has_failed: bool,
}

fn holds(part: Part, least: f32) -> bool {
    part.is_some_and(|(_, rate)| rate >= least)
}

impl Guess {
    /// How strong its proof is: a reading that agrees, a sentence that holds the word, or none.
    fn proof(&self) -> u8 {
        match () {
            () if holds(self.reading, MOST) => 2,
            () if self.word.is_some() && holds(self.sentence, MOST) => 1,
            () => 0,
        }
    }
}

fn rate(part: usize, all: usize) -> f32 {
    if all == 0 {
        0.0
    } else {
        part as f32 / all as f32
    }
}

fn better(now: &mut Part, at: usize, rate: f32) {
    if rate > now.map_or(0.0, |(_, rate)| rate) {
        *now = Some((at, rate));
    }
}

fn is_number(value: &str) -> bool {
    let is_sign = |letter: char| letter.is_numeric() || " .-/#".contains(letter);
    !value.is_empty() && value.chars().all(is_sign)
}

fn columns(group: &Group) -> Vec<Column> {
    let column = |at: usize| {
        let cells: Vec<_> = group.rows.iter().map(|row| row.get(at)).collect();
        let values = cells.iter();
        let values = values.map(|cell| cell.map_or_else(String::new, |cell| cell.text.clone()));
        let values: Vec<_> = values.collect();
        let filled = values.iter().filter(|value| !value.is_empty()).count();
        let silent = || cells.iter().flatten().filter(|cell| cell.text.is_empty());
        let heard = silent().filter(|cell| cell.sounds().next().is_some());
        let heard = heard.count();
        let seen = silent().filter(|cell| cell.pictures().next().is_some());
        let seen = seen.count();
        let numbers = values.iter().filter(|value| is_number(value)).count();
        Column {
            is_recording: heard > 0 && heard >= filled * 4,
            is_picture: seen > heard && seen >= filled * 4,
            is_numbers: filled > 0 && rate(numbers, filled) >= MOST,
            is_front: group.front.contains(&group.names[at]),
            refused: group
                .refused
                .iter()
                .filter(|(_, name)| *name == group.names[at])
                .map(|(part, _)| *part)
                .collect(),
            sounds: cells
                .iter()
                .map(|cell| cell.and_then(|cell| cell.sounded.clone()))
                .collect(),
            values,
            filled,
        }
    };
    (0..group.names.len()).map(column).collect()
}

impl Column {
    fn can_be(&self, part: ColumnPart) -> bool {
        !self.refused.contains(&part)
    }

    fn says_something(&self) -> bool {
        self.filled > 0 && !self.is_numbers && !self.is_recording && !self.is_picture
    }

    fn has_sounds(&self) -> bool {
        let sounds = self.sounds.iter().flatten().count();
        self.filled > 0 && rate(sounds, self.filled) >= 0.5
    }

    /// How often this field spells the text of another one in fewer signs: what both can write
    /// stands in both, in the same order.
    fn spells(&self, text: &Self) -> f32 {
        let own: BTreeSet<char> = self.values.iter().flat_map(|value| value.chars()).collect();
        let pairs = self.values.iter().zip(&text.values);
        let pairs = pairs.filter(|(sound, text)| !sound.is_empty() && !text.is_empty());
        let (mut fits, mut all) = (0, 0);
        for (sound, text) in pairs {
            let mut wanted = text.chars().filter(|sign| own.contains(sign)).peekable();
            let has_any = wanted.peek().is_some();
            let mut sound = sound.chars();
            all += 1;
            fits += usize::from(has_any && wanted.all(|sign| sound.any(|other| other == sign)));
        }
        rate(fits, all)
    }
}

impl Readers {
    fn read(&self, reader: &Reader, column: &Column) -> Result<Read, Failure> {
        if !column.says_something() {
            return Ok(Read::default());
        }
        let each = MAX_SAMPLE_BYTES / MAX_SAMPLE;
        let values = column.values.iter().filter(|value| !value.is_empty());
        let values = values.take(MAX_SAMPLE);
        let values: Vec<_> = values.map(|value| cut(value, each).to_owned()).collect();
        let all = values.len();
        let pages = in_halves(&values, &mut |values| {
            let values = values.to_vec();
            let _slot = self.turn()?;
            reader.work.sample(&SampleRequest { values })
        })?;
        let of = |count: fn(&SamplePage) -> u32| {
            let counts = pages.iter().flatten().map(count);
            rate(counts.sum::<u32>() as usize, all)
        };
        Ok(Read {
            words: of(|page| page.words),
            sounds: of(|page| page.sounds),
            texts: of(|page| page.texts),
            own: of(|page| page.own),
        })
    }

    /// The rows matched with a field as the word, one as its sound and one that is its meaning, or a
    /// text about it if `is_text`. Only the rows that have all of them.
    fn pair(
        &self,
        reader: &Reader,
        word: &Column,
        sound: Option<&Column>,
        other: Option<&Column>,
        is_text: bool,
    ) -> Result<Vec<NoteMatch>, Failure> {
        let named = [Some(word), sound, other];
        let text = |column: Option<&Column>, row: usize| {
            let text = column.map_or("", |column| &column.values[row]);
            cut(text, MAX_NOTE_BYTES).to_owned()
        };
        let spoken = |row: usize| match sound.and_then(|column| column.sounds[row].as_deref()) {
            Some(sound) => cut(sound, MAX_NOTE_BYTES).to_owned(),
            None => text(sound, row),
        };
        let is_whole = |row: &usize| {
            let mut all = named.iter().flatten();
            all.all(|column| !column.values[*row].is_empty())
        };
        let rows = (0..word.values.len()).filter(is_whole);
        let notes = rows.map(|row| NoteText {
            form: text(Some(word), row),
            sound: spoken(row),
            meaning: text(other, row),
            text: text(other.filter(|_| is_text), row),
        });
        self.matched(reader, notes.collect())
    }

    /// The best way in which a package could read the notes, or nothing if it reads too little.
    fn guess(&self, reader: &Reader, columns: &[Column]) -> Result<Option<Guess>, Failure> {
        let read = columns.iter().map(|column| self.read(reader, column));
        let read = read.collect::<Result<Vec<_>, _>>()?;
        let mut words: Vec<_> = (0..columns.len())
            .filter(|at| read[*at].words >= 0.5 && columns[*at].can_be(ColumnPart::Word))
            .collect();
        words.sort_by(|one, other| read[*other].words.total_cmp(&read[*one].words));
        let mut best: Option<Guess> = None;
        for word in words.into_iter().take(TRIED) {
            let guess = self.around(reader, columns, &read, word)?;
            if best.as_ref().is_none_or(|best| guess.score > best.score) {
                best = Some(guess);
            }
        }
        if best.is_some() {
            return Ok(best);
        }
        let mut texts: Vec<_> = (0..columns.len())
            .filter(|at| read[*at].texts >= MOST && columns[*at].can_be(ColumnPart::Sentence))
            .collect();
        // A text that only says how another one sounds comes after it.
        texts.sort_by(|one, other| read[*one].sounds.total_cmp(&read[*other].sounds));
        let Some(&sentence) = texts.first() else {
            return Ok(None);
        };
        let mut reading = None;
        let can_sound =
            |at: &usize| read[*at].sounds >= MOST && columns[*at].can_be(ColumnPart::Reading);
        for at in (0..columns.len()).filter(|at| *at != sentence && can_sound(at)) {
            better(&mut reading, at, columns[at].spells(&columns[sentence]));
        }
        Ok(Some(Guess {
            word: None,
            knows: read[sentence].texts,
            score: reading.map_or(0.0, |(_, rate)| rate),
            reading,
            meaning: None,
            sentence: Some((sentence, 1.0)),
            read,
        }))
    }

    fn around(
        &self,
        reader: &Reader,
        columns: &[Column],
        read: &[Read],
        word: usize,
    ) -> Result<Guess, Failure> {
        let (mut reading, mut meaning, mut sentence) = (None, None, None);
        let agree = |rows: &[NoteMatch], says: fn(&NoteMatch) -> Option<bool>| {
            let known = rows.iter().filter(|row| row.form);
            let (all, agree) = known.fold((0, 0), |(all, agree), row| {
                (all + 1, agree + usize::from(says(row) == Some(true)))
            });
            rate(agree, all)
        };
        let others = || (0..columns.len()).filter(move |at| *at != word);
        // A field that is there for the reading goes before a reading above the word.
        let sounding = others()
            .filter(|at| columns[*at].can_be(ColumnPart::Reading))
            .filter(|at| read[*at].sounds >= 0.5 || columns[*at].has_sounds());
        for at in sounding.chain(columns[word].has_sounds().then_some(word)) {
            let rows = self.pair(reader, &columns[word], Some(&columns[at]), None, false)?;
            better(&mut reading, at, agree(&rows, |row| row.sound));
        }
        let sound = reading.filter(|(_, rate)| *rate >= MOST).map(|(at, _)| at);
        let mut held = Vec::new();
        for at in others().filter(|at| Some(*at) != sound && columns[*at].says_something()) {
            let sound = sound.map(|at| &columns[at]);
            let is_text = read[at].texts >= 0.5;
            let rows = self.pair(reader, &columns[word], sound, Some(&columns[at]), is_text)?;
            if columns[at].can_be(ColumnPart::Meaning) {
                better(&mut meaning, at, agree(&rows, |row| row.meaning));
            }
            let holding = rows.iter().filter(|row| row.held == Some(true)).count();
            if rows.len() >= 3 && is_text && columns[at].can_be(ColumnPart::Sentence) {
                held.push((at, rate(holding, rows.len())));
            }
        }
        let agreed = meaning
            .filter(|(_, rate)| *rate >= AGREES)
            .map(|(at, _)| at);
        for (at, rate) in held.into_iter().filter(|(at, _)| Some(*at) != agreed) {
            better(&mut sentence, at, rate);
        }
        let mut score = read[word].words;
        for (is_so, worth) in [
            (holds(reading, MOST), 2.0),
            (holds(sentence, MOST), 2.0),
            (agreed.is_some(), 1.0),
            (columns[word].is_front, 0.5),
        ] {
            score += if is_so { worth } else { 0.0 };
        }
        Ok(Guess {
            word: Some(word),
            knows: read[word].words,
            reading,
            meaning,
            sentence,
            score,
            read: read.to_vec(),
        })
    }
}

/// The first column with text that is free and that nobody refused for this part.
pub(crate) fn next_free(group: &Group, part: ColumnPart, taken: &ImportColumns) -> Option<String> {
    let taken = [&taken.word, &taken.reading, &taken.meaning, &taken.sentence];
    let is_free = |name: &String| !taken.contains(&&Some(name.clone()));
    let columns = columns(group);
    let mut all = group.names.iter().zip(&columns);
    all.find(|(name, column)| column.says_something() && column.can_be(part) && is_free(name))
        .map(|(name, _)| name.clone())
}

/// The setup that is found, and for each part whether it is sure and why.
pub(crate) type Found = (ImportSetup, Vec<ColumnFinding>);

/// Whether a field says something that nothing explains: it is no part of the note that was proven,
/// and no package reads it. Then the notes may be about a language that no package reads.
fn has_unexplained(columns: &[Column], proven: &[usize], reads: &[&[Read]]) -> bool {
    let is_read = |at: usize| {
        let mut all = reads.iter().map(|read| read[at]);
        all.any(Read::explains)
    };
    let mut open = columns.iter().enumerate();
    open.any(|(at, column)| column.says_something() && !proven.contains(&at) && !is_read(at))
}

impl Guess {
    /// The fields of which something else in the notes or a dictionary says what they are.
    fn proven(&self, others: &[&Guess]) -> Vec<usize> {
        let sure = |part: Part, least| part.filter(|(_, rate)| *rate >= least).map(|(at, _)| at);
        let parts = [
            self.word,
            sure(self.reading, MOST),
            sure(self.sentence, MOST),
            sure(self.meaning, AGREES).or_else(|| crossed(self, others)),
        ];
        parts.into_iter().flatten().collect()
    }
}

/// Whether a doubtful guess is too far from the notes to be offered: its language does not read what
/// the cards ask, or most of the fields say something that nobody reads. One careless tap would
/// confirm it.
fn is_far_off(guess: &Guess, rivals: &[&Guess], columns: &[Column]) -> bool {
    let is_ours = |at: usize| guess.read[at].reads();
    let says = || (0..columns.len()).filter(|at| columns[*at].says_something());
    let mut front = says().filter(|at| columns[*at].is_front).peekable();
    if front.peek().is_some() && !front.any(is_ours) {
        return true;
    }
    let proven = guess.proven(rivals);
    let is_read = |at: usize| {
        is_ours(at) || proven.contains(&at) || rivals.iter().any(|rival| rival.read[at].explains())
    };
    says().filter(|at| !is_read(*at)).count() * 2 > says().count()
}

/// Whether the notes are certainly about the language of this reading, or why not. That they are few
/// is only said if nothing else speaks against it.
fn doubt(
    guess: &Guess,
    rivals: &[&Guess],
    columns: &[Column],
    rows: usize,
) -> Option<ColumnReason> {
    let few = (rows < ENOUGH).then_some(ColumnReason::Few);
    doubt_in(guess, rivals, columns).or(few)
}

fn doubt_in(guess: &Guess, rivals: &[&Guess], columns: &[Column]) -> Option<ColumnReason> {
    let agrees = holds(guess.reading, MOST);
    if guess.knows < if agrees { 0.7 } else { 0.9 } {
        return Some(ColumnReason::Partly);
    }
    let reads = rivals.iter().map(|rival| rival.read.as_slice());
    let reads: Vec<_> = reads.chain([guess.read.as_slice()]).collect();
    if has_unexplained(columns, &guess.proven(rivals), &reads) {
        return Some(ColumnReason::Unexplained);
    }
    // Another language that knows a field as well is only out if its proof is weaker.
    let is_close = |rival: &&Guess| rival.knows >= MOST && rival.proof() >= guess.proof();
    if rivals.iter().any(is_close) {
        return Some(ColumnReason::Close);
    }
    if agrees {
        return None;
    }
    // Two texts side by side do not say which of them is learned.
    let Some(word) = guess.word else {
        return Some(ColumnReason::Close);
    };
    let is_proven = guess.proof() > 0 || holds(guess.meaning, AGREES);
    let is_own = guess.read[word].own >= OWN || holds(guess.sentence, MOST);
    let is_sure = columns[word].is_front && is_proven && is_own;
    (!is_sure).then_some(ColumnReason::Close)
}

fn finding(part: ColumnPart, sure: bool, reason: ColumnReason) -> ColumnFinding {
    ColumnFinding { part, sure, reason }
}

/// The column that holds nothing but the files of one kind.
fn files(
    group: &Group,
    columns: &[Column],
    (part, proof): (ColumnPart, ColumnReason),
    is_one: fn(&Column) -> bool,
) -> (Option<String>, ColumnFinding) {
    let mut found = (0..columns.len()).filter(|at| is_one(&columns[*at]));
    let first = found.next().map(|at| group.names[at].clone());
    let (sure, reason) = match (&first, found.next()) {
        (Some(_), None) => (true, proof),
        (Some(_), Some(_)) => (false, ColumnReason::Close),
        (None, _) => (true, ColumnReason::NothingLeft),
    };
    (first, finding(part, sure, reason))
}

fn sound(group: &Group, columns: &[Column]) -> (Option<String>, ColumnFinding) {
    let what = (ColumnPart::Sound, ColumnReason::Recordings);
    files(group, columns, what, |column| column.is_recording)
}

fn picture(group: &Group, columns: &[Column]) -> (Option<String>, ColumnFinding) {
    let what = (ColumnPart::Picture, ColumnReason::Pictures);
    files(group, columns, what, |column| column.is_picture)
}

/// Why a part is open: nobody reads the fields that could be it, or somebody does.
fn open(could_be: &[usize], guesses: &[&Guess], otherwise: ColumnReason) -> ColumnReason {
    let is_read = |at: &usize| guesses.iter().any(|guess| guess.read[*at].reads());
    if could_be.iter().any(is_read) {
        otherwise
    } else {
        ColumnReason::Unread
    }
}

/// What can be said if no package reads the notes, or none well enough to be offered: the front of the
/// first card shows the word.
fn unread(
    group: &Group,
    columns: &[Column],
    guesses: &[&Guess],
    language: (Option<ImportLanguage>, ColumnFinding),
) -> Found {
    let (sound, heard) = sound(group, columns);
    let (picture, seen) = picture(group, columns);
    let says = || (0..columns.len()).filter(|at| columns[*at].says_something());
    let mut could_be = says().filter(|at| columns[*at].can_be(ColumnPart::Word));
    let word = could_be.clone().find(|at| columns[*at].is_front);
    let word = word.or_else(|| could_be.next());
    let left: Vec<_> = says().filter(|at| Some(*at) != word).collect();
    let missing = open(&left, guesses, ColumnReason::Close);
    let part = |part| finding(part, false, missing);
    let word_is = open(word.as_slice(), guesses, ColumnReason::Close);
    let setup = ImportSetup {
        language: language.0,
        columns: ImportColumns {
            word: word.map(|at| group.names[at].clone()),
            sound,
            picture,
            ..ImportColumns::default()
        },
        left_out: false,
    };
    let findings = vec![
        language.1,
        finding(ColumnPart::Word, false, word_is),
        part(ColumnPart::Reading),
        part(ColumnPart::Meaning),
        heard,
        part(ColumnPart::Sentence),
        seen,
    ];
    (setup, findings)
}

/// The field that another package takes for its word while it finds our word in its dictionary as
/// the meaning. Then a dictionary says that the two mean the same.
fn crossed(guess: &Guess, others: &[&Guess]) -> Option<usize> {
    let word = guess.word?;
    others.iter().find_map(|other| {
        let (meaning, rate) = other.meaning?;
        (rate >= AGREES && meaning == word)
            .then_some(other.word)
            .flatten()
    })
}

/// Works out what every field is once the language is known.
fn told(
    group: &Group,
    columns: &[Column],
    guess: &Guess,
    others: &[&Guess],
    language: (ImportLanguage, ColumnFinding),
) -> Found {
    let name = |at: usize| group.names[at].clone();
    let is_sure = language.1.sure;
    let reading = guess.reading.filter(|(_, rate)| *rate >= 0.5);
    let agreed = guess.meaning.filter(|(_, rate)| *rate >= AGREES);
    let agreed = agreed.map(|(at, _)| at).or_else(|| crossed(guess, others));
    let agreed = agreed.filter(|at| columns[*at].can_be(ColumnPart::Meaning));
    let sentence = guess
        .sentence
        .filter(|(at, rate)| Some(*at) != agreed && *rate > 0.0);
    let taken = [
        guess.word,
        agreed,
        reading.map(|one| one.0),
        sentence.map(|one| one.0),
    ];
    let left: Vec<usize> = (0..columns.len())
        .filter(|at| columns[*at].says_something() && !taken.contains(&Some(*at)))
        .collect();
    let (sound, heard) = sound(group, columns);
    let (picture, seen) = picture(group, columns);
    let alone = match left.as_slice() {
        [only] if agreed.is_none() && columns[*only].can_be(ColumnPart::Meaning) => Some(*only),
        _ => None,
    };
    // Whatever nobody could read is taken for the meaning if it stands alone.
    let has_more = !left.is_empty() && alone.is_none();

    let word = match guess.word {
        Some(word) => {
            let is_part = |at: usize| {
                agreed == Some(at) || reading.is_some_and(|(own, rate)| own == at && rate >= MOST)
            };
            let is_close = |at: usize| guess.read[at].words + 0.15 >= guess.read[word].words;
            let has_rival = (0..columns.len()).any(|at| at != word && !is_part(at) && is_close(at));
            if has_rival {
                finding(ColumnPart::Word, false, ColumnReason::Close)
            } else {
                finding(ColumnPart::Word, is_sure, ColumnReason::Read)
            }
        }
        None => finding(ColumnPart::Word, is_sure, ColumnReason::NothingLeft),
    };
    let all: Vec<_> = others.iter().copied().chain([guess]).collect();
    let read = match reading {
        Some((_, rate)) if rate >= MOST => (is_sure, ColumnReason::Agrees),
        Some(_) => (false, ColumnReason::Partly),
        None if has_more => (false, open(&left, &all, ColumnReason::Close)),
        None => (is_sure, ColumnReason::NothingLeft),
    };
    let meant = match (agreed, alone) {
        (Some(_), _) => (is_sure, ColumnReason::Agrees),
        (None, Some(_)) => (false, ColumnReason::OnlyOneLeft),
        (None, None) if has_more => (false, ColumnReason::Close),
        (None, None) => (is_sure, ColumnReason::NothingLeft),
    };
    let is_text = |at: &usize| guess.read[*at].texts >= 0.3 && Some(*at) != alone;
    let said = match (sentence, guess.word) {
        (Some(_), None) => (is_sure, ColumnReason::Read),
        (Some((_, rate)), _) if rate >= MOST => (is_sure, ColumnReason::HoldsWord),
        (Some(_), _) => (false, ColumnReason::Partly),
        (None, _) if left.iter().any(is_text) => (false, ColumnReason::Partly),
        (None, _) => (is_sure, ColumnReason::NothingLeft),
    };
    let setup = ImportSetup {
        language: Some(language.0),
        columns: ImportColumns {
            word: guess.word.map(name),
            // A reading above the word needs no field of its own.
            reading: reading
                .filter(|(at, _)| Some(*at) != guess.word)
                .map(|(at, _)| name(at)),
            meaning: agreed.or(alone).map(name),
            sound,
            sentence: sentence.map(|(at, _)| name(at)),
            picture,
        },
        left_out: false,
    };
    let findings = vec![
        language.1,
        word,
        finding(ColumnPart::Reading, read.0, read.1),
        finding(ColumnPart::Meaning, meant.0, meant.1),
        heard,
        finding(ColumnPart::Sentence, said.0, said.1),
        seen,
    ];
    (setup, findings)
}

impl Readers {
    /// Reads a group of notes. A language the learner chose is not doubted.
    pub fn recognize(
        &self,
        group: &Group,
        chosen: Option<&ImportLanguage>,
    ) -> Result<Found, Failure> {
        let mut found = self.recognize_all(std::slice::from_ref(group), chosen)?;
        Ok(found.remove(0))
    }

    /// The same for several groups. One package reads all of them before the next one does, because
    /// only one is awake at a time and waking it takes longer than reading.
    pub fn recognize_all(
        &self,
        groups: &[Group],
        chosen: Option<&ImportLanguage>,
    ) -> Result<Vec<Found>, Failure> {
        let columns: Vec<_> = groups.iter().map(columns).collect();
        let mut guesses: Vec<_> = groups.iter().map(|_| Guesses::default()).collect();
        for reader in &self.list {
            for (columns, guesses) in columns.iter().zip(&mut guesses) {
                // What a package cannot read of one deck says nothing about the others.
                let guess = match self.guess(reader, columns) {
                    Ok(guess) => guess,
                    Err(error @ (Failure::Busy | Failure::Cancelled)) => return Err(error),
                    Err(error) => {
                        eprintln!("{} did not read a group of rows: {error}", reader.id);
                        guesses.has_failed = true;
                        None
                    }
                };
                guesses.each.push(guess);
            }
        }
        let each = groups.iter().zip(&columns).zip(&guesses);
        let found =
            each.map(|((group, columns), guesses)| self.judge(group, columns, guesses, chosen));
        Ok(found.collect())
    }

    /// What the guesses of all packages, in their order, say together.
    fn judge(
        &self,
        group: &Group,
        columns: &[Column],
        guesses: &Guesses,
        chosen: Option<&ImportLanguage>,
    ) -> Found {
        let Guesses {
            each: guesses,
            has_failed,
        } = guesses;
        let all: Vec<_> = guesses.iter().flatten().collect();
        let others = |at: usize| -> Vec<&Guess> {
            let others = guesses.iter().enumerate();
            let others = others.filter(|(other, _)| *other != at);
            others.filter_map(|(_, guess)| guess.as_ref()).collect()
        };
        if let Some(chosen) = chosen {
            let sure = finding(ColumnPart::Language, true, ColumnReason::Chosen);
            let package = chosen.package_id.as_ref();
            let at = self
                .list
                .iter()
                .position(|reader| Some(&reader.id) == package);
            let guess = at.and_then(|at| Some((at, guesses[at].as_ref()?)));
            let Some((at, guess)) = guess else {
                return unread(group, columns, &all, (Some(chosen.clone()), sure));
            };
            let mut found = told(group, columns, guess, &others(at), (chosen.clone(), sure));
            // Only the language was said, so a word that the package hardly knows stays unsure.
            let doubt = match () {
                () if group.rows.len() < ENOUGH => Some(ColumnReason::Few),
                () if guess.knows < MOST => Some(ColumnReason::Partly),
                () => None,
            };
            let named = |one: &&mut ColumnFinding| {
                matches!(one.part, ColumnPart::Word | ColumnPart::Sentence)
            };
            if let Some(reason) = doubt {
                for one in found.1.iter_mut().filter(named) {
                    (one.sure, one.reason) = (false, reason);
                }
            }
            return found;
        }
        if *has_failed {
            let none = finding(ColumnPart::Language, false, ColumnReason::Unread);
            return unread(group, columns, &all, (None, none));
        }
        let mut best: Option<(usize, &Guess)> = None;
        for (at, guess) in guesses.iter().enumerate() {
            let order = |guess: &Guess| (guess.proof(), guess.score);
            if let Some(guess) = guess
                && best.is_none_or(|(_, best)| order(guess) > order(best))
            {
                best = Some((at, guess));
            }
        }
        let Some((at, guess)) = best.filter(|(_, guess)| guess.knows >= 0.75 || guess.proof() > 0)
        else {
            let says: Vec<_> = (0..columns.len())
                .filter(|at| columns[*at].says_something())
                .collect();
            let reason = open(&says, &all, ColumnReason::Partly);
            let none = finding(ColumnPart::Language, false, reason);
            return unread(group, columns, &all, (None, none));
        };
        let reader = &self.list[at];
        let language = ImportLanguage {
            package_id: Some(reader.id.clone()),
            name: reader.label.clone(),
        };
        let others = others(at);
        let doubt = doubt(guess, &others, columns, group.rows.len());
        let reason = doubt.unwrap_or(ColumnReason::Read);
        let sure = finding(ColumnPart::Language, doubt.is_none(), reason);
        if doubt.is_some() && is_far_off(guess, &others, columns) {
            return unread(group, columns, &all, (None, sure));
        }
        told(group, columns, guess, &others, (language, sure))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_costs_too_much_is_asked_in_halves_and_only_its_own_value_stays_unread() {
        let mut asked = Vec::new();
        let mut ask = |values: &[u32]| {
            asked.push(values.len());
            match values.iter().sum() {
                0..=32 => Ok(values.to_vec()),
                _ => Err(Failure::Exhausted),
            }
        };
        let answers = in_halves(&[7, 8, 9, 7, 1, 40, 2, 3], &mut ask).unwrap();
        let answers: Vec<_> = answers.into_iter().collect();
        assert_eq!(
            answers,
            [
                Some(vec![7, 8, 9, 7]),
                Some(vec![1]),
                None,
                Some(vec![2, 3])
            ]
        );
        assert_eq!(asked, [8, 4, 4, 2, 1, 1, 2]);
        let mut fails = |_: &[u32]| Err::<(), _>(Failure::Operation("broken".into()));
        assert!(in_halves(&[1, 2], &mut fails).is_err());
    }
}
