//! The seven calls of the package contract.
use super::{
    ask, catalog, characters, level_scales, links, notes, read, text_coloring,
    validate_lexicon_metadata, Candidate, ATTRIBUTION,
};
use crate::Token;
use mlearn_core::{
    history::{Dot, End, LinkEnd},
    package::{Bridge, BridgeKind, Description, Item, ItemLink, LinksPage, LinksRequest},
    Capability, CollectionDescription,
};
use mlearn_language_sdk::{
    links as shared, output,
    serde_json::{self, Value},
    Output, ResourceKeyPage,
};
use serde::{de::DeserializeOwned, Deserialize};
use std::{cell::OnceCell, collections::BTreeSet, rc::Rc};

/// One call names this many entries, or fewer once they carry this many links together. That
/// keeps it inside the host's budget.
const PAGE: usize = 8;
const PAGE_LINKS: usize = 32;
/// A page of the whole list holds more, because it shows little of each item. With 16 words, some
/// pages use up what the host allows for one call.
const LIST: usize = 10;
const LIST_LINKS: usize = 64;
/// As many meanings of a word lead to one it is taken for.
const MEANINGS: usize = 24;
const WORDS: &str = "entry/";
const CHARACTERS: &str = "character/";

fn input<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub(super) fn describe() -> Result<Description, String> {
    Ok(Description {
        language: "ja".into(),
        label: "Japanese".into(),
        attribution: format!(
            "{ATTRIBUTION}\n{}\n{}",
            characters::ATTRIBUTION,
            characters::COMPONENT_ATTRIBUTION
        ),
        writing: Some(shared::writing(links::WRITING)?),
        channels: links::channels(),
        kinds: links::kinds()?,
        abilities: links::abilities()?.to_vec(),
        situations: links::situations(),
        bridges: [
            ("same-sound", "Sounds the same"),
            ("same-form", "Written the same"),
            ("written-with", "Written with"),
            ("looks-alike", "Looks similar"),
            ("sounds-alike", "Sounds similar"),
        ]
        .map(|(id, label)| BridgeKind {
            id: id.into(),
            label: label.into(),
        })
        .into(),
        level_scales: input(level_scales())?,
        text_coloring: input(text_coloring())?,
        catalog: Some(CollectionDescription {
            capabilities: links::abilities()?
                .iter()
                .map(|ability| Capability {
                    id: ability.id.clone(),
                    label: ability.label.clone(),
                })
                .collect(),
            ..catalog::description()
        }),
    })
}

pub(super) const NAMES: [&str; 7] = [
    "describe", "links", "read", "ask", "check", "sample", "match",
];

pub(super) fn handle(
    call: &str,
    value: Value,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    has_word: &impl Fn(&str, &[&str]) -> Result<bool, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    records: &impl Fn(&str) -> Result<Option<Rc<String>>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<Output, String> {
    match call {
        "describe" => describe().and_then(|answer| output(&answer)),
        "links" => input(value)
            .and_then(|request| find(request, lookup, keys))
            .and_then(|answer| output(&answer)),
        "read" => input(value)
            .and_then(|request| read::read(&request, analyze, has_word, lookup))
            .and_then(|answer| output(&answer)),
        "ask" => input(value)
            .and_then(|request| ask::ask(&request, analyze, lookup))
            .and_then(|answer| output(&answer)),
        "check" => input(value)
            .and_then(|request| shared::check(&request))
            .and_then(|answer| output(&answer)),
        "sample" => input(value)
            .and_then(|request| notes::sample(&request, analyze, lookup))
            .and_then(|answer| output(&answer)),
        "match" => input(value)
            .and_then(|request| notes::matched(&request, analyze, lookup, records))
            .and_then(|answer| output(&answer)),
        _ => Err("Not a call of this package".into()),
    }
}

/// As many of the entries as fit in one call, in order, and at least one.
fn inspect_some(
    entries: &[Dot],
    seen: &[Dot],
    hints: &[String],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<Item>, String> {
    let (mut items, mut links) = (Vec::new(), 0);
    for entry in entries.iter().take(PAGE) {
        let next = links::count(entry, lookup)?;
        if links >= PAGE_LINKS || !items.is_empty() && links + next > links::ENOUGH_LINKS {
            break;
        }
        let item = links::inspect(entry, seen, hints, lookup)?;
        links += item.links.len();
        items.push(item);
    }
    Ok(items)
}

fn find(
    request: LinksRequest,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<LinksPage, String> {
    match request {
        LinksRequest::Items { items, seen, hints } => {
            let found = inspect_some(&items, &seen, &hints, lookup)?;
            Ok(LinksPage {
                next: items.get(found.len()).map(ToString::to_string),
                items: found,
                bridges: Vec::new(),
                total: None,
            })
        }
        LinksRequest::Page { after, limit } => page(after.as_deref(), limit, lookup, keys),
        LinksRequest::Around { item, after } => around(&item, after.as_deref(), lookup),
    }
}

/// Words first, then characters. The cursor is the last key, or the bare prefix of the
/// characters when the words are done.
thread_local! {
    static COUNTS: OnceCell<(u32, u32)> = const { OnceCell::new() };
}

/// How many words and characters the dictionary has. Its description is as long as a whole page
/// of the list and never changes, so it is read and checked once.
fn counts(
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(u32, u32), String> {
    if let Some(known) = COUNTS.with(|counts| counts.get().copied()) {
        return Ok(known);
    }
    let metadata = lookup("metadata")?.ok_or("The dictionary has no metadata")?;
    validate_lexicon_metadata(&metadata)?;
    let words = metadata["entries"]
        .as_u64()
        .and_then(|count| u32::try_from(count).ok())
        .ok_or("The dictionary has no count")?;
    let found = (words, characters::count(&metadata)?);
    Ok(COUNTS.with(|counts| *counts.get_or_init(|| found)))
}

fn page(
    after: Option<&str>,
    limit: u32,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<LinksPage, String> {
    let (words, characters) = counts(lookup)?;
    let in_characters = after.is_some_and(|after| after.starts_with(CHARACTERS));
    let prefix = if in_characters { CHARACTERS } else { WORDS };
    let after = after.filter(|after| *after != prefix);
    if after.is_some_and(|after| !after.starts_with(prefix)) {
        return Err("Not a place in this list".into());
    }
    let limit = usize::try_from(limit).map_err(|error| error.to_string())?;
    // A character has far more to read than a word.
    let most = if in_characters { PAGE } else { LIST };
    let window = keys(prefix, after, limit.clamp(1, most))?;
    let (mut items, mut links) = (Vec::with_capacity(window.keys.len()), 0);
    for key in &window.keys {
        let id = match key.strip_prefix(WORDS) {
            Some(sequence) => format!("jmdict:{sequence}"),
            None => key.replacen(CHARACTERS, "kanjidic:", 1),
        };
        let id = Dot::parse(&id).map_err(|error| error.to_string())?;
        links += links::count(&id, lookup)?;
        if !items.is_empty() && links > LIST_LINKS {
            break;
        }
        items.push(links::brief(&id, lookup)?);
    }
    let next = if items.len() < window.keys.len() {
        items
            .len()
            .checked_sub(1)
            .map(|last| window.keys[last].clone())
    } else {
        window
            .next
            .or((!in_characters && characters > 0).then(|| CHARACTERS.to_owned()))
    };
    Ok(LinksPage {
        items,
        bridges: Vec::new(),
        next,
        total: Some(words + characters),
    })
}

fn main<'a>(item: &'a Item, ability: &str) -> Option<&'a LinkEnd> {
    item.main.get(&format!("{}:{ability}", super::PACKAGE))
}

/// What is shown at one end of the link that stands for an ability.
fn shown<'a>(item: &'a Item, ability: &str, end: &str) -> Option<&'a str> {
    let main = main(item, ability)?;
    let link = item.links.iter().find(|link| link.link == main.link)?;
    let end = link.ends.get(&End::parse(end).ok()?)?;
    Some(&end.shown.first()?.v)
}

/// An item near another one: how they are near, the ability it touches, and the sound or form
/// they share.
type Near = (String, &'static str, &'static str, Option<String>);

/// As many likely mix-ups of each kind fit on the first page, whatever they carry.
const TAKEN_FOR: usize = 3;
/// The place in the list after the likely mix-ups, which come before every name.
const REST: &str = "alike";

/// A word this one is likely taken for, by how it is written or by how it sounds.
#[derive(Deserialize)]
struct Alike {
    #[serde(default)]
    looks: Vec<(String, f64)>,
    #[serde(default)]
    sounds: Vec<(String, f64)>,
}

/// The words a word is likely taken for, the likeliest first, with how likely that is and the
/// ability it touches. They are worked out when the dictionary is prepared, and never share a
/// meaning with it.
fn mixed_up_with(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<(Dot, f64, &'static str)>, String> {
    let sequence = item.as_str().trim_start_matches("jmdict:");
    let Some(found) = lookup(&format!("alike/{sequence}"))? else {
        return Ok(Vec::new());
    };
    let found = Alike::deserialize(found.as_ref()).map_err(|error| error.to_string())?;
    let looks = found
        .looks
        .into_iter()
        .take(TAKEN_FOR)
        .map(|found| (found, "meaning"));
    let sounds = found
        .sounds
        .into_iter()
        .take(TAKEN_FOR)
        .map(|found| (found, "listening"));
    let each = looks.chain(sounds).map(|((sequence, likely), ability)| {
        let word = Dot::parse(&format!("jmdict:{sequence}")).map_err(|error| error.to_string())?;
        Ok((word, likely, ability))
    });
    let mut found = each.collect::<Result<Vec<_>, String>>()?;
    found.sort_by(|one, other| other.1.total_cmp(&one.1));
    Ok(found)
}

/// Words a word is likely taken for, on the first page. Then words that sound or look the same,
/// and the characters a word is written with: they can help, but how much was never measured.
fn around(
    item: &Dot,
    after: Option<&str>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<LinksPage, String> {
    let center = links::inspect(item, &[], &[], lookup)?;
    let mut near = BTreeSet::<Near>::new();
    if item.as_str().starts_with("jmdict:") {
        for (kind, ability, end) in [
            ("same-sound", "listening", "sound"),
            ("same-form", "meaning", "form"),
        ] {
            let Some(text) = shown(&center, ability, end) else {
                continue;
            };
            if let Some(found) = lookup(&format!("form/{text}"))? {
                let found = Vec::<Candidate>::deserialize(found.as_ref())
                    .map_err(|error| error.to_string())?;
                let others = found.into_iter().filter(|other| other.id != item.as_str());
                near.extend(others.map(|other| (other.id, kind, ability, Some(text.to_owned()))));
            }
        }
        for character in shown(&center, "meaning", "form")
            .unwrap_or_default()
            .chars()
        {
            let point = format!("{:x}", u32::from(character));
            if lookup(&format!("{CHARACTERS}{point}"))?.is_some() {
                near.insert((format!("kanjidic:{point}"), "written-with", "meaning", None));
            }
        }
    }
    let taken_for = mixed_up_with(item, lookup)?;
    let name = |(id, kind, ..): &Near| format!("{id} {kind}");
    let mut rest = near
        .iter()
        .filter(|(id, ..)| !taken_for.iter().any(|(other, ..)| other.as_str() == id))
        .filter(|near| after.is_none_or(|after| name(near).as_str() > after))
        .peekable();
    let mut links = 0;
    let (mut items, mut bridges, mut last) = (Vec::<Item>::new(), Vec::new(), None);
    for (id, likely, ability) in taken_for.iter().filter(|_| after.is_none()) {
        // One that sounds exactly the same is looked at through that sound, as below.
        let exact = near.iter().find(|(other, _, touched, shared)| {
            other == id.as_str() && touched == ability && shared.is_some()
        });
        let (kind, seen) = match exact {
            Some((_, kind, _, Some(text))) if *ability == "listening" => {
                (*kind, vec![links::sound_dot(text)?])
            }
            _ if *ability == "listening" => ("sounds-alike", Vec::new()),
            _ => ("looks-alike", Vec::new()),
        };
        let other = links::inspect(id, &seen, &[], lookup)?;
        if let (Some(from), Some(to)) = (main(&center, ability), main(&other, ability)) {
            // The learner's card can be about another meaning than the usual one.
            let usual = center.links.iter().find(|link| link.link == from.link);
            let same_kind = |link: &&ItemLink| usual.is_some_and(|usual| usual.kind == link.kind);
            let every = center.links.iter().filter(same_kind).take(MEANINGS);
            bridges.extend(every.map(|link| Bridge {
                kind: kind.into(),
                from: LinkEnd {
                    link: link.link.clone(),
                    end: from.end.clone(),
                },
                to: to.clone(),
                helps: None,
                confuses: Some(*likely),
            }));
        }
        links += other.links.len();
        if !items.iter().any(|item| item.item == *id) {
            items.push(other);
        }
        last = Some(REST.to_owned());
    }
    while links < PAGE_LINKS && items.len() < PAGE {
        let Some(near) = rest.next() else {
            break;
        };
        let (id, kind, ability, shared) = near;
        let id = Dot::parse(id).map_err(|error| error.to_string())?;
        // Looked at through what they share, not through its most usual sound.
        let seen = match shared {
            Some(text) if *ability == "listening" => vec![links::sound_dot(text)?],
            Some(text) => vec![links::form_dot(text)?],
            None => Vec::new(),
        };
        let other = links::inspect(&id, &seen, &[], lookup)?;
        if let (Some(from), Some(to)) = (main(&center, ability), main(&other, ability)) {
            bridges.push(Bridge {
                kind: (*kind).into(),
                from: from.clone(),
                to: to.clone(),
                helps: None,
                confuses: None,
            });
        }
        links += other.links.len();
        if !items.iter().any(|item| item.item == id) {
            items.push(other);
        }
        last = Some(name(near));
    }
    let next = rest.peek().and(last);
    Ok(LinksPage {
        items,
        bridges,
        next,
        total: None,
    })
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
