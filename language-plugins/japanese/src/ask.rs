//! Questions about Japanese links.
use super::{found_entries, hiragana, links, meanings::Meanings, notes};
use crate::Token;
use mlearn_core::{
    history::{Dot, LinkEnd},
    package::{AskPage, AskRequest, Item, ItemLink},
};
use mlearn_language_sdk::{
    links::{self as shared, Subject},
    serde_json::Value,
    CallError,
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

/// The sounds a card says its word has, as one can compare them. Several can stand side by side.
fn spoken(text: &str) -> BTreeSet<String> {
    let each = text.split(['、', ',', '，', ';', '；', '/', '／', '\n']);
    each.chain([text]).filter_map(notes::sound).collect()
}

/// The links a card can be about: all but those of a sound that it does not have. `is_other_form`:
/// the card has the word in another form than the dictionary, so only its beginning sounds the same.
fn of_card(links: &[ItemLink], said: &str, is_other_form: bool) -> Result<Vec<ItemLink>, String> {
    let sound = shared::end("sound")?;
    let read = |link: &ItemLink| {
        let end = link.ends.get(&sound)?;
        Some(hiragana(&end.shown.first()?.v))
    };
    let (known, spoken): (BTreeSet<_>, _) = (links.iter().filter_map(read).collect(), spoken(said));
    let is_said = |reading: &String| {
        let start = reading.strip_suffix(|_: char| true).unwrap_or_default();
        match (spoken.is_empty(), is_other_form) {
            // Nobody can tell which one is meant, unless there is only one.
            (true, _) => known.len() == 1,
            (false, true) => {
                known.len() == 1
                    || !start.is_empty() && spoken.iter().any(|sound| sound.starts_with(start))
            }
            (false, false) => spoken.contains(reading),
        }
    };
    let own = links
        .iter()
        .filter(|link| read(link).is_none_or(|reading| is_said(&reading)));
    Ok(own.cloned().collect())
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
    meanings: &Meanings<'_>,
) -> Result<Material, CallError> {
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
        return Ok(only_own()?);
    };
    // The dictionary may have dropped the word since it was saved.
    if own.is_some() && !links::exists(target, lookup)? {
        return Ok(only_own()?);
    }
    let seen = own
        .map(|own| links::form_dot(own.form.trim()))
        .transpose()?;
    // The card says which of the word's meanings it is about.
    let mut met = Vec::new();
    if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
        if let (senses, true) = notes::senses(target, own.form.trim(), &own.meaning, lookup, meanings)? {
            met.extend(senses.into_iter().next());
        }
    }
    // The reading the card has, also where the dictionary finds it rare.
    let mut heard = Vec::new();
    if let Some(own) = own {
        let said = spoken(&own.sound);
        for found in notes::entries(own.form.trim(), lookup)? {
            if found.id == target.as_str() && said.contains(&hiragana(&found.reading)) {
                heard.push(links::sound_dot(&found.reading)?);
            }
        }
    }
    let with = |form: Option<Dot>| {
        let seen = form.into_iter().chain(met.clone());
        seen.chain(heard.clone()).collect::<Vec<_>>()
    };
    let mut item = links::inspect(target, &with(seen.clone()), &[], lookup, meanings)?;
    let mut meant = item.links.clone();
    let mut is_other_form = false;
    if let (Some(own), Some(seen)) = (own, &seen) {
        let known = |link: &ItemLink| link.ends.values().any(|end| end.dot == *seen);
        if !item.links.iter().any(known) && !target.as_str().starts_with("kanjidic:") {
            let phrase = own.form.trim();
            // A card about another word than the dictionary's is only the learner's own.
            let Some(form) = dictionary_form(phrase, target, analyze, lookup)? else {
                return Ok(only_own()?);
            };
            item = links::inspect(target, &with(Some(form)), &[], lookup, meanings)?;
            meant.clone_from(&item.links);
            links::show_form(&mut item.links, phrase)?;
            is_other_form = true;
        }
    }
    if let Some(own) = own.filter(|own| !own.sound.trim().is_empty()) {
        item.links = of_card(&item.links, &own.sound, is_other_form)?;
        let main = shared::main_links(&item.links, &links::abilities()?);
        item.main = main.into_iter().collect();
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
    meanings: &Meanings<'_>,
) -> Result<AskPage, CallError> {
    let material = material(request, analyze, lookup, meanings)?;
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
        Ok(links::inspect(other, &[], &[], lookup, meanings)?.links)
    })
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
