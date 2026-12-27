//! Questions about Japanese links.
use super::{found_entries, hiragana, links, notes};
use crate::Token;
use mlearn_core::{
    history::{Dot, LinkEnd},
    package::{AskPage, AskRequest, Item, ItemLink},
};
use mlearn_language_sdk::{
    links::{self as shared, Subject},
    serde_json::Value,
};
use std::{collections::BTreeSet, rc::Rc};

const OWN_CARD: &str = "Your own card";
/// How to test a melody is not decided yet.
pub(super) const UNASKED: [&str; 1] = ["melody"];

/// Whether the answer can be read off the cue, also when one is in hiragana and one in katakana.
pub(super) fn visible(answer: &str, cue: &str) -> bool {
    let answer = hiragana(answer);
    !answer.trim().is_empty() && hiragana(cue).contains(answer.trim())
}

/// The spelling of the word in the dictionary, if the text is one form of it and nothing else.
fn dictionary_form(
    text: &str,
    word: &Dot,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Option<Dot>, String> {
    let tokens = analyze(text)?;
    let Some((first, rest)) = tokens.split_first() else {
        return Ok(None);
    };
    let ending = |token: &Token| {
        let of = |at: usize| token.pos.get(at).map(String::as_str);
        of(0) == Some("助動詞") || (of(0), of(1)) == (Some("助詞"), Some("接続助詞"))
    };
    let entries = found_entries(first, lookup)?;
    let found = entries.iter().any(|entry| entry.id == word.as_str());
    (found && rest.iter().all(ending))
        .then(|| links::form_dot(&first.lemma))
        .transpose()
}

struct Material {
    /// With the learner's own words where they wrote some.
    links: Vec<ItemLink>,
    /// The same as the dictionary explains them.
    meant: Vec<ItemLink>,
    main: Vec<LinkEnd>,
    attribution: String,
}

fn material(
    request: &AskRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Material, String> {
    let own = request.own.as_ref();
    let only_own = || -> Result<_, String> {
        let (links, main) = links::own(own.ok_or("Nothing to ask about")?)?;
        Ok(Material {
            meant: shared::without_text(&links, own.map_or("", |own| &own.id)),
            links,
            main,
            attribution: OWN_CARD.to_owned(),
        })
    };
    let Some(target) = &request.item else {
        return only_own();
    };
    // The dictionary may have dropped the word since it was saved.
    if own.is_some() && !links::exists(target, lookup)? {
        return only_own();
    }
    let seen = own
        .map(|own| links::form_dot(own.form.trim()))
        .transpose()?;
    // The card says which of the word's meanings it is about.
    let mut met = Vec::new();
    if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
        if let (senses, true) = notes::senses(target, own.form.trim(), &own.meaning, lookup)? {
            met.extend(senses.into_iter().next());
        }
    }
    let with = |form: Option<Dot>| form.into_iter().chain(met.clone()).collect::<Vec<_>>();
    let mut item = links::inspect(target, &with(seen.clone()), &[], lookup)?;
    let mut meant = item.links.clone();
    if let (Some(own), Some(seen)) = (own, &seen) {
        let known = |link: &ItemLink| link.ends.values().any(|end| end.dot == *seen);
        if !item.links.iter().any(known) && !target.as_str().starts_with("kanjidic:") {
            let phrase = own.form.trim();
            // A card about another word than the dictionary's is only the learner's own.
            let Some(form) = dictionary_form(phrase, target, analyze, lookup)? else {
                return only_own();
            };
            item = links::inspect(target, &with(Some(form)), &[], lookup)?;
            meant.clone_from(&item.links);
            links::show_form(&mut item.links, phrase)?;
        }
    }
    let Item {
        mut links,
        main,
        attribution,
        ..
    } = item;
    let main: Vec<_> = links::abilities()?
        .iter()
        .filter_map(|ability| main.get(&ability.id).cloned())
        .collect();
    if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
        let shown: BTreeSet<_> = main.iter().map(|main| &main.link).collect();
        for link in links.iter_mut().filter(|link| shown.contains(&link.link)) {
            links::reword_meaning(link, own.meaning.trim())?;
        }
    }
    Ok(Material {
        links,
        meant,
        main,
        attribution,
    })
}

pub(super) fn ask(
    request: &AskRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<AskPage, String> {
    let material = material(request, analyze, lookup)?;
    let subject = Subject {
        links: &material.links,
        meant: &material.meant,
        main: &material.main,
        abilities: &links::abilities()?,
        attribution: &material.attribution,
        unasked: &UNASKED,
        visible: &visible,
    };
    shared::ask(request, &subject, &|other| {
        Ok(links::inspect(other, &[], &[], lookup)?.links)
    })
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
