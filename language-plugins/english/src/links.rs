//! The links of an English word: from its written form and from its sound to each meaning.
//! WordNet gives no pronunciation, so nothing links a form to its sound.
use super::{PACKAGE, catalog, grammar};
use mlearn_core::{
    LexicalSense,
    history::{Dot, LinkEnd},
    package::{Ability, Channel, EndKind, Item, ItemLink, LinkKind, Listed, Situation, Unit},
};
use mlearn_language_sdk::{
    links::{self as shared, SOUND, TEXT, end, shown},
    serde_json::Value,
};
use std::collections::BTreeSet;

pub(super) const NAME: &str = "en";
const WORD: &str = "wordnet:";
const ATTRIBUTION: &str = "Princeton WordNet 3.0";

pub(super) fn channels() -> Vec<Channel> {
    [(TEXT, "Text", Unit::Text), (SOUND, "Sound", Unit::Time)]
        .map(|(id, label, unit)| Channel {
            id: id.into(),
            label: label.into(),
            unit,
        })
        .into()
}

pub(super) fn kinds() -> Result<Vec<LinkKind>, String> {
    let sense = ("sense", "Meaning");
    [
        (
            "written",
            "Written form and meaning",
            ("form", "Written form"),
            sense,
        ),
        ("heard", "Sound and meaning", ("sound", "Sound"), sense),
        (
            "grammar",
            "Construction and meaning",
            ("form", "Formation"),
            sense,
        ),
    ]
    .into_iter()
    .map(|(id, label, first, second)| {
        let ends = [first, second].map(|(name, label)| {
            end(name).map(|end| EndKind {
                end,
                label: label.into(),
            })
        });
        Ok(LinkKind {
            id: id.into(),
            label: label.into(),
            ends: ends.into_iter().collect::<Result<_, String>>()?,
        })
    })
    .collect()
}

/// The first one colours content.
pub(super) fn abilities() -> Result<Vec<Ability>, String> {
    [
        ("meaning", "Meaning", "written", "sense"),
        ("spelling", "Written form", "written", "form"),
        ("listening", "Listening", "heard", "sense"),
        ("speaking", "Speaking", "heard", "sound"),
        ("grammar-form", "Grammar formation", "grammar", "form"),
        ("grammar-meaning", "Grammar contrast", "grammar", "sense"),
    ]
    .into_iter()
    .map(|(id, label, kind, asked)| {
        Ok(Ability {
            id: format!("{PACKAGE}:{id}"),
            label: label.into(),
            kind: kind.into(),
            end: end(asked)?,
        })
    })
    .collect()
}

pub(super) fn situations() -> Vec<Situation> {
    [
        ("read", "Read", "meaning"),
        ("listen", "Listen", "listening"),
        ("speak", "Speak", "speaking"),
        ("write", "Write", "spelling"),
    ]
    .map(|(id, label, ability)| Situation {
        id: format!("{PACKAGE}:{id}"),
        label: label.into(),
        ways: vec![vec![format!("{PACKAGE}:{ability}")]],
    })
    .into()
}

pub(super) fn form_dot(form: &str) -> Result<Dot, String> {
    shared::dot(NAME, &["form", form])
}

pub(super) fn sound_dot(form: &str) -> Result<Dot, String> {
    shared::dot(NAME, &["sound", form])
}

/// The word a dictionary sense belongs to, and the form it is written in there.
pub(super) fn word_of(sense: &str) -> Result<(Dot, String), String> {
    let form = sense.splitn(4, ':').nth(3).ok_or("Not a sense")?;
    let word = Dot::parse(&format!("{WORD}{}", form.to_lowercase()));
    Ok((
        word.map_err(|error| error.to_string())?,
        form.replace('_', " "),
    ))
}

/// The definition without its example sentences, which often contain the word itself.
fn plain(definition: &str) -> &str {
    let end = definition.find("; \"").unwrap_or(definition.len());
    definition[..end].trim()
}

/// Some words have more than seventy meanings. One answer names this many.
const MEANINGS: usize = 24;

struct Meaning {
    /// Part of speech and number in WordNet 3.0, which never changes.
    id: String,
    form: String,
    group: String,
    definition: String,
    words: Vec<String>,
}

/// The most frequent meanings, after the ones that were just met, and whether there are more.
fn meanings(
    word: &str,
    seen: &[Dot],
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<(Vec<Meaning>, bool), String> {
    let senses = lookup(&format!("lemma/{word}"))?.ok_or("This dictionary has no such word")?;
    let senses = senses.as_array().ok_or("Not a list of senses")?;
    let mut found = Vec::with_capacity(senses.len());
    for sense in senses {
        let sense = sense.as_str().ok_or("Not a sense")?;
        let parts: Vec<_> = sense.splitn(4, ':').collect();
        let [_, tag, number, form] = parts[..] else {
            return Err("Not a sense".into());
        };
        let form = form.replace('_', " ");
        let met = !seen.is_empty()
            && (seen.contains(&shared::dot(NAME, &["sense", &format!("{tag}{number}")])?)
                || seen.contains(&form_dot(&form)?)
                || seen.contains(&sound_dot(&form)?));
        found.push((!met, tag, number, form));
    }
    found.sort_by_key(|(other, ..)| *other);
    let more = found.len() > MEANINGS;
    let mut out = Vec::with_capacity(found.len().min(MEANINGS));
    for (_, tag, number, form) in found.into_iter().take(MEANINGS) {
        let record = lookup(&format!("sense/{tag}:{number}"))?.ok_or("A sense is missing")?;
        let text = |key: &str| record[key].as_str().map(str::to_owned);
        let words = record["words"].as_array().into_iter().flatten();
        out.push(Meaning {
            id: format!("{tag}{number}"),
            form,
            group: text("pos").ok_or("A sense has no part of speech")?,
            definition: text("definition").ok_or("A sense has no definition")?,
            words: words
                .filter_map(|word| word.as_str().map(str::to_owned))
                .collect(),
        });
    }
    Ok((out, more))
}

fn word_links(meanings: &[Meaning], seen: &[Dot]) -> Result<Vec<ItemLink>, String> {
    let mut links = Vec::with_capacity(meanings.len() * 2);
    for meaning in meanings {
        let sense = shared::dot(NAME, &["sense", &meaning.id])?;
        let text = shown(TEXT, plain(&meaning.definition));
        for (kind, from, dot, channel) in [
            ("written", "form", form_dot(&meaning.form)?, TEXT),
            ("heard", "sound", sound_dot(&meaning.form)?, SOUND),
        ] {
            let seen = seen.contains(&dot);
            let ends = [
                (from, dot, shown(channel, &meaning.form)),
                ("sense", sense.clone(), text.clone()),
            ];
            let parts = [kind, &meaning.form, &meaning.id];
            let group = Some(meaning.group.clone());
            links.push((!seen, shared::link(NAME, &parts, kind, ends, group)?));
        }
    }
    // The form that was just met comes first, such as "May" before "may".
    links.sort_by_key(|(other, _)| *other);
    Ok(links.into_iter().map(|(_, link)| link).collect())
}

/// One word, or the grammar unit of this package.
pub(super) fn inspect(
    item: &Dot,
    seen: &[Dot],
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Item, String> {
    if item.as_str() == grammar::TARGET {
        return grammar::item();
    }
    let word = item
        .as_str()
        .strip_prefix(WORD)
        .ok_or("Unknown English item")?;
    let (meanings, more) = meanings(word, seen, lookup)?;
    let first = meanings.first().ok_or("A word has no sense")?;
    let links = word_links(&meanings, seen)?;
    let groups: BTreeSet<_> = meanings
        .iter()
        .map(|meaning| meaning.group.as_str())
        .collect();
    let main = shared::main_links(&links, &abilities()?);
    Ok(Item {
        item: item.clone(),
        label: groups.iter().copied().collect::<Vec<_>>().join(", "),
        shown: shown(TEXT, &first.form),
        main: main.into_iter().collect(),
        links,
        more,
        listed: Some(Listed {
            kind: format!("{PACKAGE}:word"),
            scopes: groups
                .iter()
                .map(|group| catalog::scope_id(group))
                .collect(),
            levels: Vec::new(),
        }),
        senses: meanings
            .iter()
            .map(|meaning| LexicalSense {
                heading: meaning.group.clone(),
                labels: Vec::new(),
                definitions: vec![meaning.definition.clone()],
                notes: Vec::new(),
            })
            .collect(),
        presentation: None,
        attribution: ATTRIBUTION.into(),
    })
}

/// Other words with a meaning of this one, each with the two links that share it.
pub(super) fn same_meaning(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<(Dot, LinkEnd, LinkEnd)>, String> {
    let Some(word) = item.as_str().strip_prefix(WORD) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for meaning in meanings(word, &[], lookup)?.0 {
        let end = |form: &str| {
            let link = shared::name(NAME, &["written", form, &meaning.id]);
            LinkEnd::parse(&format!("{link}>sense")).map_err(|error| error.to_string())
        };
        for other in &meaning.words {
            let (other, form) = word_of(&format!("wn30:::{other}"))?;
            if other != *item {
                out.push((other, end(&meaning.form)?, end(&form)?));
            }
        }
    }
    Ok(out)
}
