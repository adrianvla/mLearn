//! What links are called, and what they were called before. A learner's history is kept under these
//! names, and the app remembers for ever that two names mean the same. So an older name is given only
//! where it is certain, and otherwise as the name that a link was split from.
use crate::{
    lexicon::{Lexicon, Older, work},
    links::NAME,
};
use mlearn_core::{history::Link, package::ItemLink};
use mlearn_language_sdk::{links as shared, packs::MeaningName};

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

    /// The parts of the name of a link about a meaning.
    pub fn of_meaning<'a>(&'a self, kind: &'a str, name: &'a MeaningName) -> Vec<&'a str> {
        with(kind, &self.now.parts, Some(&name.now))
    }

    /// Gives a link about a meaning what it is the same as and its older names: each name of the word with each of the meaning.
    pub fn meant(
        &self,
        link: &mut ItemLink,
        kind: &str,
        name: &MeaningName,
        lexicon: &Lexicon<'_>,
    ) -> Result<(), String> {
        if self.older.is_empty() && name.is_only_now() {
            return Ok(());
        }
        for (at, (owner, divided)) in self.all().enumerate() {
            lexicon.work(work::START)?;
            // The empty last part leaves the sign that a key is put behind.
            let start = shared::name(NAME, &with(kind, &owner.parts, Some("")));
            let mut give =
                |key: &str, same: bool| add(link, &[&start, key].concat(), same, lexicon);
            if at > 0 {
                give(&name.now, !divided)?;
            }
            if let Some(anchor) = &name.anchor {
                give(anchor, !divided || name.is_sure)?;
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
