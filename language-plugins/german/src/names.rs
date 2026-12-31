//! What links are called, and what they were called before. A learner's history is kept under these
//! names, and the app remembers for ever that two names mean the same. So an older name is given only
//! where it is certain, and otherwise as the name that a link was split from.
use crate::{
    lexicon::{Lexicon, Older, work},
    links::NAME,
    packs::{Named, Pack, PackMeaning},
};
use mlearn_core::{history::Link, package::ItemLink};
use mlearn_language_sdk::links as shared;
use std::collections::{BTreeMap, BTreeSet};

/// An item as the names of its links hold it.
pub struct Owner {
    parts: Vec<String>,
    /// Links that need no pack, and all links from before there were packs, have a word in one part.
    whole: Vec<String>,
}

impl Owner {
    pub fn word(id: &str) -> Self {
        Self {
            parts: id.split('/').map(String::from).collect(),
            whole: vec![id.into()],
        }
    }

    pub fn expression(name: &str) -> Self {
        let parts = vec!["expression".to_owned(), name.into()];
        Self {
            whole: parts.clone(),
            parts,
        }
    }

    /// A word that only this pack has.
    pub fn added(pack: &str, word: &str) -> Self {
        let parts = vec!["pack".to_owned(), pack.into(), word.into()];
        Self {
            whole: parts.clone(),
            parts,
        }
    }
}

/// An item of today with all it was before.
pub struct Owners {
    pub now: Owner,
    /// With whether the older item was divided.
    pub older: Vec<(Owner, bool)>,
}

/// The last part of the name of a link about a meaning: `~k7q2mx`, `org.example.de-fr~serrure`, or
/// the hash of its text from before there were packs. None has a sign that must be escaped.
type Key = String;

fn is_hash(key: &str) -> bool {
    !key.contains('~')
}

fn older_key(pack: &Pack, name: &str) -> Key {
    name.strip_prefix('=')
        .map_or_else(|| [&pack.id, "~", name].concat(), Into::into)
}

/// The name a meaning has now, and the ones it had.
pub struct MeaningName {
    now: Key,
    same: Vec<Key>,
    split: Vec<Key>,
    /// The word itself says that this meaning is its own, so it stays the same when the word is divided.
    sure: bool,
}

impl MeaningName {
    fn of(pack: &Pack, meaning: &PackMeaning, anchors: &[String]) -> Option<Self> {
        let keys = |names: &[String]| {
            let names = names.iter().filter(|name| pack.knows(name));
            let keys = names.map(|name| older_key(pack, name));
            keys.collect::<BTreeSet<Key>>().into_iter().collect()
        };
        let named = meaning.named()?;
        Some(Self {
            now: match named {
                Named::Anchor(anchor) => ["~", anchor].concat(),
                Named::Own(name) => [&pack.id, "~", name].concat(),
            },
            same: keys(&meaning.was),
            split: keys(&meaning.split_from),
            sure: matches!(named, Named::Anchor(a) if anchors.iter().any(|b| a == b)),
        })
    }

    pub fn parts<'a>(&'a self, kind: &'a str, owners: &'a Owners) -> Vec<&'a str> {
        with(kind, &owners.now.parts, Some(&self.now))
    }
}

/// The names of all meanings of an item. What the app would remember for ever must hold for one meaning
/// only: a name that one of them has now is no older name of another, and one that two claim belongs to
/// neither. This is settled here, on the short keys, because comparing whole names costs a lot of fuel.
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

fn parse(name: &str) -> Result<Link, String> {
    Link::parse(name).map_err(|error| error.to_string())
}

fn with<'a>(kind: &'a str, owner: &'a [String], last: Option<&'a str>) -> Vec<&'a str> {
    let owner = owner.iter().map(String::as_str);
    std::iter::once(kind).chain(owner).chain(last).collect()
}

fn add(link: &mut ItemLink, name: &str, same: bool, lexicon: &Lexicon<'_>) -> Result<(), String> {
    lexicon.work(work::NAME)?;
    let name = parse(name)?;
    if same {
        link.same_as.push(name);
    } else {
        link.split_from.push(name);
    }
    Ok(())
}

impl Owners {
    pub fn new(now: Owner, older: Vec<(Owner, bool)>) -> Self {
        Self { now, older }
    }

    fn all(&self) -> impl Iterator<Item = (&Owner, bool)> {
        let older = self.older.iter().map(|(owner, divided)| (owner, *divided));
        std::iter::once((&self.now, false)).chain(older)
    }

    /// The parts of the name of a link that needs no pack. `last` tells several of a kind apart.
    pub fn parts<'a>(&'a self, kind: &'a str, last: Option<&'a str>) -> Vec<&'a str> {
        with(kind, &self.now.whole, last)
    }

    /// Gives a link that needs no pack its older names. `before` is what `last` was once.
    pub fn stored(
        &self,
        link: &mut ItemLink,
        kind: &str,
        last: Option<&str>,
        before: Option<&str>,
        lexicon: &Lexicon<'_>,
    ) -> Result<(), String> {
        let before = before.filter(|before| Some(*before) != last);
        for (at, (owner, divided)) in self.all().enumerate() {
            let now = (at > 0).then_some(last);
            for last in now.into_iter().chain(before.map(Some)) {
                let name = shared::name(NAME, &with(kind, &owner.whole, last));
                add(link, &name, !divided, lexicon)?;
            }
        }
        Ok(())
    }

    /// Gives a link about a meaning its older names: each name of the word with each of the meaning.
    pub fn meant(
        &self,
        link: &mut ItemLink,
        kind: &str,
        name: &MeaningName,
        lexicon: &Lexicon<'_>,
    ) -> Result<(), String> {
        if self.older.is_empty() && name.same.is_empty() && name.split.is_empty() {
            return Ok(());
        }
        for (at, (owner, divided)) in self.all().enumerate() {
            lexicon.work(work::START)?;
            // The empty last part leaves the sign that a key is put behind.
            let start = |parts: &[String]| shared::name(NAME, &with(kind, parts, Some("")));
            let (named, hashed) = (start(&owner.parts), start(&owner.whole));
            let mut give = |key: &Key, same: bool| {
                let start = if is_hash(key) { &hashed } else { &named };
                add(link, &[start, key.as_str()].concat(), same, lexicon)
            };
            if at > 0 {
                give(&name.now, !divided || name.sure)?;
            }
            for key in &name.same {
                give(key, !divided)?;
            }
            for key in &name.split {
                give(key, false)?;
            }
        }
        Ok(())
    }
}

/// The older names of a word. One that is a word again today keeps its history to itself.
pub fn older_words(
    item: &str,
    id: &str,
    lexicon: &Lexicon<'_>,
) -> Result<Vec<(String, Older)>, String> {
    let class = item.match_indices('/').nth(1).map(|(at, _)| at + 1);
    let lemma = &item[..class.unwrap_or(item.len())];
    let mut words = Vec::new();
    for older in lexicon.older(item, lemma)? {
        let Some(old) = crate::links::word_id(&older.name) else {
            continue;
        };
        if old != id && !lexicon.has_word(&old)? {
            words.push((old, older));
        }
    }
    Ok(words)
}
