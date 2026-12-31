//! Every read of the dictionary goes through [`Lexicon`]: each key once per call, within a budget.
use crate::{
    analyses::{self, Class, Form},
    choose::holds_article,
    expressions::open_case,
    links,
    packs::{self, File, PackItem, Packs},
};
use miniz_oxide::inflate::decompress_slice_iter_to_slice;
use mlearn_core::history::Dot;
use mlearn_language_sdk::{
    RESOURCE_KEYS_MAX_PAGE_SIZE, ResourceKeyPage,
    serde_json::{self, Map, Value},
};
use serde::Deserialize;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

/// The host allows 1,024 reads in one call. The rest is a margin.
pub const MAX_LOOKUPS: usize = 800;
/// The host allows 64 million fuel in one call and ends a call that needs more without an answer. The
/// steps whose number depends on the text are counted before they are done, so that such a text is
/// refused in time.
const MAX_WORK: usize = 61_000;
/// What the steps cost, in thousands of fuel. Fitted in the host to ordinary and to very hard calls, so
/// that no call needs more than the sum and the margin; what happens between the steps is counted with them.
pub mod work {
    /// A word, a number or a mark.
    pub const TOKEN: usize = 10;
    pub const ENTRY: usize = 410;
    /// A word that is cut in two, such as *gibt's*.
    pub const GLUED: usize = 60;
    /// A form that a word of the text can be.
    pub const FORM: usize = 2;
    /// A word that a word of the text can be, beside the first two.
    pub const DOUBT: usize = 15;
    // For each block of bytes.
    pub const FIND: usize = 33;
    pub const LINES: usize = 45;
    /// With leaving out the expressions that cannot be there.
    pub const EXPRESSIONS: usize = 24;
    pub const JOINS: usize = 17;
    /// For 64 comparisons of an expression with a word.
    pub const MATCH: usize = 58;
    /// For 16 words that an expression with all its words is looked for in.
    pub const CANDIDATE: usize = 12;
    /// A verb with a prefix and its twin.
    pub const TWINS: usize = 12;
    /// Looking for the older names of a word.
    pub const OLDER: usize = 60;
    /// A word that this one was before.
    pub const BEFORE: usize = 100;
    /// An older name of a link.
    pub const NAME: usize = 28;
    /// What the older names of a link about a meaning begin with, for each name of its word.
    pub const START: usize = 16;
    /// A link that needs no pack.
    pub const LINK: usize = 110;
    /// A meaning with its links.
    pub const MEANING: usize = 210;
    /// Reading and unpacking what a pack says about an item.
    pub const PACK: usize = 150;
    /// The same for each block of its plain text.
    pub const PACKED: usize = 80;
}

/// Something of this length in blocks of 256, at least one.
pub fn blocks(length: usize) -> usize {
    1 + length / 256
}
pub const TOO_MUCH: &str = "Too much text at once";
/// Never hidden as a word or an expression that is not there.
pub const DAMAGED: &str = "The dictionary is damaged";
/// The longest value the host hands over, and more than any entry has once it is unpacked.
const MAX_UNPACKED: usize = 64 * 1024;
const SCHEMA: &str = "org.mlearn.german.lexicon";

/// Where the files come from: the host, or a fixture in tests. Only the words are ever listed.
pub trait Source {
    fn get(&self, file: File, key: &str) -> Result<Option<Vec<u8>>, String>;
    fn keys(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ResourceKeyPage, String>;
}

/// One line of `form/`: a word this spelling can be. What the rules ask again and again, its class
/// and its forms, is worked out once when the line is read.
#[derive(Debug)]
pub struct Line {
    pub id: String,
    pub spelling: String,
    pub codes: String,
    pub weight: u32,
    pub kind: Class,
    forms: OnceCell<Vec<Form>>,
    /// Where the basic form and the class end in `id`.
    ends: (usize, usize),
    folded: OnceCell<String>,
    names: OnceCell<Names>,
}

/// How an answer names a word: the item, and what is seen of it in the text.
#[derive(Debug)]
pub struct Names {
    pub item: Dot,
    pub dots: Vec<Dot>,
}

impl Line {
    pub fn new(id: &str, spelling: &str, codes: String, weight: u32) -> Self {
        let lemma = id.find('/').unwrap_or(id.len());
        let rest = id.get(lemma + 1..).unwrap_or_default();
        let class = rest.find('/').map_or(id.len(), |at| lemma + 1 + at);
        let mut line = Self {
            id: id.into(),
            spelling: spelling.into(),
            codes,
            weight,
            kind: Class::Other,
            forms: OnceCell::new(),
            ends: (lemma, class),
            folded: OnceCell::new(),
            names: OnceCell::new(),
        };
        line.kind = analyses::class_of(line.class());
        line
    }

    fn parse(text: &str) -> Option<Self> {
        let mut fields = pieces(text, b'\t');
        let id = fields.next()?;
        let spelling = fields.next()?;
        let codes = fields.next().unwrap_or("-").to_owned();
        let weight = fields.next().and_then(|w| w.parse().ok()).unwrap_or(0);
        (id.contains('/') && !spelling.is_empty()).then(|| Self::new(id, spelling, codes, weight))
    }

    pub fn lemma(&self) -> &str {
        &self.id[..self.ends.0]
    }

    /// Worked out only for a line that fits the text.
    pub fn forms(&self) -> &[Form] {
        self.forms.get_or_init(|| analyses::forms(self))
    }

    pub fn folded_lemma(&self) -> &str {
        self.folded.get_or_init(|| fold(self.lemma()))
    }

    pub fn names(&self) -> Result<&Names, String> {
        if let Some(names) = self.names.get() {
            return Ok(names);
        }
        let mut dots = vec![links::form_dot(self.lemma())?];
        if self.kind == Class::Noun
            && let Some(gender) = self.mark().filter(|m| matches!(*m, "der" | "die" | "das"))
        {
            dots.push(links::gender_dot(gender)?);
        }
        let item = if self.kind == Class::Name {
            links::name_dot(&self.id)?
        } else {
            links::word_dot(&self.id)?
        };
        Ok(self.names.get_or_init(|| Names { item, dots }))
    }

    pub fn class(&self) -> &str {
        self.id
            .get(self.ends.0 + 1..self.ends.1)
            .unwrap_or_default()
    }

    /// What tells two words of one spelling and class apart, such as the gender of a noun.
    pub fn mark(&self) -> Option<&str> {
        self.id.get(self.ends.1 + 1..)?.split('/').next()
    }

    pub fn codes(&self) -> impl Iterator<Item = &str> {
        pieces(&self.codes, b' ')
    }
}

/// The text between the signs. For the short lines of the dictionary this costs the guest half of what
/// `split` does.
fn pieces(text: &str, sign: u8) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest?;
        let Some(at) = text.bytes().position(|byte| byte == sign) else {
            rest = None;
            return Some(text);
        };
        rest = Some(&text[at + 1..]);
        Some(&text[..at])
    })
}

/// Lower case, with ß as ss: how `form/` keys are written.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    fold_letters(text)
}

#[inline(never)]
fn fold_letters(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            'ß' | 'ẞ' => folded.push_str("ss"),
            _ => folded.extend(letter.to_lowercase()),
        }
    }
    folded
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Part {
    pub text: String,
    pub id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asks {
    pub case: Option<String>,
    pub preposition: Option<String>,
    /// With *sich*: *sich annehmen* asks for a genitive, *annehmen* does not.
    pub reflexive: bool,
}

/// One of the words in a contraction: *willst* in *willste*.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Contracted {
    pub id: String,
    pub text: String,
    pub codes: String,
}

/// An entry, as `README.md` describes it. Fields it does not know are kept by the dictionary.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub lemma: String,
    pub class: String,
    pub gender: Vec<String>,
    pub gender_from: Option<String>,
    pub plural: Vec<String>,
    pub plural_from: Option<String>,
    pub ipa: Vec<String>,
    pub parts: Vec<Part>,
    /// Some source once gave it a meaning. It never says which, and reading a text may use it.
    pub has_meaning: bool,
    /// The names of its meanings that every pack can share.
    pub anchors: Vec<String>,
    pub prefix: Option<String>,
    pub separable: Option<bool>,
    pub base: Option<String>,
    pub past: Vec<String>,
    pub participle: Vec<String>,
    pub present: Vec<String>,
    pub forms_from: Option<String>,
    pub auxiliary: Vec<String>,
    pub asks: Vec<Asks>,
    pub region: Vec<String>,
    pub variant_of: Option<String>,
    pub variant: Option<String>,
    /// How usual the word is in all its forms.
    pub weight: u32,
    /// The words of a contraction, in every way it can be read.
    pub contracts: Vec<Vec<Contracted>>,
    /// Something in the dictionary could not be decoded.
    #[serde(skip)]
    pub incomplete: bool,
}

const ARTICLES: [&str; 12] = [
    "ein", "eine", "einen", "einem", "einer", "eines", "der", "die", "das", "den", "dem", "des",
];
const GAPS: [&str; 14] = [
    "jemand",
    "jemanden",
    "jemandem",
    "jemandes",
    "etwas",
    "etw.",
    "jmd.",
    "jmdn.",
    "jmdm.",
    "jmds.",
    "...",
    "…",
    "irgendwo",
    "irgendwie",
];

pub fn is_article(folded: &str) -> bool {
    ARTICLES.contains(&folded)
}

/// One word of an expression, or a place that the text fills. All texts are folded.
#[derive(Debug)]
pub enum Piece {
    Word {
        text: String,
        lemma: String,
        class: Class,
        /// An adjective or a number, which has endings.
        inflects: bool,
    },
    /// The article of a noun: *die Klappe*, *eine Entscheidung*.
    Article { definite: bool },
    /// *sich*, which stands for every reflexive pronoun.
    Reflexive,
    /// *seinen*, which stands for *meinen* and the others too.
    Possessive,
    /// *jemanden*, *etwas*.
    Open { case: u8, person: bool },
    /// *…*: any words.
    Words,
}

impl Piece {
    pub fn noun(&self) -> bool {
        matches!(
            self,
            Self::Word {
                class: Class::Noun,
                ..
            }
        )
    }

    /// Also with its article in it: *im*.
    pub fn preposition(&self) -> bool {
        matches!(self, Self::Word { text, class, .. }
            if *class == Class::Preposition || holds_article(text))
    }

    pub fn plural(&self) -> bool {
        self.noun() && matches!(self, Self::Word { text, lemma, .. } if text != lemma)
    }
}

/// What a text must have for an expression: a text is compared with many expressions, and hardly any
/// of them is there.
#[derive(Debug)]
pub struct Pattern {
    pub name: String,
    pub pieces: Vec<Piece>,
    /// It is said to someone, and otherwise the words mean what they say: *altes Haus*.
    pub greeting: bool,
}

impl Pattern {
    /// Whether it has at least two words that a text can show.
    pub fn several(&self) -> bool {
        let shown = |piece: &&Piece| matches!(piece, Piece::Word { .. } | Piece::Reflexive);
        self.pieces.iter().filter(shown).count() > 1
    }

    /// Its last verb: the place, the form it has, and the basic form.
    pub fn verb(&self) -> Option<(usize, &str, &str)> {
        let mut all = self.pieces.iter().enumerate().rev();
        all.find_map(|(at, piece)| match piece {
            Piece::Word {
                text,
                lemma,
                class: Class::Verb,
                ..
            } => Some((at, text.as_str(), lemma.as_str())),
            _ => None,
        })
    }

    /// Whether its words can also mean just what they say: *ein Auge zudrücken*, *auf dem Schlauch stehen*. The grammar
    /// is the same then. A bare noun hardly ever does: *Pech haben*.
    pub fn can_be_literal(&self) -> bool {
        self.verb().is_some_and(|(at, ..)| {
            let phrases = self.phrases(at);
            let mut things = phrases.iter().filter(|p| p.iter().any(Piece::noun));
            things.any(|phrase| phrase.len() > 1 || phrase[0].preposition())
        })
    }

    /// The pieces without the verb at `verb`, cut into phrases that stay whole in a sentence.
    pub fn phrases(&self, verb: usize) -> Vec<&[Piece]> {
        let mut out = Vec::new();
        for side in [&self.pieces[..verb], &self.pieces[verb + 1..]] {
            let mut start = 0;
            for at in 1..=side.len() {
                let whole = matches!(side[at - 1], Piece::Reflexive | Piece::Open { .. });
                let cut = side.get(at).is_none_or(|piece| {
                    whole
                        || piece.preposition()
                        || !side[at - 1].preposition()
                            && !matches!(piece, Piece::Word { .. } | Piece::Words)
                });
                if cut {
                    out.push(&side[start..at]);
                    start = at;
                }
            }
        }
        out
    }
}

#[derive(Default, Deserialize)]
struct PatternPiece<S> {
    text: Option<S>,
    lemma: Option<S>,
    gap: Option<S>,
    id: Option<S>,
}

#[derive(Deserialize)]
struct PatternRow<S> {
    name: S,
    words: Vec<PatternPiece<S>>,
    #[serde(default)]
    greeting: bool,
}

impl<S: AsRef<str>> PatternPiece<S> {
    /// `noun`: a noun follows, so an article belongs to it.
    fn piece(&self, noun: bool) -> Piece {
        let text = fold(self.text.as_ref().map_or("", AsRef::as_ref));
        let person = text.starts_with("jemand") || text.starts_with("jmd");
        match self.gap.as_ref().map(AsRef::as_ref) {
            Some("reflexive") => return Piece::Reflexive,
            Some("possessive") => return Piece::Possessive,
            Some("words") => return Piece::Words,
            Some(gap) => {
                let case = open_case(gap);
                return Piece::Open { case, person };
            }
            None => {}
        }
        if noun && is_article(&text) {
            let definite = text.starts_with('d');
            return Piece::Article { definite };
        }
        if GAPS.contains(&text.as_str()) {
            let case = open_case("");
            return if text == "..." || text == "…" {
                Piece::Words
            } else {
                Piece::Open { case, person }
            };
        }
        let id = self.id.as_ref().map_or("", AsRef::as_ref);
        let class = id.split('/').nth(1).unwrap_or_default();
        let lemma = self.lemma.as_ref().map(|lemma| fold(lemma.as_ref()));
        Piece::Word {
            lemma: lemma.unwrap_or_else(|| text.clone()),
            text,
            class: analyses::class_of(class),
            inflects: class == "adjective" || class.starts_with("num"),
        }
    }

    /// Whether a text with these words can have it. A gap or an article can be filled by many words.
    fn may_be_in(&self, there: &Vocabulary) -> bool {
        let has = |word: &Option<S>| word.as_ref().is_some_and(|word| there.has(word.as_ref()));
        let open = |text: &str| is_article(text) || GAPS.contains(&text);
        self.gap.is_some()
            || has(&self.lemma)
            || has(&self.text)
            || self
                .text
                .as_ref()
                .is_none_or(|text| open(&fold(text.as_ref())))
    }

    fn has_class(&self, classes: &[&str]) -> bool {
        let id = self.id.as_ref().map_or("", AsRef::as_ref);
        id.split('/')
            .nth(1)
            .is_some_and(|class| classes.contains(&class))
    }
}

impl<S: AsRef<str>> PatternRow<S> {
    fn pattern(self) -> Pattern {
        let noun_after = |at: usize| {
            let mut later = self.words[at + 1..].iter();
            later
                .find(|piece| !piece.has_class(&["adjective", "numeral"]))
                .is_some_and(|piece| piece.has_class(&["noun"]))
        };
        let pieces = self.words.iter().enumerate();
        Pattern {
            name: self.name.as_ref().to_owned(),
            pieces: pieces
                .map(|(at, piece)| piece.piece(noun_after(at)))
                .collect(),
            greeting: self.greeting,
        }
    }
}

#[inline(never)]
fn any_rows(text: &str) -> Result<Rc<[Pattern]>, String> {
    let rows: Vec<PatternRow<String>> = serde_json::from_str(text).map_err(|_| DAMAGED)?;
    Ok(rows.into_iter().map(PatternRow::pattern).collect())
}

/// The next text in quotation marks from `from` on, and where it ends.
#[inline(never)]
fn quoted(text: &str, from: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let sign = |from: usize| {
        let mut rest = bytes.get(from..)?.iter();
        Some(from + rest.position(|&byte| byte == b'"')?)
    };
    let start = sign(from)? + 1;
    let end = sign(start)?;
    Some((text.get(start..end)?, end + 1))
}

/// The rows of a list as the dictionary writes it: no blanks between the signs, and no escaped sign.
/// This costs the guest a third of what a reader for any JSON does. `None`: written in another way.
#[inline(never)]
fn plain_rows(text: &str) -> Option<Vec<PatternRow<&str>>> {
    if !text.starts_with("[{\"") || !text.ends_with("}]") || text.contains('\\') {
        return None;
    }
    let mut rows: Vec<PatternRow<&str>> = Vec::new();
    let mut piece = PatternPiece::default();
    let mut key = "";
    let mut in_words = false;
    let mut at = 0;
    while let Some((found, end)) = quoted(text, at) {
        at = end;
        let after = *text.as_bytes().get(end)?;
        if after == b':' {
            key = found;
            // The sign before the key and its quotation mark: the first key of an expression.
            if !in_words && text.as_bytes()[end - found.len() - 3] == b'{' {
                rows.push(PatternRow {
                    name: "",
                    words: Vec::new(),
                    greeting: false,
                });
            }
            match key {
                "words" => in_words = true,
                "greeting" if !in_words => {
                    rows.last_mut()?.greeting = text[end + 1..].starts_with("true");
                }
                _ => {}
            }
            continue;
        }
        if in_words {
            match key {
                "text" => piece.text = Some(found),
                "lemma" => piece.lemma = Some(found),
                "gap" => piece.gap = Some(found),
                "id" => piece.id = Some(found),
                _ => {}
            }
            if after == b'}' {
                rows.last_mut()?.words.push(std::mem::take(&mut piece));
                in_words = text.as_bytes().get(end + 1) == Some(&b',');
            }
        } else if key == "name" {
            rows.last_mut()?.name = found;
        }
    }
    rows.iter().all(|row| !row.name.is_empty()).then_some(rows)
}

/// Every expression of a list, or only those that a text with the words `there` can have.
#[inline(never)]
fn patterns(text: &str, there: Option<&Vocabulary>) -> Result<Rc<[Pattern]>, String> {
    let Some(rows) = plain_rows(text) else {
        return any_rows(text);
    };
    let can_be = |row: &PatternRow<&str>| {
        there.is_none_or(|there| row.words.iter().all(|piece| piece.may_be_in(there)))
    };
    let rows = rows.into_iter().filter(can_be);
    Ok(rows.map(PatternRow::pattern).collect())
}

/// The words of a text, as one bit for each. Another word can have the same bit, so it only says for sure what is
/// not there.
pub struct Vocabulary([u64; 128]);

impl Default for Vocabulary {
    fn default() -> Self {
        Self([0; 128])
    }
}

impl Vocabulary {
    fn bit(text: &str) -> (usize, u64) {
        let mix = |hash: u32, byte: u8| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        let start = 0x811c_9dc5;
        let hash = if text.is_ascii() {
            let small = text.bytes().map(|byte| byte.to_ascii_lowercase());
            small.fold(start, mix)
        } else {
            fold_letters(text).bytes().fold(start, mix)
        };
        let hash = hash ^ hash >> 15;
        ((hash >> 6) as usize % 128, 1 << (hash % 64))
    }

    pub fn add(&mut self, text: &str) {
        let (at, bit) = Self::bit(text);
        self.0[at] |= bit;
    }

    fn has(&self, text: &str) -> bool {
        let (at, bit) = Self::bit(text);
        self.0[at] & bit != 0
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub schema: String,
    pub schema_version: u32,
    #[serde(default)]
    pub entries: u32,
}

/// How many times longer nearly every value is once it is unpacked, at most.
const UNPACKED: usize = 8;

/// Unpacks a value in one go. With a vector that grows, every step costs as much as the first, and clearing
/// the most room a value can need costs more than unpacking a short one.
#[inline(never)]
pub fn unpack(packed: &[u8], limit: usize) -> Vec<u8> {
    for room in [limit.min(packed.len() * UNPACKED), limit] {
        let mut out = vec![0; room];
        let whole = std::iter::once(packed);
        if let Ok(size) = decompress_slice_iter_to_slice(&mut out, whole, true, false) {
            out.truncate(size);
            return out;
        }
    }
    Vec::new()
}

/// Every field of an entry that can be decoded by itself.
fn readable_part(text: &str) -> Entry {
    let mut fields: Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
    fields.retain(|name, value| {
        let one = Map::from_iter([(name.clone(), value.clone())]);
        serde_json::from_value::<Entry>(Value::Object(one)).is_ok()
    });
    let entry = serde_json::from_value(Value::Object(fields)).unwrap_or_default();
    Entry {
        incomplete: true,
        ..entry
    }
}

/// What a pack has for an item.
pub enum Meant {
    Nothing,
    Item(PackItem),
    Damaged,
}

/// A name that an item had before.
#[derive(Clone, Debug, PartialEq)]
pub struct Older {
    pub name: String,
    /// It leads to several items of today, so what was known under it belongs to none of them alone.
    pub divided: bool,
}

const OLDER: &str = "older/";

type Lines = Rc<[Rc<Line>]>;

/// What `form/` has for a spelling.
pub struct Known {
    pub words: Lines,
    /// The names of people and places that this is the last word of.
    pub names: Vec<Rc<Line>>,
    /// What this is as the first part of a compound, with the number of compounds as the weight.
    pub firsts: Vec<Rc<Line>>,
}

/// The code of a line that is only about the first part of a compound: *Straf-*.
const FIRST: &str = "first";

pub struct Lexicon<'a> {
    source: &'a dyn Source,
    pub packs: &'a Packs,
    values: RefCell<BTreeMap<String, Option<Rc<[u8]>>>>,
    lines: RefCell<BTreeMap<String, Rc<Known>>>,
    entries: RefCell<BTreeMap<String, Option<Rc<Entry>>>>,
    patterns: RefCell<BTreeMap<String, Rc<[Pattern]>>>,
    /// The words of the text that expressions are looked for in.
    there: OnceCell<Vocabulary>,
    used: Cell<usize>,
    worked: Cell<usize>,
    most_work: usize,
}

impl<'a> Lexicon<'a> {
    pub fn new(source: &'a dyn Source, packs: &'a Packs) -> Self {
        Self {
            source,
            packs,
            values: RefCell::default(),
            lines: RefCell::default(),
            entries: RefCell::default(),
            patterns: RefCell::default(),
            there: OnceCell::new(),
            used: Cell::new(0),
            worked: Cell::new(0),
            most_work: MAX_WORK,
        }
    }

    /// For notes of other people: many small questions in one call. The host ends a call that costs too
    /// much, and the app asks again in halves; a refusal of our own would end the whole import.
    pub fn for_notes(self) -> Self {
        Self {
            most_work: usize::MAX,
            ..self
        }
    }

    fn spend(&self) -> Result<(), String> {
        let used = self.used.get() + 1;
        if used > MAX_LOOKUPS {
            return Err(TOO_MUCH.into());
        }
        self.used.set(used);
        Ok(())
    }

    /// Counts a step before it is done.
    pub fn work(&self, cost: usize) -> Result<(), String> {
        let worked = self.worked.get() + cost;
        self.worked.set(worked);
        if worked > self.most_work {
            return Err(TOO_MUCH.into());
        }
        Ok(())
    }

    /// The work counted so far.
    #[cfg(test)]
    pub fn worked(&self) -> usize {
        self.worked.get()
    }

    /// The one place that reads a value.
    fn fetch(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        if key.is_empty() || key.len() > 256 {
            return Ok(None);
        }
        self.spend()?;
        self.source.get(File::Words, key)
    }

    /// A value that several calls ask for, read once.
    fn raw(&self, key: &str) -> Result<Option<Rc<[u8]>>, String> {
        if let Some(value) = self.values.borrow().get(key) {
            return Ok(value.clone());
        }
        let value: Option<Rc<[u8]>> = self.fetch(key)?.map(Rc::from);
        self.values.borrow_mut().insert(key.into(), value.clone());
        Ok(value)
    }

    pub fn keys(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ResourceKeyPage, String> {
        self.spend()?;
        self.source.keys(prefix, after, limit)
    }

    /// Every word this spelling can be, the most usual first. `folded` is already folded.
    pub fn lines(&self, folded: &str) -> Result<Lines, String> {
        Ok(self.known(folded)?.words.clone())
    }

    pub fn known(&self, folded: &str) -> Result<Rc<Known>, String> {
        if let Some(known) = self.lines.borrow().get(folded) {
            return Ok(known.clone());
        }
        let value = self.fetch(&["form/", folded].concat())?.unwrap_or_default();
        if !value.is_empty() {
            self.work(work::LINES * blocks(value.len()))?;
        }
        let text = std::str::from_utf8(&value).map_err(|_| DAMAGED)?;
        // An infinitive with *zu* is one word only when written together: *aufzustehen*, never *zu*.
        let alone = |line: &Line| folded == "zu" && line.forms().iter().any(|form| form.zu);
        let (mut words, mut names, mut firsts) = (Vec::new(), Vec::new(), Vec::new());
        for line in text.split('\n').filter(|line| !line.is_empty()) {
            let line = Line::parse(line).ok_or(DAMAGED)?;
            if line.kind == Class::Name {
                names.push(Rc::new(line));
            } else if line.codes == FIRST {
                firsts.push(Rc::new(line));
            } else if !alone(&line) {
                words.push(Rc::new(line));
            }
        }
        let known = Rc::new(Known {
            words: words.into(),
            names,
            firsts,
        });
        self.lines.borrow_mut().insert(folded.into(), known.clone());
        Ok(known)
    }

    /// The JSON text of a value, unpacked if it is packed. A damaged value is an empty text, which is
    /// found again as one that cannot be decoded.
    fn unpacked(&self, key: &str) -> Result<Option<String>, String> {
        let Some(bytes) = self.fetch(key)? else {
            return Ok(None);
        };
        let bytes = if bytes.first() == Some(&b'x') {
            unpack(&bytes, MAX_UNPACKED)
        } else {
            bytes
        };
        Ok(Some(String::from_utf8(bytes).unwrap_or_default()))
    }

    /// An entry. A field that cannot be decoded is left out and leaves the others: one bad entry
    /// must not take the answer for a whole text with it.
    pub fn entry(&self, id: &str) -> Result<Option<Rc<Entry>>, String> {
        if let Some(entry) = self.entries.borrow().get(id) {
            return Ok(entry.clone());
        }
        self.work(work::ENTRY)?;
        let text = self.unpacked(&["entry/", id].concat())?;
        let entry = text.map(|text| {
            Rc::new(serde_json::from_str(&text).unwrap_or_else(|_| readable_part(&text)))
        });
        self.entries.borrow_mut().insert(id.into(), entry.clone());
        Ok(entry)
    }

    /// Whether there is such a word, without reading what is known about it.
    pub fn has_word(&self, id: &str) -> Result<bool, String> {
        Ok(self.fetch(&["entry/", id].concat())?.is_some())
    }

    /// The verbs that a verb makes with a prefix, which is already folded, or with any.
    pub fn joins(&self, lemma: &str, prefix: Option<&str>) -> Result<Vec<String>, String> {
        let value = self.raw(&["joins/", lemma].concat())?;
        self.work(work::JOINS * blocks(value.as_ref().map_or(0, |value| value.len())))?;
        let text = std::str::from_utf8(value.as_deref().unwrap_or_default());
        let ids = text
            .map_err(|_| DAMAGED)?
            .split('\n')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(with, _)| {
                prefix.is_none_or(|p| *with == p || !with.is_ascii() && fold(with) == p)
            })
            .map(|(_, id)| id.to_owned());
        Ok(ids.collect())
    }

    /// From now on [`Self::patterns`] leaves out what a text with only these words cannot have.
    pub fn expect(&self, there: Vocabulary) {
        self.there.get_or_init(|| there);
    }

    /// The fixed expressions kept under this word, as patterns to find in a text, prepared once in a
    /// call.
    pub fn patterns(&self, word: &str) -> Result<Rc<[Pattern]>, String> {
        if let Some(found) = self.patterns.borrow().get(word) {
            return Ok(found.clone());
        }
        let text = self.unpacked(&["expression/", word].concat())?;
        if let Some(text) = &text {
            self.work(work::EXPRESSIONS * blocks(text.len()))?;
        }
        let there = self.there.get();
        let list = text.map_or_else(|| Ok(Rc::default()), |text| patterns(&text, there))?;
        self.patterns.borrow_mut().insert(word.into(), list.clone());
        Ok(list)
    }

    /// The names that an older name of an item leads to today.
    pub fn names_of(&self, older: &str) -> Result<Vec<String>, String> {
        let text = self.unpacked(&[OLDER, older].concat())?;
        text.map_or_else(
            || Ok(Vec::new()),
            |text| serde_json::from_str(&text).map_err(|_| DAMAGED.into()),
        )
    }

    /// The older names of a word. `lemma` is the start of its name up to the class: names are looked for
    /// only among those of the same basic form.
    #[inline(never)]
    pub fn older(&self, item: &str, lemma: &str) -> Result<Vec<Older>, String> {
        self.work(work::OLDER)?;
        let prefix = [OLDER, lemma].concat();
        if prefix.len() > 256 {
            return Ok(Vec::new());
        }
        let mut older = Vec::new();
        for key in self.keys(&prefix, None, RESOURCE_KEYS_MAX_PAGE_SIZE)?.keys {
            self.work(work::BEFORE)?;
            let name = &key[OLDER.len()..];
            let now = self.names_of(name)?;
            if now.iter().any(|now| now == item) && name != item {
                older.push(Older {
                    name: name.to_owned(),
                    divided: now.len() > 1,
                });
            }
        }
        Ok(older)
    }

    /// What this pack says about an item. A value that cannot be read costs only itself.
    pub fn meant(&self, file: File, item: &str) -> Result<Meant, String> {
        let key = ["item/", item].concat();
        let Some(pack) = self.packs.ready(file).filter(|_| key.len() <= 256) else {
            return Ok(Meant::Nothing);
        };
        self.spend()?;
        let Ok(value) = self.source.get(file, &key) else {
            return Ok(Meant::Damaged);
        };
        let Some(value) = value else {
            return Ok(Meant::Nothing);
        };
        self.work(work::PACK)?;
        let plain = packs::plain(value);
        self.work(work::PACKED * blocks(plain.len()))?;
        Ok(PackItem::read(&plain, pack).map_or(Meant::Damaged, Meant::Item))
    }

    /// Whether the pack says itself, under `older/`, that its own word `old` is only `now` today. A name that
    /// is still a word, or that a second word claims, is no older name.
    pub fn was_renamed(&self, file: File, old: &str, now: &str) -> Result<bool, String> {
        self.work(work::OLDER)?;
        let [live, leads] = ["item/", OLDER].map(|kind| [kind, old].concat());
        if live.len().max(leads.len()) > 256 {
            return Ok(false);
        }
        self.spend()?;
        self.spend()?;
        let found = |key: &str| self.source.get(file, key).ok().flatten();
        let names = found(&leads).map(packs::plain);
        let names = names.and_then(|names| serde_json::from_slice::<Vec<String>>(&names).ok());
        Ok(names.is_some_and(|names| names == [now]) && found(&live).is_none())
    }

    pub fn metadata(&self) -> Result<Metadata, String> {
        let bytes = self
            .fetch("metadata")?
            .ok_or("The dictionary has no metadata")?;
        let metadata: Metadata =
            serde_json::from_slice(&bytes).map_err(|_| "The dictionary has no metadata")?;
        if metadata.schema != SCHEMA || metadata.schema_version != 1 {
            return Err("The dictionary does not fit this package".into());
        }
        Ok(metadata)
    }
}
