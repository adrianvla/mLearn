//! Dictionary packs: what the words mean in another language, as `dictionary-packs/FORMAT.md` says.
//! Which packs there are is found out once, when the guest starts: later a missing file and a used-up
//! budget would look the same.
use crate::{
    lexicon::{Source, unpack},
    texts::Texts,
};
use mlearn_language_sdk::serde_json::{self, Value};
use serde::{Deserialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "org.mlearn.dictionary-pack";
const SCHEMA_VERSION: u64 = 1;
/// The package whose names a pack must use.
const PACKAGE: &str = "org.mlearn.german";
/// The one pack that may give the names from before there were packs. Which name leads where is in `names/`,
/// too long a list for the guest; `check.py` compares each one with it.
const BEFORE_PACKS: &str = "org.mlearn.de-en";
/// The longest value a pack may hold once it is unpacked.
const MAX_VALUE: usize = 16 * 1024;
const MAX_MEANINGS: usize = 24;
const MAX_OLDER: usize = 16;
/// Every meaning and each of its older names, times the word and each of its older names. An item with more
/// may need more work than one call has.
const MAX_NAMES: usize = 128;

/// How long the texts of a pack may be, in bytes, as `FORMAT.md` says.
mod most {
    pub const NAME: usize = 800;
    pub const LANGUAGE: usize = 240;
    pub const ATTRIBUTION: usize = 2000;
    pub const LABEL_TEXT: usize = 1200;
    pub const TEXT: usize = 800;
    pub const ARTICLE: usize = 64;
    pub const NOTE: usize = 1200;
    pub const CODE: usize = 400;
    /// These two become part of a name, and the core takes names of 512. That of a false friend also has the German
    /// word and the pack.
    pub const FRIEND: usize = 100;
    pub const TITLE: usize = 400;
    pub const FACT_LABEL: usize = 240;
    /// The name of an item, which stands behind `item/` in a key of 256.
    pub const ITEM: usize = 251;
}

/// The files this package reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum File {
    Words,
    /// The pack the learner chose.
    First,
    /// A second one, for words the first does not have.
    Second,
    School,
}

impl File {
    pub const PACKS: [Self; 3] = [Self::First, Self::Second, Self::School];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Words => "lexicon.sqlite",
            Self::First => "meanings.sqlite",
            Self::Second => "meanings-2.sqlite",
            Self::School => "school.sqlite",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PackSource {
    pub id: String,
    pub name: String,
    pub license: String,
}

#[derive(Debug, Deserialize)]
struct Words {
    package: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub name: String,
    language: String,
    pub meaning_language: String,
    pub meaning_language_name: String,
    pub attribution: String,
    pub sources: Vec<PackSource>,
    words: Words,
    /// Its texts could not be read, so labels are in English.
    #[serde(skip)]
    pub without_texts: bool,
}

#[derive(Debug)]
pub enum State {
    Missing,
    Ready(Pack),
    Damaged,
    /// Written for a later reader than this one.
    TooNew,
    /// Made for the words of another package, whose names mean something else.
    OtherWords,
}

impl State {
    fn read(metadata: &[u8]) -> Self {
        let Ok(all) = serde_json::from_slice::<Value>(metadata) else {
            return Self::Damaged;
        };
        if all["schema"] != SCHEMA {
            return Self::Damaged;
        }
        match all["schemaVersion"].as_u64() {
            Some(SCHEMA_VERSION) => {}
            Some(later) if later > SCHEMA_VERSION => return Self::TooNew,
            _ => return Self::Damaged,
        }
        match serde_json::from_value::<Pack>(all) {
            Ok(pack) if !pack.sound() => Self::Damaged,
            Ok(pack) if pack.words.package != PACKAGE => Self::OtherWords,
            Ok(pack) => Self::Ready(pack),
            Err(_) => Self::Damaged,
        }
    }
}

impl Pack {
    fn sound(&self) -> bool {
        is_id(&self.id)
            && is_tag(&self.meaning_language)
            && self.language.split('-').next() == Some("de")
            && is_text(&self.name, most::NAME)
            && is_text(&self.meaning_language_name, most::LANGUAGE)
            && is_text(&self.attribution, most::ATTRIBUTION)
    }

    /// Whether this pack can know that a meaning was called this.
    pub fn knows(&self, older: &str) -> bool {
        !older.starts_with('=') || self.id == BEFORE_PACKS
    }
}

fn is_id(id: &str) -> bool {
    let sign = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-');
    (3..=64).contains(&id.len()) && id.bytes().all(sign)
}

fn is_tag(language: &str) -> bool {
    let sign = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    (2..=35).contains(&language.len()) && language.bytes().all(sign)
}

/// Whether the app can show it.
fn is_text(text: &str, most: usize) -> bool {
    text.len() <= most && !text.trim().is_empty() && !text.contains(char::is_control)
}

/// Whether a name can hold it too. There these signs become three each.
fn is_word(text: &str, most: usize) -> bool {
    let signs = |b: &u8| matches!(b, b'%' | b'/' | b'>' | b'#');
    let escaped = text.len() + 2 * text.as_bytes().iter().filter(|b| signs(b)).count();
    escaped <= most && is_text(text, most)
}

/// The packs that were there at the start, and the texts in the language of the first of them.
#[derive(Debug)]
pub struct Packs {
    states: [State; 3],
    pub texts: Texts,
}

impl Packs {
    pub fn open(source: &dyn Source) -> Self {
        let mut states = File::PACKS.map(|file| match source.get(file, "metadata") {
            Err(_) => State::Missing,
            Ok(None) => State::Damaged,
            Ok(Some(metadata)) => State::read(&metadata),
        });
        let mut texts = BTreeMap::new();
        for (file, state) in [File::First, File::Second].into_iter().zip(&mut states) {
            let State::Ready(pack) = state else { continue };
            match source.get(file, "texts") {
                Ok(None) => {}
                Ok(Some(value)) => match serde_json::from_slice(&plain(value)) {
                    Ok(known) => {
                        texts = known;
                        texts.retain(|_, text: &mut String| is_text(text, most::LABEL_TEXT));
                    }
                    Err(_) => pack.without_texts = true,
                },
                Err(_) => pack.without_texts = true,
            }
            break;
        }
        Self {
            states,
            texts: Texts::new(texts),
        }
    }

    pub fn state(&self, file: File) -> &State {
        let at = File::PACKS.iter().position(|pack| *pack == file);
        at.map_or(&State::Missing, |at| &self.states[at])
    }

    pub fn ready(&self, file: File) -> Option<&Pack> {
        match self.state(file) {
            State::Ready(pack) => Some(pack),
            _ => None,
        }
    }

    pub fn all_ready(&self) -> impl Iterator<Item = &Pack> {
        File::PACKS.into_iter().filter_map(|file| self.ready(file))
    }
}

/// A value as plain JSON. One that is damaged or too long is empty, which is no JSON either.
pub fn plain(value: Vec<u8>) -> Vec<u8> {
    if value.first() == Some(&b'x') {
        unpack(&value, MAX_VALUE)
    } else if value.len() > MAX_VALUE {
        Vec::new()
    } else {
        value
    }
}

/// What a pack says about an item.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PackItem {
    pub meanings: Vec<PackMeaning>,
    pub false_friends: Vec<FalseFriend>,
    pub word: Option<OwnWord>,
    pub was: Vec<String>,
    /// Something of it could not be read and was left out.
    #[serde(skip)]
    pub incomplete: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PackMeaning {
    anchor: Option<String>,
    name: Option<String>,
    pub texts: Vec<PackText>,
    pub source: String,
    pub labels: Vec<String>,
    pub regions: Vec<String>,
    pub asks: Vec<String>,
    pub notes: Vec<String>,
    pub was: Vec<String>,
    pub split_from: Vec<String>,
}

/// The name of a meaning: a place all packs share, or a name of this pack alone.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Named<'a> {
    Anchor(&'a str),
    Own(&'a str),
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PackText {
    pub text: String,
    pub article: Option<String>,
    pub gender: Option<String>,
}

impl PackText {
    /// *les*, *vacances (f pl)*
    pub fn plural(&self) -> bool {
        let mut gender = self.gender.iter().flat_map(|gender| gender.split(' '));
        gender.any(|part| part == "pl")
    }
}

#[derive(Debug, Deserialize)]
pub struct FalseFriend {
    pub word: String,
    pub means: String,
}

#[derive(Debug, Deserialize)]
pub struct OwnWord {
    pub title: String,
    #[serde(default)]
    pub facts: Vec<OwnFact>,
}

#[derive(Debug, Deserialize)]
pub struct OwnFact {
    pub label: String,
    pub value: String,
}

fn is_name(name: &str) -> bool {
    let sign = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (1..=32).contains(&name.len()) && name.bytes().all(sign)
}

fn is_old_name(name: &str) -> bool {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    is_name(name)
        || name
            .strip_prefix('=')
            .is_some_and(|hash| hash.len() == 12 && hash.bytes().all(hex))
}

impl PackMeaning {
    pub fn named(&self) -> Option<Named<'_>> {
        match (&self.anchor, &self.name) {
            (Some(anchor), None) if is_name(anchor) => Some(Named::Anchor(anchor)),
            (None, Some(name)) if is_name(name) => Some(Named::Own(name)),
            _ => None,
        }
    }

    fn sound(&self) -> bool {
        let older = [&self.was, &self.split_from];
        self.named().is_some()
            && !self.texts.is_empty()
            && self
                .texts
                .iter()
                .all(|text| is_text(&text.text, most::TEXT))
            && older
                .iter()
                .all(|names| names.len() <= MAX_OLDER && names.iter().all(|name| is_old_name(name)))
    }

    /// Leaves out what cannot be shown and is not needed to understand the meaning.
    fn tidy(&mut self) -> bool {
        let mut all = true;
        for (codes, most) in [
            (&mut self.labels, most::CODE),
            (&mut self.regions, most::CODE),
            (&mut self.asks, most::CODE),
            (&mut self.notes, most::NOTE),
        ] {
            all &= only(codes, |text| is_text(text, most));
        }
        for text in &mut self.texts {
            for part in [&mut text.article, &mut text.gender] {
                let bad = |part: &mut String| !is_text(part, most::ARTICLE);
                all &= part.take_if(bad).is_none();
            }
        }
        all
    }
}

/// Keeps what fits, and says whether all of it did.
fn only<T>(all: &mut Vec<T>, fits: impl Fn(&T) -> bool) -> bool {
    let count = all.len();
    all.retain(fits);
    all.len() == count
}

/// Takes out of a list what has another shape than `T`.
fn only_shaped<T: DeserializeOwned>(all: &mut Value, field: &str) {
    let Some(fields) = all.as_object_mut() else {
        return;
    };
    match fields.get_mut(field) {
        Some(Value::Array(list)) => list.retain(|one| T::deserialize(one).is_ok()),
        Some(_) => drop(fields.remove(field)),
        None => {}
    }
}

impl PackItem {
    /// The item without the optional fields that have a wrong shape.
    #[inline(never)]
    fn readable_part(plain: &[u8]) -> Option<Self> {
        let mut all: Value = serde_json::from_slice(plain).ok()?;
        only_shaped::<FalseFriend>(&mut all, "falseFriends");
        if let Some(word) = all.get_mut("word") {
            only_shaped::<OwnFact>(word, "facts");
            if OwnWord::deserialize(&*word).is_err() {
                *word = Value::Null;
            }
        }
        for meaning in all.get_mut("meanings")?.as_array_mut()? {
            for field in ["labels", "regions", "asks", "notes"] {
                only_shaped::<String>(meaning, field);
            }
            for text in meaning.get_mut("texts")?.as_array_mut()? {
                for part in ["article", "gender"] {
                    if text.get(part).is_some_and(|part| !part.is_string()) {
                        text[part] = Value::Null;
                    }
                }
            }
        }
        let item: Self = serde_json::from_value(all).ok()?;
        Some(Self {
            incomplete: true,
            ..item
        })
    }

    /// `None`: the value is damaged. A name decides about the history of a learner, so an item with a
    /// wrong one, or with one name for two meanings, is not used in part. What only helps, such as a false
    /// friend or a label, is left out alone, and so is a meaning whose source nobody can name.
    pub fn read(plain: &[u8], pack: &Pack) -> Option<Self> {
        let item = serde_json::from_slice(plain).ok();
        let mut item: Self = item.or_else(|| Self::readable_part(plain))?;
        let fits = (1..=MAX_MEANINGS).contains(&item.meanings.len());
        let names: BTreeSet<_> = item
            .meanings
            .iter()
            .filter_map(PackMeaning::named)
            .collect();
        let own = names.len() == item.meanings.len();
        let older = item.meanings.iter();
        let older: usize = older.map(|one| one.was.len() + one.split_from.len()).sum();
        let few = (1 + item.was.len()) * (item.meanings.len() + older) <= MAX_NAMES;
        let meanings = own && item.meanings.iter().all(PackMeaning::sound);
        if !fits || !meanings || !few || item.was.len() > MAX_OLDER {
            return None;
        }
        item.incomplete |= !item.tidy(pack);
        (!item.meanings.is_empty()).then_some(item)
    }

    fn tidy(&mut self, pack: &Pack) -> bool {
        let named = |one: &PackMeaning| pack.sources.iter().any(|source| source.id == one.source);
        let mut all = only(&mut self.meanings, named);
        all &= only(&mut self.false_friends, |one| {
            is_word(&one.word, most::FRIEND) && is_text(&one.means, most::TEXT)
        });
        all &= only(&mut self.was, |name| is_text(name, most::ITEM));
        all &= self
            .word
            .take_if(|word| !is_word(&word.title, most::TITLE))
            .is_none();
        if let Some(word) = &mut self.word {
            all &= only(&mut word.facts, |fact| {
                is_text(&fact.label, most::FACT_LABEL) && is_text(&fact.value, most::TEXT)
            });
        }
        for meaning in &mut self.meanings {
            all &= meaning.tidy();
        }
        all
    }
}
