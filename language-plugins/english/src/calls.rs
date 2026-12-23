//! The five calls of the package contract.
use super::{ATTRIBUTION, catalog, grammar, links, morphology::candidates};
use mlearn_core::{
    history::Dot,
    package::{
        AskPage, AskRequest, Bridge, Description, Found, FoundItem, Item, LinksPage, LinksRequest,
        ReadPage, ReadRequest,
    },
};
use mlearn_language_sdk::{
    ResourceKeyPage,
    links::{self as shared, Subject, TEXT},
    serde_json::{self, Value},
};
use serde::{Serialize, de::DeserializeOwned};
use std::{cell::RefCell, collections::BTreeMap};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const NAMES: [&str; 5] = ["describe", "links", "read", "ask", "check"];
/// One call names this many words, or fewer once they carry this many links together. That
/// keeps it inside the host's budget.
const PAGE: usize = 8;
const PAGE_LINKS: usize = 32;
/// Fewer beside the work of finding the neighbours.
const NEAR_LINKS: usize = 12;
const WORDS: &str = "lemma/";
const MAX_PIECES: usize = 16;
const MAX_PIECE_BYTES: usize = 2048;
const MAX_BYTES: usize = 8192;
const MAX_WORDS: usize = 128;

fn input<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn output(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

pub(super) fn describe() -> Result<Description, String> {
    Ok(Description {
        language: "en".into(),
        label: "English".into(),
        attribution: format!("{ATTRIBUTION} {}", grammar::ATTRIBUTION),
        channels: links::channels(),
        kinds: links::kinds()?,
        abilities: links::abilities()?,
        situations: links::situations(),
        level_scales: None,
        text_coloring: None,
        catalog: Some(catalog::description()),
    })
}

pub(super) fn handle(
    call: &str,
    value: Value,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<Value, String> {
    match call {
        "describe" => describe().and_then(output),
        "links" => find(input(value)?, lookup, keys).and_then(output),
        "read" => read(&input(value)?, lookup).and_then(output),
        "ask" => ask(&input(value)?, lookup).and_then(output),
        "check" => {
            let request = input(value)?;
            let grammar = grammar::check(&request);
            grammar
                .unwrap_or_else(|| shared::check(&request))
                .and_then(output)
        }
        _ => Err("Not a call of this package".into()),
    }
}

/// As many of the words as fit in one call, in order.
fn inspect_some(
    words: &[Dot],
    seen: &[Dot],
    enough: usize,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<Item>, String> {
    let (mut items, mut links) = (Vec::new(), 0);
    for word in words.iter().take(PAGE) {
        if links >= enough {
            break;
        }
        let item = links::inspect(word, seen, lookup)?;
        links += item.links.len();
        items.push(item);
    }
    Ok(items)
}

fn find(
    request: LinksRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<LinksPage, String> {
    let page = |items, next, total| LinksPage {
        items,
        bridges: Vec::new(),
        next,
        total,
    };
    match request {
        LinksRequest::Items { items, seen } => {
            let found = inspect_some(&items, &seen, PAGE_LINKS, lookup)?;
            let next = items.get(found.len()).map(ToString::to_string);
            Ok(page(found, next, None))
        }
        LinksRequest::Page { after, limit } => {
            let words = lookup("metadata")?.and_then(|metadata| metadata["lemmas"].as_u64());
            let words = words.and_then(|count| u32::try_from(count).ok());
            let total = words.ok_or("The dictionary has no count")? + 1;
            if after
                .as_ref()
                .is_some_and(|after| !after.starts_with(WORDS))
            {
                return Err("Not a place in this list".into());
            }
            let limit = usize::try_from(limit).map_err(|error| error.to_string())?;
            let window = keys(WORDS, after.as_deref(), limit.clamp(1, PAGE))?;
            let words = window.keys.iter().map(|key| {
                let word = key.replacen(WORDS, "wordnet:", 1);
                Dot::parse(&word).map_err(|error| error.to_string())
            });
            let words = words.collect::<Result<Vec<_>, _>>()?;
            let mut items = inspect_some(&words, &[], PAGE_LINKS, lookup)?;
            let next = if items.len() < window.keys.len() {
                items
                    .len()
                    .checked_sub(1)
                    .map(|last| window.keys[last].clone())
            } else {
                window.next
            };
            if after.is_none() {
                items.insert(0, grammar::item()?);
            }
            Ok(page(items, next, Some(total)))
        }
        LinksRequest::Around { item, after } => around(&item, after.as_deref(), lookup),
    }
}

/// Words that share a meaning. How much they help or confuse was never measured.
fn around(
    item: &Dot,
    after: Option<&str>,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<LinksPage, String> {
    let mut near = BTreeMap::<Dot, Vec<Bridge>>::new();
    for (other, from, to) in links::same_meaning(item, lookup)? {
        near.entry(other).or_default().push(Bridge {
            kind: "same-meaning".into(),
            from,
            to,
            helps: None,
            confuses: None,
        });
    }
    near.retain(|other, _| after.is_none_or(|after| other.as_str() > after));
    let words: Vec<_> = near.keys().take(PAGE).cloned().collect();
    let items = inspect_some(&words, &[], NEAR_LINKS, lookup)?;
    let last = items.last().map(|item| item.item.to_string());
    let next = last.filter(|_| items.len() < near.len());
    let shown = near.into_values().take(items.len());
    let bridges = shown.flatten().collect();
    Ok(LinksPage {
        items,
        bridges,
        next,
        total: None,
    })
}

fn read(
    request: &ReadRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<ReadPage, String> {
    let bytes: usize = request.content.iter().map(|piece| piece.v.len()).sum();
    let too_long = |piece: &&mlearn_core::history::Shown| piece.v.len() > MAX_PIECE_BYTES;
    if request.content.len() > MAX_PIECES
        || bytes > MAX_BYTES
        || request.content.iter().any(|piece| too_long(&piece))
    {
        return Err("Too much text at once".into());
    }
    let mut words = 0;
    let known = RefCell::new(BTreeMap::<String, Vec<FoundItem>>::new());
    let mut found = Vec::with_capacity(request.content.len());
    for piece in &request.content {
        if piece.ch != TEXT {
            return Err("English is read from text".into());
        }
        let letters = |letter: char| letter.is_alphabetic();
        if piece.v.chars().any(letters) && !piece.v.chars().any(|c| c.is_ascii_alphabetic()) {
            return Err("This text is not English".into());
        }
        let mut entries = Vec::new();
        for (start, word) in piece.v.unicode_word_indices() {
            words += 1;
            if words > MAX_WORDS {
                return Err("Too many words at once".into());
            }
            let seen = known.borrow().get(word).cloned();
            let items = match seen {
                Some(items) => items,
                None => {
                    let items = found_items(word, lookup)?;
                    known.borrow_mut().insert(word.to_owned(), items.clone());
                    items
                }
            };
            if items.is_empty() {
                continue;
            }
            let place = |at: usize| u32::try_from(at).map_err(|error| error.to_string());
            entries.push(Found {
                items,
                places: vec![(place(start)?, place(start + word.len())?)],
                of: Vec::new(),
                clean: None,
                content: true,
                presentation: None,
            });
        }
        found.push(entries);
    }
    Ok(ReadPage { found })
}

/// The words a form can belong to, the likeliest first. Their meanings are not told apart.
fn found_items(
    word: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<FoundItem>, String> {
    let mut items: Vec<FoundItem> = Vec::new();
    for sense in candidates(word, lookup)? {
        let (item, form) = links::word_of(&sense)?;
        let dots = [links::form_dot(&form)?, links::sound_dot(&form)?];
        match items.iter_mut().find(|found| found.item == item) {
            Some(found) => {
                let new = dots.into_iter().filter(|dot| !found.dots.contains(dot));
                let new: Vec<_> = new.collect();
                found.dots.extend(new);
            }
            None => items.push(FoundItem {
                item,
                dots: dots.into(),
            }),
        }
    }
    Ok(items)
}

fn visible(answer: &str, cue: &str) -> bool {
    let answer = answer.trim().to_lowercase();
    !answer.is_empty() && cue.to_lowercase().contains(&answer)
}

fn ask(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<AskPage, String> {
    let abilities = links::abilities()?;
    let own = request.own.as_ref();
    let dictionary = match &request.item {
        Some(item) if item.as_str() == grammar::TARGET => return grammar::ask(request),
        Some(item) => {
            let phrase = own.map(|own| own.phrase.trim());
            let seen = phrase.map(links::form_dot).transpose()?;
            let item = links::inspect(item, seen.as_slice(), lookup)?;
            // A card about another form than the dictionary knows is only the learner's own.
            let known = |link: &mlearn_core::package::ItemLink| {
                let mut ends = link.ends.values();
                seen.as_ref()
                    .is_none_or(|seen| ends.any(|end| end.dot == *seen))
            };
            item.links.iter().any(known).then_some(item)
        }
        None => None,
    };
    let (mut item_links, attribution) = match (dictionary, own) {
        (Some(item), _) => (item.links, item.attribution),
        (None, Some(own)) => {
            let kinds = [
                ("written", ["form", "sense"]),
                ("heard", ["sound", "sense"]),
            ];
            let own = shared::own_links(links::NAME, own, &kinds)?;
            (own, "Your own card".to_owned())
        }
        (None, None) => return Err("Nothing to ask about".into()),
    };
    let main: Vec<_> = shared::main_links(&item_links, &abilities)
        .into_iter()
        .map(|(_, link)| link)
        .collect();
    if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
        let sense = shared::end("sense")?;
        for link in &mut item_links {
            if main.iter().any(|main| main.link == link.link) {
                if let Some(end) = link.ends.get_mut(&sense) {
                    end.shown = shared::shown(TEXT, own.meaning.trim());
                }
            }
        }
    }
    let subject = Subject {
        links: &item_links,
        main: &main,
        abilities: &abilities,
        attribution: &attribution,
        unasked: &[],
        visible: &visible,
    };
    shared::ask(request, &subject, &|other| {
        Ok(links::inspect(other, &[], lookup)?.links)
    })
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
