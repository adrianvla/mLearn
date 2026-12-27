//! Dictionary packs: what the words mean in another language, as `dictionary-packs/FORMAT.md` says.
//! Which packs there are is found out once, when the guest starts: later a missing file and a used-up
//! budget would look the same.
use crate::{
    lexicon::{Source, unpack},
    texts::Texts,
};
use mlearn_language_sdk::serde_json::{self, Value};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "org.mlearn.dictionary-pack";
const SCHEMA_VERSION: u64 = 1;
/// The longest value a pack may hold once it is unpacked.
const MAX_VALUE: usize = 16 * 1024;
const MAX_MEANINGS: usize = 24;
const MAX_OLDER: usize = 16;
/// In bytes, for a text that becomes part of a name: the core takes names of 512.
const MAX_TEXT: usize = 200;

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
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub name: String,
    language: String,
    pub meaning_language: String,
    pub meaning_language_name: String,
    pub attribution: String,
    pub sources: Vec<PackSource>,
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
            Ok(pack)
                if is_id(&pack.id)
                    && is_tag(&pack.meaning_language)
                    && pack.language.split('-').next() == Some("de") =>
            {
                Self::Ready(pack)
            }
            _ => Self::Damaged,
        }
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

/// Whether the app can show it, and a name can hold it.
fn is_text(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= MAX_TEXT && !text.contains(char::is_control)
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
                        texts.retain(|_, text: &mut String| !text.trim().is_empty());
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
            && self.texts.iter().all(|text| !text.text.trim().is_empty())
            && older
                .iter()
                .all(|names| names.len() <= MAX_OLDER && names.iter().all(|name| is_old_name(name)))
    }
}

impl PackItem {
    /// `None`: the value is damaged. A name decides about the history of a learner, so an item with a
    /// wrong one, or with one name for two meanings, is not used in part.
    pub fn read(plain: &[u8]) -> Option<Self> {
        let item: Self = serde_json::from_slice(plain).ok()?;
        let fits = (1..=MAX_MEANINGS).contains(&item.meanings.len());
        let names: BTreeSet<_> = item
            .meanings
            .iter()
            .filter_map(PackMeaning::named)
            .collect();
        let own = names.len() == item.meanings.len();
        let mut friends = item.false_friends.iter();
        let friends = friends.all(|one| is_text(&one.word) && !one.means.trim().is_empty());
        let word = item.word.as_ref().is_none_or(|word| {
            let mut facts = word.facts.iter();
            is_text(&word.title) && facts.all(|fact| !fact.label.trim().is_empty())
        });
        let older = item.was.len() <= MAX_OLDER && item.was.iter().all(|name| is_text(name));
        let meanings = own && item.meanings.iter().all(PackMeaning::sound);
        let sound = fits && meanings && friends && word && older;
        sound.then_some(item)
    }
}
