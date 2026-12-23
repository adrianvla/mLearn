//! Questions about Japanese links.
use super::{hiragana, links};
use mlearn_core::{
    history::LinkEnd,
    package::{AskPage, AskRequest, Item, ItemLink},
};
use mlearn_language_sdk::{
    links::{self as shared, Subject},
    serde_json::Value,
};
use std::{collections::BTreeSet, rc::Rc};

const OWN_CARD: &str = "Your own card";

/// Whether the answer can be read off the cue, also when one is in hiragana and one in katakana.
fn visible(answer: &str, cue: &str) -> bool {
    let answer = hiragana(answer);
    !answer.trim().is_empty() && hiragana(cue).contains(answer.trim())
}

/// The links to ask about, with the learner's own words where they wrote some.
fn material(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Vec<ItemLink>, Vec<LinkEnd>, String), String> {
    let own = request.own.as_ref();
    let only_own = || -> Result<_, String> {
        let (links, main) = links::own(own.ok_or("Nothing to ask about")?)?;
        Ok((links, main, OWN_CARD.to_owned()))
    };
    let Some(target) = &request.item else {
        return only_own();
    };
    let seen = own
        .map(|own| links::form_dot(own.phrase.trim()))
        .transpose()?;
    let item = links::inspect(target, seen.as_slice(), lookup)?;
    if let Some(seen) = &seen {
        // A card about another form than the dictionary knows is only the learner's own.
        let known = |link: &ItemLink| link.ends.values().any(|end| end.dot == *seen);
        if !item.links.iter().any(known) && !target.as_str().starts_with("kanjidic:") {
            return only_own();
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
    Ok((links, main, attribution))
}

pub(super) fn ask(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<AskPage, String> {
    let (links, main, attribution) = material(request, lookup)?;
    let subject = Subject {
        links: &links,
        main: &main,
        abilities: &links::abilities()?,
        attribution: &attribution,
        // How to test a melody is not decided yet.
        unasked: &["melody"],
        visible: &visible,
    };
    shared::ask(request, &subject, &|other| {
        Ok(links::inspect(other, &[], lookup)?.links)
    })
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
