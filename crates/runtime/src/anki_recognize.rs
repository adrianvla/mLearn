//! Finds out which field of a note type is what, from what the notes hold. Packages say what they
//! can read; nothing here knows a language, and the names of the fields decide nothing. A part is
//! sure only if something proves it: the dictionary, a text that holds the word, or a recording.
use crate::{
    Installed,
    execution::{Cancellation, Failure},
    guest::{LanguageAction, LanguageWork},
    guest_gate::{GuestGate, GuestGuard},
};
use mlearn_core::{
    AnkiFields, AnkiFinding, AnkiLanguage, AnkiPart, AnkiReason, AnkiSetup,
    package::{
        MAX_NOTE_BYTES, MAX_NOTES, MAX_SAMPLE, MAX_SAMPLE_BYTES, MatchRequest, NoteMatch, NoteText,
        SampleRequest,
    },
};
use mlearn_storage::anki_text;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// As many notes of a layout are looked at.
pub(crate) const SAMPLE: usize = MAX_SAMPLE;
/// Fewer notes tell nothing.
const ENOUGH: usize = 5;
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
            let notes = notes.to_vec();
            let _slot = self.turn()?;
            found.extend(reader.work.matched(&MatchRequest { notes })?.notes);
        }
        Ok(found)
    }
}

pub(crate) fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Notes that are read alike: the names of their fields, the ones their first card shows on its
/// front, and the fields of some of the notes as Anki has them.
pub(crate) struct Group {
    pub names: Vec<String>,
    pub front: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

struct Column {
    values: Vec<String>,
    /// How each value sounds, where the field itself says it above its signs.
    sounds: Vec<Option<String>>,
    filled: usize,
    is_recording: bool,
    is_numbers: bool,
    is_front: bool,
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
        let raw = group.rows.iter();
        let raw: Vec<_> = raw
            .map(|row| row.get(at).map_or("", String::as_str))
            .collect();
        let values: Vec<_> = raw.iter().map(|value| anki_text::plain(value)).collect();
        let filled = values.iter().filter(|value| !value.is_empty()).count();
        let heard = raw.iter().zip(&values);
        let heard = heard.filter(|(raw, value)| value.is_empty() && raw.contains("[sound:"));
        let heard = heard.count();
        let numbers = values.iter().filter(|value| is_number(value)).count();
        Column {
            is_recording: heard > 0 && heard >= filled * 4,
            is_numbers: filled > 0 && rate(numbers, filled) >= MOST,
            is_front: group.front.contains(&group.names[at]),
            sounds: raw.iter().map(|value| anki_text::sounded(value)).collect(),
            values,
            filled,
        }
    };
    (0..group.names.len()).map(column).collect()
}

impl Column {
    fn says_something(&self) -> bool {
        self.filled > 0 && !self.is_numbers && !self.is_recording
    }

    /// How often a value of this field has the value of another one in it.
    fn holds(&self, other: &Self) -> f32 {
        let pairs = self.values.iter().zip(&other.values);
        let pairs = pairs.filter(|(text, word)| !text.is_empty() && !word.is_empty());
        let (mut held, mut all) = (0, 0);
        for (text, word) in pairs {
            let has = text.to_lowercase().contains(&word.to_lowercase());
            all += 1;
            held += usize::from(has && text.len() > word.len());
        }
        if all < 3 { 0.0 } else { rate(held, all) }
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
        let _slot = self.turn()?;
        let page = reader.work.sample(&SampleRequest { values })?;
        Ok(Read {
            words: rate(page.words as usize, all),
            sounds: rate(page.sounds as usize, all),
            texts: rate(page.texts as usize, all),
            own: rate(page.own as usize, all),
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
            .filter(|at| read[*at].words >= 0.5)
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
            .filter(|at| read[*at].texts >= MOST)
            .collect();
        // A text that only says how another one sounds comes after it.
        texts.sort_by(|one, other| read[*one].sounds.total_cmp(&read[*other].sounds));
        let Some(&sentence) = texts.first() else {
            return Ok(None);
        };
        let mut reading = None;
        for at in (0..columns.len()).filter(|at| *at != sentence && read[*at].sounds >= MOST) {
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
        let sounding = others().filter(|at| read[*at].sounds >= 0.5 || columns[*at].has_sounds());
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
            better(&mut meaning, at, agree(&rows, |row| row.meaning));
            let holding = rows.iter().filter(|row| row.held == Some(true)).count();
            if rows.len() >= 3 && is_text {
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

/// The setup that is found, and for each part whether it is sure and why.
pub(crate) type Found = (AnkiSetup, Vec<AnkiFinding>);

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

/// Whether the notes are certainly about the language of this reading, or why not.
fn doubt(guess: &Guess, rivals: &[&Guess], columns: &[Column], rows: usize) -> Option<AnkiReason> {
    let agrees = holds(guess.reading, MOST);
    if rows < ENOUGH {
        return Some(AnkiReason::Few);
    }
    if guess.knows < if agrees { 0.7 } else { 0.9 } {
        return Some(AnkiReason::Partly);
    }
    let reads = rivals.iter().map(|rival| rival.read.as_slice());
    let reads: Vec<_> = reads.chain([guess.read.as_slice()]).collect();
    if has_unexplained(columns, &guess.proven(rivals), &reads) {
        return Some(AnkiReason::Unexplained);
    }
    // Another language that knows a field as well is only out if its proof is weaker.
    let is_close = |rival: &&Guess| rival.knows >= MOST && rival.proof() >= guess.proof();
    if rivals.iter().any(is_close) {
        return Some(AnkiReason::Close);
    }
    if agrees {
        return None;
    }
    // Two texts side by side do not say which of them is learned.
    let Some(word) = guess.word else {
        return Some(AnkiReason::Close);
    };
    let is_proven = guess.proof() > 0 || holds(guess.meaning, AGREES);
    let is_own = guess.read[word].own >= OWN || holds(guess.sentence, MOST);
    let is_sure = columns[word].is_front && is_proven && is_own;
    (!is_sure).then_some(AnkiReason::Close)
}

fn finding(part: AnkiPart, sure: bool, reason: AnkiReason) -> AnkiFinding {
    AnkiFinding { part, sure, reason }
}

/// The field that holds the recordings.
fn sound(group: &Group, columns: &[Column]) -> (Option<String>, AnkiFinding) {
    let mut recordings = (0..columns.len()).filter(|at| columns[*at].is_recording);
    let first = recordings.next().map(|at| group.names[at].clone());
    let (sure, reason) = match (&first, recordings.next()) {
        (Some(_), None) => (true, AnkiReason::Recordings),
        (Some(_), Some(_)) => (false, AnkiReason::Close),
        (None, _) => (true, AnkiReason::NothingLeft),
    };
    (first, finding(AnkiPart::Sound, sure, reason))
}

/// Why a part is open: nobody reads the fields that could be it, or somebody does.
fn open(could_be: &[usize], guesses: &[&Guess], otherwise: AnkiReason) -> AnkiReason {
    let is_read = |at: &usize| guesses.iter().any(|guess| guess.read[*at].reads());
    if could_be.iter().any(is_read) {
        otherwise
    } else {
        AnkiReason::Unread
    }
}

/// What can be said if no package reads the notes, or none well enough to be offered: the front of the
/// first card shows the word.
fn unread(
    group: &Group,
    columns: &[Column],
    guesses: &[&Guess],
    language: (Option<AnkiLanguage>, AnkiFinding),
) -> Found {
    let (sound, heard) = sound(group, columns);
    let says = || (0..columns.len()).filter(|at| columns[*at].says_something());
    let word = says().find(|at| columns[*at].is_front);
    let word = word.or_else(|| says().next());
    let left: Vec<_> = says().filter(|at| Some(*at) != word).collect();
    let missing = open(&left, guesses, AnkiReason::Close);
    let part = |part| finding(part, false, missing);
    let word_is = open(word.as_slice(), guesses, AnkiReason::Close);
    let setup = AnkiSetup {
        language: language.0,
        fields: AnkiFields {
            word: word.map(|at| group.names[at].clone()),
            sound,
            ..AnkiFields::default()
        },
        left_out: false,
    };
    let findings = vec![
        language.1,
        finding(AnkiPart::Word, false, word_is),
        part(AnkiPart::Reading),
        part(AnkiPart::Meaning),
        heard,
        part(AnkiPart::Sentence),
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
    language: (AnkiLanguage, AnkiFinding),
) -> Found {
    let name = |at: usize| group.names[at].clone();
    let is_sure = language.1.sure;
    let reading = guess.reading.filter(|(_, rate)| *rate >= 0.5);
    let agreed = guess.meaning.filter(|(_, rate)| *rate >= AGREES);
    let agreed = agreed.map(|(at, _)| at).or_else(|| crossed(guess, others));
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
    let alone = match left.as_slice() {
        [only] if agreed.is_none() => Some(*only),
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
                finding(AnkiPart::Word, false, AnkiReason::Close)
            } else {
                finding(AnkiPart::Word, is_sure, AnkiReason::Read)
            }
        }
        None => finding(AnkiPart::Word, is_sure, AnkiReason::NothingLeft),
    };
    let all: Vec<_> = others.iter().copied().chain([guess]).collect();
    let read = match reading {
        Some((_, rate)) if rate >= MOST => (is_sure, AnkiReason::Agrees),
        Some(_) => (false, AnkiReason::Partly),
        None if has_more => (false, open(&left, &all, AnkiReason::Close)),
        None => (is_sure, AnkiReason::NothingLeft),
    };
    let meant = match (agreed, alone) {
        (Some(_), _) => (is_sure, AnkiReason::Agrees),
        (None, Some(_)) => (false, AnkiReason::OnlyOneLeft),
        (None, None) if has_more => (false, AnkiReason::Close),
        (None, None) => (is_sure, AnkiReason::NothingLeft),
    };
    let is_text = |at: &usize| guess.read[*at].texts >= 0.3 && Some(*at) != alone;
    let said = match (sentence, guess.word) {
        (Some(_), None) => (is_sure, AnkiReason::Read),
        (Some((_, rate)), _) if rate >= MOST => (is_sure, AnkiReason::HoldsWord),
        (Some(_), _) => (false, AnkiReason::Partly),
        (None, _) if left.iter().any(is_text) => (false, AnkiReason::Partly),
        (None, _) => (is_sure, AnkiReason::NothingLeft),
    };
    let setup = AnkiSetup {
        language: Some(language.0),
        fields: AnkiFields {
            word: guess.word.map(name),
            // A reading above the word needs no field of its own.
            reading: reading
                .filter(|(at, _)| Some(*at) != guess.word)
                .map(|(at, _)| name(at)),
            meaning: agreed.or(alone).map(name),
            sound,
            sentence: sentence.map(|(at, _)| name(at)),
        },
        left_out: false,
    };
    let findings = vec![
        language.1,
        word,
        finding(AnkiPart::Reading, read.0, read.1),
        finding(AnkiPart::Meaning, meant.0, meant.1),
        heard,
        finding(AnkiPart::Sentence, said.0, said.1),
    ];
    (setup, findings)
}

impl Readers {
    /// Reads a group of notes. A language the learner chose is not doubted.
    pub fn recognize(
        &self,
        group: &Group,
        chosen: Option<&AnkiLanguage>,
    ) -> Result<Found, Failure> {
        let columns = columns(group);
        let guesses = self.list.iter().map(|reader| self.guess(reader, &columns));
        let guesses = guesses.collect::<Result<Vec<_>, _>>()?;
        let all: Vec<_> = guesses.iter().flatten().collect();
        let others = |at: usize| -> Vec<&Guess> {
            let others = guesses.iter().enumerate();
            let others = others.filter(|(other, _)| *other != at);
            others.filter_map(|(_, guess)| guess.as_ref()).collect()
        };
        if let Some(chosen) = chosen {
            let sure = finding(AnkiPart::Language, true, AnkiReason::Chosen);
            let package = chosen.package_id.as_ref();
            let at = self
                .list
                .iter()
                .position(|reader| Some(&reader.id) == package);
            let guess = at.and_then(|at| Some((at, guesses[at].as_ref()?)));
            let Some((at, guess)) = guess else {
                return Ok(unread(group, &columns, &all, (Some(chosen.clone()), sure)));
            };
            let mut found = told(group, &columns, guess, &others(at), (chosen.clone(), sure));
            // Only the language was said, so a word that the package hardly knows stays unsure.
            let doubt = match () {
                () if group.rows.len() < ENOUGH => Some(AnkiReason::Few),
                () if guess.knows < MOST => Some(AnkiReason::Partly),
                () => None,
            };
            let named =
                |one: &&mut AnkiFinding| matches!(one.part, AnkiPart::Word | AnkiPart::Sentence);
            if let Some(reason) = doubt {
                for one in found.1.iter_mut().filter(named) {
                    (one.sure, one.reason) = (false, reason);
                }
            }
            return Ok(found);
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
            let reason = open(&says, &all, AnkiReason::Partly);
            let none = finding(AnkiPart::Language, false, reason);
            return Ok(unread(group, &columns, &all, (None, none)));
        };
        let reader = &self.list[at];
        let language = AnkiLanguage {
            package_id: Some(reader.id.clone()),
            name: reader.label.clone(),
        };
        let others = others(at);
        let doubt = doubt(guess, &others, &columns, group.rows.len());
        let reason = doubt.unwrap_or(AnkiReason::Read);
        let sure = finding(AnkiPart::Language, doubt.is_none(), reason);
        if doubt.is_some() && is_far_off(guess, &others, &columns) {
            return Ok(unread(group, &columns, &all, (None, sure)));
        }
        Ok(told(group, &columns, guess, &others, (language, sure)))
    }

    /// Whether every filled field is one of `proven` or can be read.
    fn is_explained(&self, columns: &[Column], proven: &[usize]) -> Result<bool, Failure> {
        let mut reads = Vec::new();
        for reader in &self.list {
            let read = columns.iter().map(|column| self.read(reader, column));
            reads.push(read.collect::<Result<Vec<_>, _>>()?);
        }
        let reads: Vec<_> = reads.iter().map(Vec::as_slice).collect();
        Ok(!has_unexplained(columns, proven, &reads))
    }

    /// Whether notes from another deck are certainly read in the same way.
    pub fn fits(&self, group: &Group, setup: &AnkiSetup) -> Result<bool, Failure> {
        let package = setup.language.as_ref();
        let package = package.and_then(|language| language.package_id.as_deref());
        let Some(reader) = package.and_then(|id| self.get(id)) else {
            return Ok(false);
        };
        let columns = columns(group);
        let place = |name: &Option<String>| {
            let mut names = group.names.iter();
            let at = names.position(|own| Some(own) == name.as_ref())?;
            Some(at).filter(|at| columns[*at].filled > 0)
        };
        let fields = &setup.fields;
        let (sentence, meaning) = (place(&fields.sentence), place(&fields.meaning));
        let Some(word) = place(&fields.word) else {
            let Some(sentence) = sentence.filter(|_| fields.word.is_none()) else {
                return Ok(false);
            };
            let is_read = self.read(reader, &columns[sentence])?.texts >= 0.9;
            let reading = place(&fields.reading);
            let reading = reading.filter(|at| columns[*at].spells(&columns[sentence]) >= MOST);
            let proven: Vec<_> = [Some(sentence), reading].into_iter().flatten().collect();
            return Ok(is_read && self.is_explained(&columns, &proven)?);
        };
        let reading = place(&fields.reading);
        let sound = reading.map(|at| &columns[at]);
        let meant = meaning.map(|at| &columns[at]);
        let read = self.read(reader, &columns[word])?;
        let rows = self.pair(reader, &columns[word], sound, meant, false)?;
        let known: Vec<_> = rows.iter().filter(|row| row.form).collect();
        let agrees = |says: fn(&NoteMatch) -> Option<bool>| {
            let agree = known.iter().filter(|row| says(row) == Some(true));
            rate(agree.count(), known.len())
        };
        let is_word = match reading {
            Some(_) => read.words >= 0.7 && agrees(|row| row.sound) >= MOST,
            None => {
                let said = sentence.map(|at| columns[at].holds(&columns[word]));
                read.words >= 0.95 && (read.own >= OWN || said.is_some_and(|rate| rate >= MOST))
            }
        };
        let meaning = meaning.filter(|_| agrees(|row| row.meaning) >= AGREES);
        let proven: Vec<_> = [Some(word), reading, meaning]
            .into_iter()
            .flatten()
            .collect();
        Ok(is_word && self.is_explained(&columns, &proven)?)
    }
}
