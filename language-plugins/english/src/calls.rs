//! The seven calls of the package contract.
use super::{ATTRIBUTION, catalog, grammar, links, morphology::candidates, notes};
use mlearn_core::{
    Capability, CollectionDescription,
    history::Dot,
    package::{
        AskPage, AskRequest, Bridge, BridgeKind, Description, Found, FoundItem, Item, LinksPage,
        LinksRequest, ReadPage, ReadRequest,
    },
};
use mlearn_language_sdk::{
    Output, ResourceKeyPage,
    links::{self as shared, Subject, TEXT},
    output,
    serde_json::{self, Value},
};
use serde::de::DeserializeOwned;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const NAMES: [&str; 7] = [
    "describe", "links", "read", "ask", "check", "sample", "match",
];
/// One call names this many words, or fewer once they carry this many links together. That
/// keeps it inside the host's budget.
const PAGE: usize = 8;
const PAGE_LINKS: usize = 32;
/// A page of the whole list holds more, because it shows little of each word. Twice as many
/// ordinary words would use up what the host allows for one call.
const LIST: usize = 16;
const LIST_LINKS: usize = 96;
/// This many words near another one fit in one call, each with a few of its meanings, the shared
/// ones first.
const NEAR: usize = 4;
const NEAR_MEANINGS: usize = 4;
const WORDS: &str = "lemma/";
const MAX_PIECES: usize = 16;
const MAX_PIECE_BYTES: usize = 2048;
const MAX_BYTES: usize = 8192;
const MAX_WORDS: usize = 128;

fn input<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// One record of the dictionary, as it is stored.
pub(super) type Record = Rc<Vec<u8>>;

pub(super) fn parsed(
    records: &impl Fn(&str) -> Result<Option<Record>, String>,
) -> impl Fn(&str) -> Result<Option<Value>, String> {
    move |key| {
        let parse = |record: Record| serde_json::from_slice(&record);
        let record = records(key)?.map(parse).transpose();
        record.map_err(|error| error.to_string())
    }
}

pub(super) fn describe() -> Result<Description, String> {
    Ok(Description {
        language: "en".into(),
        label: "English".into(),
        attribution: format!("{ATTRIBUTION} {}", grammar::ATTRIBUTION),
        writing: Some(shared::writing(links::WRITING)?),
        channels: links::channels(),
        kinds: links::kinds()?,
        abilities: links::abilities()?,
        situations: links::situations(),
        bridges: [
            ("same-meaning", "Shares a meaning"),
            ("looks-alike", "Looks similar"),
        ]
        .map(|(id, label)| BridgeKind {
            id: id.into(),
            label: label.into(),
        })
        .into(),
        level_scales: None,
        text_coloring: None,
        catalog: Some(CollectionDescription {
            capabilities: links::abilities()?
                .into_iter()
                .map(|ability| Capability {
                    id: ability.id,
                    label: ability.label,
                })
                .collect(),
            ..catalog::description()
        }),
    })
}

pub(super) fn handle(
    call: &str,
    value: Value,
    records: &impl Fn(&str) -> Result<Option<Record>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<Output, String> {
    let lookup = &parsed(records);
    match call {
        "describe" => describe().and_then(|answer| output(&answer)),
        "links" => find(input(value)?, lookup, keys).and_then(|answer| output(&answer)),
        "read" => read(&input(value)?, lookup).and_then(|answer| output(&answer)),
        "ask" => ask(&input(value)?, lookup).and_then(|answer| output(&answer)),
        "sample" => notes::sample(&input(value)?, records).and_then(|answer| output(&answer)),
        "match" => notes::matched(&input(value)?, records).and_then(|answer| output(&answer)),
        "check" => {
            let request = input(value)?;
            let grammar = grammar::check(&request);
            grammar
                .unwrap_or_else(|| shared::check(&request))
                .and_then(|answer| output(&answer))
        }
        _ => Err("Not a call of this package".into()),
    }
}

/// As many of the words as fit in one call, in order, and at least one.
fn inspect_some(
    words: &[Dot],
    seen: &[Dot],
    hints: &[String],
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<Item>, String> {
    let (mut items, mut links) = (Vec::new(), 0);
    for word in words.iter().take(PAGE) {
        if !items.is_empty() && links + links::count(word, lookup)? > PAGE_LINKS {
            break;
        }
        let item = links::inspect(word, seen, hints, links::MEANINGS, lookup)?;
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
        LinksRequest::Items { items, seen, hints } => {
            let found = inspect_some(&items, &seen, &hints, lookup)?;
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
            // The grammar unit comes before the words, on a page of its own.
            let Some(after) = after else {
                return Ok(page(
                    vec![grammar::item()?],
                    Some(WORDS.into()),
                    Some(total),
                ));
            };
            let after = Some(after.as_str()).filter(|after| *after != WORDS);
            let limit = usize::try_from(limit).map_err(|error| error.to_string())?;
            let window = keys(WORDS, after, limit.clamp(1, LIST))?;
            let words = window.keys.iter().map(|key| {
                let word = key.replacen(WORDS, "wordnet:", 1);
                Dot::parse(&word).map_err(|error| error.to_string())
            });
            let words = words.collect::<Result<Vec<_>, _>>()?;
            let (mut items, mut links) = (Vec::with_capacity(words.len()), 0);
            for word in &words {
                links += links::count(word, lookup)?;
                if !items.is_empty() && links > LIST_LINKS {
                    break;
                }
                items.push(links::brief(word, lookup)?);
            }
            let next = if items.len() < window.keys.len() {
                items
                    .len()
                    .checked_sub(1)
                    .map(|last| window.keys[last].clone())
            } else {
                window.next
            };
            Ok(page(items, next, Some(total)))
        }
        LinksRequest::Around { item, after } => around(&item, after.as_deref(), lookup),
    }
}

/// Words this one is likely taken for, on the first page, and words that share a meaning. How much
/// a shared meaning helps was never measured, and it is no mix-up.
fn around(
    item: &Dot,
    after: Option<&str>,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<LinksPage, String> {
    if item.as_str() == grammar::TARGET {
        return Ok(LinksPage {
            items: Vec::new(),
            bridges: Vec::new(),
            next: None,
            total: None,
        });
    }
    let (meanings, _) = links::meanings(item, &[], &[], links::MEANINGS, lookup)?;
    let near = links::same_meaning(item, &meanings, after);
    let words = near.keys().take(NEAR).map(|word| Dot::parse(word));
    let words = words.collect::<Result<Vec<_>, _>>();
    let words = words.map_err(|error| error.to_string())?;
    // The shared meaning comes first, also in a word with many others.
    let page = near.values().take(NEAR).flatten();
    let shared: BTreeSet<_> = page.map(links::Shared::sense).collect::<Result<_, _>>()?;
    let shared: Vec<_> = shared.into_iter().collect();
    let items = words
        .iter()
        .map(|word| links::inspect(word, &shared, &[], NEAR_MEANINGS, lookup));
    let items: Vec<_> = items.collect::<Result<_, _>>()?;
    let last = items.last().map(|item| item.item.to_string());
    let next = last.filter(|_| items.len() < near.len());
    let mut bridges = Vec::new();
    let mut similar = Vec::new();
    let taken_for = links::mixed_up_with(item, lookup)?;
    for (word, likely) in taken_for.iter().filter(|_| after.is_none()) {
        let other = links::inspect(word, &[], &[], 1, lookup)?;
        let main = other.main.get(&format!("{}:meaning", super::PACKAGE));
        let to = main.ok_or("A word has no meaning")?.clone();
        for meaning in &meanings {
            bridges.push(Bridge {
                kind: "looks-alike".into(),
                from: meaning.end()?,
                to: to.clone(),
                helps: None,
                confuses: Some(*likely),
            });
        }
        similar.push(other);
    }
    for (item, shared) in items.iter().zip(near.values()) {
        for shared in shared {
            let (from, to) = shared.ends()?;
            if item.links.iter().any(|link| link.link == to.link) {
                bridges.push(Bridge {
                    kind: "same-meaning".into(),
                    from,
                    to,
                    helps: None,
                    confuses: None,
                });
            }
        }
    }
    similar.extend(items);
    Ok(LinksPage {
        items: similar,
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

/// The words a form can belong to, the likeliest first. Their meanings are not told apart, only
/// the parts of speech an inflected form can be.
fn found_items(
    word: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<FoundItem>, String> {
    let mut items: Vec<FoundItem> = Vec::new();
    let senses = candidates(word, lookup)?;
    // Common words have dozens of meanings under one name.
    let mut named = BTreeSet::new();
    for sense in &senses {
        let mut parts = sense.splitn(4, ':').skip(1);
        let (class, name) = (parts.next().ok_or("Not a sense")?, parts.nth(1));
        if !named.insert((class, name)) {
            continue;
        }
        let (item, form) = links::word_of(sense)?;
        let dots = [links::form_dot(&form)?, links::sound_dot(&form)?];
        let inflected = !form.eq_ignore_ascii_case(word);
        let hint = inflected.then(|| links::class_hint(&item, class));
        match items.iter_mut().find(|found| found.item == item) {
            Some(found) => {
                let new = dots.into_iter().filter(|dot| !found.dots.contains(dot));
                let new: Vec<_> = new.collect();
                found.dots.extend(new);
                let new = hint.filter(|hint| !found.hints.contains(hint));
                found.hints.extend(new);
            }
            None => items.push(FoundItem {
                item,
                dots: dots.into(),
                hints: hint.into_iter().collect(),
            }),
        }
    }
    Ok(items)
}

pub(super) fn visible(answer: &str, cue: &str) -> bool {
    let answer = answer.trim().to_lowercase();
    !answer.is_empty() && cue.to_lowercase().contains(&answer)
}

/// Whether reading this text finds the word.
fn is_form_of(
    phrase: &str,
    word: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<bool, String> {
    for sense in candidates(phrase, lookup)? {
        if links::word_of(&sense)?.0 == *word {
            return Ok(true);
        }
    }
    Ok(false)
}

fn ask(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<AskPage, String> {
    let abilities = links::abilities()?;
    let own = request.own.as_ref();
    let dictionary = match &request.item {
        Some(item) if item.as_str() == grammar::TARGET => return grammar::ask(request),
        // The dictionary may have dropped the word since it was saved.
        Some(item) if own.is_some() && !links::exists(item, lookup)? => None,
        Some(item) => {
            let phrase = own.map(|own| own.form.trim());
            let seen = phrase.map(links::form_dot).transpose()?;
            // The card says which of its meanings it is about.
            let mut met: Vec<_> = seen.iter().cloned().collect();
            if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
                let found = notes::senses(item, &own.meaning, links::MEANINGS, lookup)?;
                if let (senses, true) = found {
                    met.extend(senses.into_iter().next());
                }
            }
            let mut item = links::inspect(item, &met, &[], links::MEANINGS, lookup)?;
            let known = |link: &mlearn_core::package::ItemLink| {
                let mut ends = link.ends.values();
                seen.as_ref()
                    .is_none_or(|seen| ends.any(|end| end.dot == *seen))
            };
            let meant = item.links.clone();
            match phrase {
                _ if item.links.iter().any(known) => Some((item, meant)),
                // The card keeps the form it was saved in, such as the plural of the word.
                Some(phrase) if is_form_of(phrase, &item.item, lookup)? => {
                    let form = shared::end("form")?;
                    for link in &mut item.links {
                        if let Some(end) = link.ends.get_mut(&form) {
                            end.shown = shared::written(links::WRITING, TEXT, phrase);
                        }
                    }
                    Some((item, meant))
                }
                // A card about another word than the dictionary's is only the learner's own.
                _ => None,
            }
        }
        None => None,
    };
    let (mut item_links, meant, attribution) = match (dictionary, own) {
        (Some((item, meant)), _) => (item.links, meant, item.attribution),
        (None, Some(own)) => {
            let kinds = [
                ("written", ["form", "sense"]),
                ("heard", ["sound", "sense"]),
            ];
            let links = shared::own_links(links::NAME, Some(links::WRITING), own, &kinds)?;
            let meant = shared::without_text(&links, &own.id);
            (links, meant, "Your own card".to_owned())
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
        meant: &meant,
        main: &main,
        abilities: &abilities,
        attribution: &attribution,
        unasked: &[],
        visible: &visible,
    };
    shared::ask(request, &subject, &|other| {
        Ok(links::inspect(other, &[], &[], links::MEANINGS, lookup)?.links)
    })
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
