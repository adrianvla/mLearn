//! Every read of the dictionary goes through [`Lexicon`]: each key once per call, within a budget.
use crate::{
    analyses::{self, Class, Form},
    links,
};
use miniz_oxide::inflate::decompress_slice_iter_to_slice;
use mlearn_core::history::Dot;
use mlearn_language_sdk::{
    ResourceKeyPage,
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
/// What the steps cost, in thousands of fuel. Fitted in the host to ordinary and to very hard texts, so
/// that the sum is never below the fuel of a call; what happens between the steps is counted with them.
pub mod work {
    /// A word, a number or a mark.
    pub const TOKEN: usize = 10;
    pub const ENTRY: usize = 410;
    /// A word that is cut in two, such as *gibt's*.
    pub const GLUED: usize = 60;
    /// A form that a word of the text can be.
    pub const FORM: usize = 2;
    // For each block of bytes.
    pub const FIND: usize = 33;
    pub const LINES: usize = 45;
    pub const EXPRESSIONS: usize = 5;
    pub const JOINS: usize = 17;
    /// For 64 comparisons of an expression with a word.
    pub const MATCH: usize = 58;
}

/// Something of this length in blocks of 256, at least one.
pub fn blocks(length: usize) -> usize {
    1 + length / 256
}
pub const TOO_MUCH: &str = "Too much text at once";
/// The longest value the host hands over, and more than any entry has once it is unpacked.
const MAX_UNPACKED: usize = 64 * 1024;
const SCHEMA: &str = "org.mlearn.german.lexicon";

/// Where the dictionary comes from: the host, or a fixture in tests.
pub trait Source {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;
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
    pub forms: Vec<Form>,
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
            forms: Vec::new(),
            ends: (lemma, class),
            folded: OnceCell::new(),
            names: OnceCell::new(),
        };
        line.kind = analyses::class_of(line.class());
        line.forms = analyses::forms(&line);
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
        let item = links::word_dot(&self.id)?;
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
pub struct Sense {
    pub glosses: Vec<String>,
    pub tags: Vec<String>,
    pub region: Vec<String>,
    pub source: String,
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Resembles {
    pub word: String,
    pub means: String,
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
    pub senses: Vec<Sense>,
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
    pub resembles: Option<Resembles>,
    /// How usual the word is in all its forms.
    pub weight: u32,
    /// The words of a contraction, in every way it can be read.
    pub contracts: Vec<Vec<Contracted>>,
    /// Something in the dictionary could not be decoded.
    #[serde(skip)]
    pub incomplete: bool,
}

/// A fixed expression with its meanings. DEFAULT: the contract does not fix its fields; the
/// dictionary writes `name`, `words` and `senses`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Expression {
    pub name: String,
    pub senses: Vec<Sense>,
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

/// No article is longer either.
const LONGEST_GAP: usize = "irgendwie".len();

pub fn is_article(folded: &str) -> bool {
    ARTICLES.contains(&folded)
}

/// What a text must have for an expression, without its meanings: a text is compared with many
/// expressions, and hardly any of them is there.
#[derive(Debug)]
pub struct Pattern {
    pub name: String,
    /// The folded words that must stand in the clause; *sich* stands for every reflexive pronoun.
    pub wanted: Vec<String>,
    pub article: bool,
    /// Something may stand between the words.
    pub gap: bool,
}

#[derive(Default, Deserialize)]
struct PatternPiece<S> {
    text: Option<S>,
    lemma: Option<S>,
    gap: Option<S>,
}

#[derive(Deserialize)]
struct PatternRow<S> {
    name: S,
    words: Vec<PatternPiece<S>>,
}

impl<S: AsRef<str>> PatternRow<S> {
    fn pattern(self) -> Pattern {
        let mut wanted = Vec::with_capacity(self.words.len());
        let mut article = false;
        let mut gap = false;
        for piece in &self.words {
            let text = piece.text.as_ref().map_or("", AsRef::as_ref);
            match piece.gap.as_ref().map(AsRef::as_ref) {
                Some("reflexive") => wanted.push("sich".to_owned()),
                Some(_) => gap = true,
                None => {
                    let short = (text.len() <= LONGEST_GAP).then(|| fold(text));
                    let short = short.as_deref().unwrap_or_default();
                    if is_article(short) {
                        article = true;
                    } else if GAPS.contains(&short) {
                        gap = true;
                    } else {
                        wanted.push(fold(piece.lemma.as_ref().map_or(text, AsRef::as_ref)));
                    }
                }
            }
        }
        Pattern {
            name: self.name.as_ref().to_owned(),
            wanted,
            article,
            gap,
        }
    }
}

#[inline(never)]
fn any_rows(text: &str) -> Rc<[Pattern]> {
    let rows: Vec<PatternRow<String>> = serde_json::from_str(text).unwrap_or_default();
    rows.into_iter().map(PatternRow::pattern).collect()
}

/// The next text in quotation marks from `from` on, and where it ends.
#[inline(never)]
fn quoted(text: &str, from: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut start = from;
    while *bytes.get(start)? != b'"' {
        start += 1;
    }
    start += 1;
    let mut end = start;
    while *bytes.get(end)? != b'"' {
        end += 1;
    }
    Some((text.get(start..end)?, end + 1))
}

/// The rows of a list as the dictionary writes it: no blanks between the signs, and no escaped sign.
/// This costs the guest a third of what a reader for any JSON does. `None`: written in another way.
#[inline(never)]
fn plain_rows(text: &str) -> Option<Vec<PatternRow<&str>>> {
    if !text.starts_with("[{\"") || text.contains('\\') {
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
            in_words |= key == "words";
            continue;
        }
        if in_words {
            match key {
                "text" => piece.text = Some(found),
                "lemma" => piece.lemma = Some(found),
                "gap" => piece.gap = Some(found),
                _ => {}
            }
            if after == b'}' {
                rows.last_mut()?.words.push(std::mem::take(&mut piece));
                in_words = text.as_bytes().get(end + 1) == Some(&b',');
            }
        } else if key == "name" {
            let words = Vec::new();
            rows.push(PatternRow { name: found, words });
        }
    }
    Some(rows)
}

/// A list that cannot be decoded names no expression; the words of the text stay.
#[inline(never)]
fn patterns(text: &str) -> Rc<[Pattern]> {
    match plain_rows(text) {
        Some(rows) => rows.into_iter().map(PatternRow::pattern).collect(),
        None => any_rows(text),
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

/// Unpacks a value in one go. With a vector that grows, every step costs as much as the first.
#[inline(never)]
fn unpack(packed: &[u8]) -> Vec<u8> {
    let mut out = vec![0; MAX_UNPACKED];
    let whole = std::iter::once(packed);
    let size = decompress_slice_iter_to_slice(&mut out, whole, true, false).unwrap_or(0);
    out.truncate(size);
    out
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

pub struct Lexicon<'a> {
    source: &'a dyn Source,
    values: RefCell<BTreeMap<String, Option<Rc<[u8]>>>>,
    lines: RefCell<BTreeMap<String, Rc<[Rc<Line>]>>>,
    entries: RefCell<BTreeMap<String, Option<Rc<Entry>>>>,
    patterns: RefCell<BTreeMap<String, Rc<[Pattern]>>>,
    used: Cell<usize>,
    worked: Cell<usize>,
}

impl<'a> Lexicon<'a> {
    pub fn new(source: &'a dyn Source) -> Self {
        Self {
            source,
            values: RefCell::default(),
            lines: RefCell::default(),
            entries: RefCell::default(),
            patterns: RefCell::default(),
            used: Cell::new(0),
            worked: Cell::new(0),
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
        if worked > MAX_WORK {
            return Err(TOO_MUCH.into());
        }
        Ok(())
    }

    /// The one place that reads a value.
    fn fetch(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        if key.is_empty() || key.len() > 256 {
            return Ok(None);
        }
        self.spend()?;
        self.source.get(key)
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
    pub fn lines(&self, folded: &str) -> Result<Rc<[Rc<Line>]>, String> {
        if let Some(lines) = self.lines.borrow().get(folded) {
            return Ok(lines.clone());
        }
        let value = self.fetch(&["form/", folded].concat())?.unwrap_or_default();
        if !value.is_empty() {
            self.work(work::LINES * blocks(value.len()))?;
        }
        let text = std::str::from_utf8(&value).unwrap_or_default();
        // An infinitive with *zu* is one word only when written together: *aufzustehen*, never *zu*.
        let alone = |line: &Line| folded == "zu" && line.forms.iter().any(|form| form.zu);
        let lines: Rc<[Rc<Line>]> = text
            .split('\n')
            .filter(|line| !line.is_empty())
            .filter_map(Line::parse)
            .filter(|line| !alone(line))
            .map(Rc::new)
            .collect();
        self.lines.borrow_mut().insert(folded.into(), lines.clone());
        Ok(lines)
    }

    /// The JSON text of a value, unpacked if it is packed. A damaged value is an empty text, which is
    /// found again as one that cannot be decoded.
    fn unpacked(&self, key: &str) -> Result<Option<String>, String> {
        let Some(bytes) = self.fetch(key)? else {
            return Ok(None);
        };
        let bytes = if bytes.first() == Some(&b'x') {
            unpack(&bytes)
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

    /// The verbs that a verb makes with a prefix, which is already folded, or with any.
    pub fn joins(&self, lemma: &str, prefix: Option<&str>) -> Result<Vec<String>, String> {
        let value = self.raw(&["joins/", lemma].concat())?;
        self.work(work::JOINS * blocks(value.as_ref().map_or(0, |value| value.len())))?;
        let text = value.as_deref().map(std::str::from_utf8);
        let ids = text
            .and_then(Result::ok)
            .into_iter()
            .flat_map(|text| text.split('\n'))
            .filter_map(|line| line.split_once('\t'))
            .filter(|(with, _)| {
                prefix.is_none_or(|p| *with == p || !with.is_ascii() && fold(with) == p)
            })
            .map(|(_, id)| id.to_owned());
        Ok(ids.collect())
    }

    /// The fixed expressions kept under this word, with their meanings.
    pub fn expressions(&self, word: &str) -> Result<Vec<Expression>, String> {
        let text = self.unpacked(&["expression/", word].concat())?;
        let list = text.map(|text| serde_json::from_str(&text));
        Ok(list.and_then(Result::ok).unwrap_or_default())
    }

    /// The same expressions as patterns to find in a text, prepared once in a call.
    pub fn patterns(&self, word: &str) -> Result<Rc<[Pattern]>, String> {
        if let Some(found) = self.patterns.borrow().get(word) {
            return Ok(found.clone());
        }
        let text = self.unpacked(&["expression/", word].concat())?;
        if let Some(text) = &text {
            self.work(work::EXPRESSIONS * blocks(text.len()))?;
        }
        let list = text.map_or_else(Rc::default, |text| patterns(&text));
        self.patterns.borrow_mut().insert(word.into(), list.clone());
        Ok(list)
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
