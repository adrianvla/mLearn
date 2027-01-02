//! Dictionary packs: what the words mean in another language, as `dictionary-packs/FORMAT.md` says.
//! Which packs there are is found out once, when the guest starts: later a missing file and a used-up
//! budget would look the same.
use miniz_oxide::inflate::decompress_slice_iter_to_slice;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "org.mlearn.dictionary-pack";
const SCHEMA_VERSION: u64 = 2;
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
    pub const LEADING_WORDS: usize = 32;
    pub const LEADING_WORD: usize = 32;
    pub const LABEL_TEXT: usize = 1200;
    pub const TEXT: usize = 800;
    pub const ARTICLE: usize = 64;
    pub const NOTE: usize = 1200;
    pub const WRITER: usize = 240;
    pub const CODE: usize = 400;
    /// These two become part of a name, and the core takes names of 512. That of a false friend also has the German
    /// word and the pack.
    pub const FRIEND: usize = 100;
    pub const TITLE: usize = 400;
    pub const FACT_LABEL: usize = 240;
    /// The name of an item, which stands behind `item/` in a key of 256.
    pub const ITEM: usize = 251;
}

/// The places for packs that a package has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    /// The pack the learner chose.
    First,
    /// A second one, for words the first does not have.
    Second,
    School,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::First, Self::Second, Self::School];

    pub const fn name(self) -> &'static str {
        match self {
            Self::First => "meanings.sqlite",
            Self::Second => "meanings-2.sqlite",
            Self::School => "school.sqlite",
        }
    }
}

/// Where the packs come from: the host, or a fixture in tests.
pub trait PackFiles {
    fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String>;
}

/// The package that reads the packs. They must use its names and be about its language.
#[derive(Clone, Copy, Debug)]
pub struct Reader {
    pub package: &'static str,
    pub language: &'static str,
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
    /// Words that can lead a meaning and say nothing, such as articles.
    #[serde(default)]
    leading_words: Vec<String>,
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
    fn read(metadata: &[u8], reader: Reader) -> Self {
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
            Ok(pack) if !pack.sound(reader.language) => Self::Damaged,
            Ok(pack) if pack.words.package != reader.package => Self::OtherWords,
            Ok(pack) => Self::Ready(pack),
            Err(_) => Self::Damaged,
        }
    }
}

impl Pack {
    fn sound(&self, language: &str) -> bool {
        is_id(&self.id)
            && is_tag(&self.meaning_language)
            && self.language.split('-').next() == Some(language)
            && is_text(&self.name, most::NAME)
            && is_text(&self.meaning_language_name, most::LANGUAGE)
            && is_text(&self.attribution, most::ATTRIBUTION)
            && self.leading_words.len() <= most::LEADING_WORDS
            && self
                .leading_words
                .iter()
                .all(|word| is_text(word, most::LEADING_WORD))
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
    /// What the first of them calls cases, regions and the like, by the name of each text.
    pub texts: BTreeMap<String, String>,
}

impl Packs {
    pub fn open(files: &dyn PackFiles, reader: Reader) -> Self {
        let mut states = Slot::ALL.map(|slot| match files.pack_value(slot, "metadata") {
            Err(_) => State::Missing,
            Ok(None) => State::Damaged,
            Ok(Some(metadata)) => State::read(&metadata, reader),
        });
        let mut texts = BTreeMap::new();
        for (slot, state) in [Slot::First, Slot::Second].into_iter().zip(&mut states) {
            let State::Ready(pack) = state else { continue };
            match files.pack_value(slot, "texts") {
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
        Self { states, texts }
    }

    #[must_use]
    pub fn state(&self, slot: Slot) -> &State {
        let at = Slot::ALL.iter().position(|one| *one == slot);
        at.map_or(&State::Missing, |at| &self.states[at])
    }

    #[must_use]
    pub fn ready(&self, slot: Slot) -> Option<&Pack> {
        match self.state(slot) {
            State::Ready(pack) => Some(pack),
            _ => None,
        }
    }

    /// The words that say nothing at the start of a meaning in any of these packs. Nobody knows which
    /// language a note is in.
    #[must_use]
    pub fn leading_words(&self) -> Vec<&str> {
        let packs = self.all_ready();
        packs
            .flat_map(|pack| pack.leading_words.iter().map(String::as_str))
            .collect()
    }

    pub fn all_ready(&self) -> impl Iterator<Item = &Pack> {
        Slot::ALL.into_iter().filter_map(|slot| self.ready(slot))
    }
}

/// How many times longer nearly every value is once it is unpacked, at most.
const UNPACKED: usize = 8;

/// Unpacks a value in one go. With a vector that grows, every step costs as much as the first, and clearing
/// the most room a value can need costs more than unpacking a short one.
#[inline(never)]
#[must_use]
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
    /// The place in the language package that means the same.
    pub anchor: Option<String>,
    name: Option<String>,
    pub texts: Vec<PackText>,
    pub source: String,
    pub labels: Vec<String>,
    pub regions: Vec<String>,
    pub asks: Vec<String>,
    pub examples: Vec<PackExample>,
    pub notes: Vec<String>,
    pub was: Vec<String>,
    pub split_from: Vec<String>,
}

/// A sentence in which the word has this meaning.
#[derive(Clone, Debug, Deserialize)]
pub struct PackExample {
    pub text: String,
    pub word: Vec<(u32, u32)>,
    pub means: Option<String>,
    pub by: Option<String>,
}

impl From<&PackExample> for mlearn_core::Example {
    fn from(example: &PackExample) -> Self {
        Self {
            text: example.text.clone(),
            word: example.word.clone(),
            means: example.means.clone(),
            by: example.by.clone(),
        }
    }
}

impl PackExample {
    /// Whether it can be shown, with its word where it says.
    fn sound(&self) -> bool {
        let short =
            |text: &Option<String>, most| text.as_ref().is_none_or(|text| is_text(text, most));
        let mut end = 0;
        let in_order = self.word.iter().all(|&(from, to)| {
            let (from, to) = (from as usize, to as usize);
            let fits = end <= from && from < to && self.text.get(from..to).is_some();
            end = to;
            fits
        });
        is_text(&self.text, most::TEXT)
            && in_order
            && !self.word.is_empty()
            && short(&self.means, most::TEXT)
            && short(&self.by, most::WRITER)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PackText {
    pub text: String,
    pub article: Option<String>,
    pub gender: Option<String>,
}

impl PackText {
    /// With its article and gender: *la table*, *l'école (f)*.
    #[must_use]
    pub fn said(&self) -> String {
        let mut out = String::new();
        if let Some(article) = &self.article {
            out.push_str(article);
            if !article.ends_with(['\'', '’']) {
                out.push(' ');
            }
        }
        out.push_str(&self.text);
        if let Some(gender) = &self.gender {
            out.push_str(&format!(" ({gender})"));
        }
        out
    }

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

impl PackMeaning {
    /// What its pack calls it. Without a name of its own that is the text of its anchor.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        let name = self.name.as_ref().or(self.anchor.as_ref());
        name.map(String::as_str).filter(|name| is_name(name))
    }

    fn sound(&self) -> bool {
        let older = [&self.was, &self.split_from];
        self.name().is_some()
            && self.anchor.as_ref().is_none_or(|anchor| is_name(anchor))
            && !self.texts.is_empty()
            && self
                .texts
                .iter()
                .all(|text| is_text(&text.text, most::TEXT))
            && older
                .iter()
                .all(|names| names.len() <= MAX_OLDER && names.iter().all(|name| is_name(name)))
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
        all &= only(&mut self.examples, PackExample::sound);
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
            only_shaped::<PackExample>(meaning, "examples");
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
        let names: BTreeSet<_> = item.meanings.iter().filter_map(PackMeaning::name).collect();
        let anchored = item.meanings.iter().filter_map(|one| one.anchor.as_ref());
        let places: BTreeSet<_> = anchored.clone().collect();
        let own = names.len() == item.meanings.len() && places.len() == anchored.count();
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

/// The last part of the name of a link about a meaning, `org.example.de-fr~serrure`, or of the place
/// that an anchor names, `~k7q2mx`. None has a sign that must be escaped.
pub type Key = String;

/// The name a meaning has in its pack, what it is the same as, and the names it had.
#[derive(Clone, Debug)]
pub struct MeaningName {
    pub now: Key,
    /// The place in the language package that means the same.
    pub anchor: Option<Key>,
    /// The word itself says that the anchor is its own, so it stays the same when the word is divided.
    pub is_sure: bool,
    pub same: Vec<Key>,
    pub split: Vec<Key>,
}

impl MeaningName {
    fn of(pack: &Pack, meaning: &PackMeaning, anchors: &[String]) -> Option<Self> {
        let key = |name: &str| [&pack.id, "~", name].concat();
        let keys = |names: &[String]| {
            let keys: BTreeSet<Key> = names.iter().map(|name| key(name)).collect();
            keys.into_iter().collect()
        };
        let anchor = meaning.anchor.as_ref();
        Some(Self {
            now: key(meaning.name()?),
            anchor: anchor.map(|anchor| ["~", anchor].concat()),
            is_sure: anchor.is_some_and(|anchor| anchors.contains(anchor)),
            same: keys(&meaning.was),
            split: keys(&meaning.split_from),
        })
    }

    #[must_use]
    pub fn is_only_now(&self) -> bool {
        self.anchor.is_none() && self.same.is_empty() && self.split.is_empty()
    }
}

/// The names of all meanings of an item. A name that one of them has now is no older name of another, and
/// one that two claim belongs to neither. This is settled here, on the short keys, because comparing whole
/// names costs a lot of fuel.
pub fn of_meanings<'a>(
    meanings: impl Iterator<Item = (&'a Pack, &'a PackMeaning)>,
    anchors: &[String],
) -> Vec<Option<MeaningName>> {
    let mut names: Vec<Option<MeaningName>> = meanings
        .map(|(pack, meaning)| MeaningName::of(pack, meaning, anchors))
        .collect();
    let every = || names.iter().flatten();
    if every().all(|name| name.same.is_empty() && name.split.is_empty()) {
        return names;
    }
    let now: BTreeSet<Key> = every().map(|name| name.now.clone()).collect();
    let mut claims: BTreeMap<Key, usize> = BTreeMap::new();
    for key in every().flat_map(|name| &name.same) {
        *claims.entry(key.clone()).or_default() += 1;
    }
    for name in names.iter_mut().flatten() {
        let same = std::mem::take(&mut name.same);
        let (sure, shared): (Vec<Key>, Vec<Key>) =
            same.into_iter().partition(|key| claims[key] == 1);
        name.same = sure;
        name.split.extend(shared);
        name.same.retain(|key| !now.contains(key));
        name.split.retain(|key| !now.contains(key));
    }
    names
}

/// What a pack has for an item.
pub enum Meant {
    Nothing,
    Item(PackItem),
    Damaged,
}

/// What a learner has to be told about the chosen packs, never one for the other.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Trouble {
    Damaged,
    TooNew,
    OtherWords,
    /// A part could not be read and is left out.
    Incomplete,
    /// The pack of this name has the item, and nobody can read it.
    ItemDamaged(String),
}

/// Which packs have an item, in the order they are shown.
pub struct Told<'a> {
    pub by: Vec<(Slot, &'a Pack, PackItem)>,
    pub troubles: Vec<Trouble>,
}

/// Whom these meanings are from, each with its licence.
#[must_use]
pub fn sources(by: &[(Slot, &Pack, PackItem)]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, pack, item) in by {
        for source in &pack.sources {
            let name = format!("{}, {}", source.name, source.license);
            let used = item.meanings.iter().any(|one| one.source == source.id);
            if used && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

impl Packs {
    /// Whether no dictionary is chosen. What a school added is none.
    #[must_use]
    pub fn are_missing(&self) -> bool {
        let mut slots = [Slot::First, Slot::Second].into_iter();
        slots.all(|slot| matches!(self.state(slot), State::Missing))
    }

    /// Asks the packs for an item, also under its older names. The second is asked only for what the
    /// first does not have, and the two are never mixed.
    pub fn told(
        &self,
        names: &[&str],
        mut meant: impl FnMut(Slot, &str) -> Result<Meant, String>,
    ) -> Result<Told<'_>, String> {
        let mut told = Told {
            by: Vec::new(),
            troubles: Vec::new(),
        };
        let mut say = |trouble: Trouble| {
            if !told.troubles.contains(&trouble) {
                told.troubles.push(trouble);
            }
        };
        for slot in Slot::ALL {
            let pack = match self.state(slot) {
                State::Missing => continue,
                State::Damaged => {
                    say(Trouble::Damaged);
                    continue;
                }
                State::TooNew => {
                    say(Trouble::TooNew);
                    continue;
                }
                State::OtherWords => {
                    say(Trouble::OtherWords);
                    continue;
                }
                State::Ready(pack) => pack,
            };
            if pack.without_texts {
                say(Trouble::Incomplete);
            }
            if slot == Slot::Second && !told.by.is_empty() {
                continue;
            }
            for name in names {
                match meant(slot, name)? {
                    Meant::Nothing => continue,
                    Meant::Damaged => say(Trouble::ItemDamaged(pack.name.clone())),
                    Meant::Item(item) => {
                        if item.incomplete {
                            say(Trouble::Incomplete);
                        }
                        told.by.push((slot, pack, item));
                    }
                }
                break;
            }
        }
        Ok(told)
    }
}
