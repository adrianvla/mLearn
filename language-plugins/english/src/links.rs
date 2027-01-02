//! The links of an English word: from its written form and from its sound to each meaning.
//! WordNet gives no pronunciation, so nothing links a form to its sound.
use super::{PACKAGE, catalog, grammar};
use mlearn_core::{
    Example,
    history::{Dot, LinkEnd},
    package::{
        Ability, Channel, EndKind, Heard, Item, ItemLink, LinkKind, Listed, Situation, Unit,
    },
};
use mlearn_language_sdk::{
    CallError, NoAnswer,
    links::{self as shared, SOUND, TEXT, end},
    serde_json::{self, Value},
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const NAME: &str = "en";
/// The writing of everything in English, the meanings of WordNet too.
pub(super) const WRITING: &str = "en";
const WORD: &str = "wordnet:";
const ATTRIBUTION: &str = "Princeton WordNet 3.0";

pub(super) fn channels() -> Vec<Channel> {
    [
        (TEXT, "Text", Unit::Text, Heard::Written),
        (SOUND, "Sound", Unit::Time, Heard::Sound),
    ]
    .map(|(id, label, unit, heard)| Channel {
        id: id.into(),
        label: label.into(),
        unit,
        heard: Some(heard),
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

/// WordNet's letters for its parts of speech. A satellite adjective has a letter of its own.
const CLASSES: [&str; 5] = ["n", "v", "a", "s", "r"];

/// A word as one part of speech, such as "walk" as a verb. An inflected form proves that much, and
/// never which meaning it has.
pub(super) fn class_hint(item: &Dot, class: &str) -> String {
    format!("class/{}/{class}", item.as_str().trim_start_matches(WORD))
}

/// What a learner reads for a part of speech. Scopes keep WordNet's own name.
fn part_of_speech(name: &str) -> &str {
    match name {
        "adj" => "adjective",
        "adv" => "adverb",
        name => name,
    }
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

/// Some words have more than seventy meanings. One answer names this many.
pub(super) const MEANINGS: usize = 24;

/// A sentence of WordNet, with the places of each word of the meaning that stands in it.
#[derive(Deserialize)]
struct Sentence {
    text: String,
    means: Option<String>,
    by: Option<String>,
    at: BTreeMap<String, Vec<(u32, u32)>>,
}

/// A meaning as `prepare-wordnet.py` writes it.
#[derive(Deserialize)]
struct Record {
    pos: String,
    means: String,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    examples: Vec<Sentence>,
    #[serde(default)]
    notes: Vec<String>,
}

pub(super) struct Meaning {
    /// Part of speech and number in WordNet 3.0, which never changes.
    id: String,
    form: String,
    group: String,
    text: String,
    examples: Vec<Example>,
    notes: Vec<String>,
    words: Vec<String>,
}

/// The most frequent meanings, after the ones that were just met, and whether there are more.
/// Whether this release still has the word. A name of another kind is left to `inspect`.
pub(super) fn exists(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<bool, String> {
    match item.as_str().strip_prefix(WORD) {
        Some(word) => Ok(lookup(&format!("lemma/{word}"))?.is_some()),
        None => Ok(true),
    }
}

pub(super) fn meanings(
    item: &Dot,
    seen: &[Dot],
    hints: &[String],
    limit: usize,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<(Vec<Meaning>, bool), CallError> {
    let word = item.as_str().strip_prefix(WORD);
    let word = word.ok_or("Unknown English item")?;
    let senses = lookup(&format!("lemma/{word}"))?.ok_or(NoAnswer::NoEntry)?;
    let senses = senses.as_array().ok_or("Not a list of senses")?;
    let mut classes = Vec::new();
    if !hints.is_empty() {
        let is_hinted = |class: &&str| hints.contains(&class_hint(item, class));
        classes.extend(CLASSES.into_iter().filter(is_hinted));
    }
    let mut found = Vec::with_capacity(senses.len());
    // Dozens of meanings are written in one or two ways.
    let mut forms = BTreeMap::new();
    for sense in senses {
        let sense = sense.as_str().ok_or("Not a sense")?;
        let parts: Vec<_> = sense.splitn(4, ':').collect();
        let [_, tag, number, form] = parts[..] else {
            return Err("Not a sense".into());
        };
        let form = form.replace('_', " ");
        let met = seen.iter().any(|dot| dot.as_str().ends_with(number))
            && seen.contains(&shared::dot(NAME, &["sense", &format!("{tag}{number}")])?);
        let mut fits = false;
        if !seen.is_empty() && !met && (classes.is_empty() || classes.contains(&tag)) {
            fits = match forms.get(&form) {
                Some(met) => *met,
                None => {
                    let met = seen.contains(&form_dot(&form)?) || seen.contains(&sound_dot(&form)?);
                    forms.insert(form.clone(), met);
                    met
                }
            };
        }
        // A meaning that was met itself comes before those that only fit the form.
        found.push(((!met, !fits), tag, number, form));
    }
    found.sort_by_key(|(order, ..)| *order);
    let more = found.len() > limit;
    let mut out = Vec::with_capacity(found.len().min(limit));
    for (_, tag, number, form) in found.into_iter().take(limit) {
        let record = lookup(&format!("sense/{tag}:{number}"))?.ok_or("A sense is missing")?;
        let record: Record = serde_json::from_value(record).map_err(|error| error.to_string())?;
        // An example that only has another word of this meaning shows how to use that one.
        let own = |mut sentence: Sentence| {
            let word = sentence.at.remove(&form.replace(' ', "_"))?;
            let Sentence {
                text, means, by, ..
            } = sentence;
            Some(Example {
                text,
                word,
                means,
                by,
            })
        };
        out.push(Meaning {
            id: format!("{tag}{number}"),
            examples: record.examples.into_iter().filter_map(own).collect(),
            form,
            group: record.pos,
            text: record.means,
            notes: record.notes,
            words: record.words,
        });
    }
    Ok((out, more))
}

impl Meaning {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn dot(&self) -> Result<Dot, String> {
        shared::dot(NAME, &["sense", &self.id])
    }

    /// Its meaning end in the link of the written word.
    pub(super) fn end(&self) -> Result<LinkEnd, String> {
        written(&self.form, &self.id)
    }
}

fn written(form: &str, sense: &str) -> Result<LinkEnd, String> {
    let link = shared::name(NAME, &["written", form, sense]);
    LinkEnd::parse(&format!("{link}>sense")).map_err(|error| error.to_string())
}

fn word_links(meanings: &[Meaning], seen: &[Dot]) -> Result<Vec<ItemLink>, String> {
    let mut links = Vec::with_capacity(meanings.len() * 2);
    for meaning in meanings {
        let sense = shared::dot(NAME, &["sense", &meaning.id])?;
        let text = shared::written(WRITING, TEXT, &meaning.text);
        for (kind, from, dot, channel) in [
            ("written", "form", form_dot(&meaning.form)?, TEXT),
            ("heard", "sound", sound_dot(&meaning.form)?, SOUND),
        ] {
            let seen = seen.contains(&dot);
            let ends = [
                (from, dot, shared::written(WRITING, channel, &meaning.form)),
                ("sense", sense.clone(), text.clone()),
            ];
            let parts = [kind, &meaning.form, &meaning.id];
            let group = Some(part_of_speech(&meaning.group).to_owned());
            links.push((!seen, shared::link(NAME, &parts, kind, ends, group)?));
        }
    }
    // The form that was just met comes first, such as "May" before "may".
    links.sort_by_key(|(other, _)| *other);
    Ok(links.into_iter().map(|(_, link)| link).collect())
}

/// How many links a word is shown with. The most common words have by far the most.
pub(super) fn count(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<usize, String> {
    let Some(word) = item.as_str().strip_prefix(WORD) else {
        return Ok(1);
    };
    let senses = lookup(&format!("lemma/{word}"))?;
    let senses = senses
        .as_ref()
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    Ok(senses.min(MEANINGS) * 2)
}

/// One word, or the grammar unit of this package.
pub(super) fn inspect(
    item: &Dot,
    seen: &[Dot],
    hints: &[String],
    limit: usize,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Item, CallError> {
    build(item, seen, hints, limit, false, lookup)
}

/// What a list shows of a word: its title and its first meaning. It names the main links; the
/// full entry explains them.
pub(super) fn brief(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Item, CallError> {
    let mut item = build(item, &[], &[], MEANINGS, true, lookup)?;
    item.more |= !item.links.is_empty();
    item.links.clear();
    Ok(item)
}

fn build(
    item: &Dot,
    seen: &[Dot],
    hints: &[String],
    limit: usize,
    brief: bool,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Item, CallError> {
    if item.as_str() == grammar::TARGET {
        return Ok(grammar::item()?);
    }
    let (meanings, more) = meanings(item, seen, hints, limit, lookup)?;
    let first = meanings.first().ok_or("A word has no sense")?;
    // The groups of a list come from every meaning, its links from the first one.
    let told = if brief { &meanings[..1] } else { &meanings[..] };
    let links = word_links(told, seen)?;
    let groups: BTreeSet<_> = meanings
        .iter()
        .map(|meaning| meaning.group.as_str())
        .collect();
    let main = shared::main_links(&links, &abilities()?)
        .into_iter()
        .collect();
    let unasked = shared::unasked(&links, &main, &[], &super::calls::visible);
    let word = item.as_str().trim_start_matches(WORD);
    let per_million = lookup(&format!("frequency/{word}"))?.and_then(|value| value.as_f64());
    Ok(Item {
        item: item.clone(),
        label: groups
            .iter()
            .map(|group| part_of_speech(group))
            .collect::<Vec<_>>()
            .join(", "),
        shown: shared::written(WRITING, TEXT, &first.form),
        main,
        links,
        more: more || told.len() < meanings.len(),
        listed: Some(Listed {
            kind: format!("{PACKAGE}:word"),
            scopes: groups
                .iter()
                .map(|group| catalog::scope_id(group))
                .collect(),
            levels: Vec::new(),
            unasked,
        }),
        senses: told
            .iter()
            .map(|meaning| {
                Ok(mlearn_core::Meaning {
                    dot: shared::dot(NAME, &["sense", &meaning.id])?,
                    heading: part_of_speech(&meaning.group).to_owned(),
                    labels: Vec::new(),
                    texts: vec![meaning.text.clone()],
                    examples: meaning.examples.clone(),
                    notes: meaning.notes.clone(),
                    language: WRITING.to_owned(),
                    from: None,
                })
            })
            .collect::<Result<_, String>>()?,
        presentation: None,
        facts: Vec::new(),
        // WordNet has no endings, and lists a form only where it is a word too, such as "men".
        not_studied: false,
        per_million,
        attribution: ATTRIBUTION.into(),
    })
}

/// A meaning that two words share, and how it is written with each of them.
pub(super) struct Shared {
    id: String,
    from: String,
    to: String,
}

impl Shared {
    /// Its meaning end in the link of the first word and in the one of the other.
    pub(super) fn ends(&self) -> Result<(LinkEnd, LinkEnd), String> {
        Ok((written(&self.from, &self.id)?, written(&self.to, &self.id)?))
    }

    pub(super) fn sense(&self) -> Result<Dot, String> {
        shared::dot(NAME, &["sense", &self.id])
    }
}

/// The words this one is likely taken for, the likeliest first, and how likely that is. They are
/// worked out when the dictionary is prepared, and never share a meaning with it.
pub(super) fn mixed_up_with(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<(Dot, f64)>, String> {
    let word = item.as_str().trim_start_matches(WORD);
    let found = lookup(&format!("alike/{word}"))?.unwrap_or_default();
    let found = found.as_array().into_iter().flatten().map(|pair| {
        let (word, likely) = pair[0]
            .as_str()
            .zip(pair[1].as_f64())
            .ok_or("Not a similar word")?;
        let word = Dot::parse(&format!("{WORD}{word}")).map_err(|error| error.to_string())?;
        Ok((word, likely))
    });
    found.collect()
}

/// The words after this place in the list that have a meaning of this one. The most common words
/// have hundreds, so nothing is built for them yet.
pub(super) fn same_meaning(
    item: &Dot,
    meanings: &[Meaning],
    after: Option<&str>,
) -> BTreeMap<String, Vec<Shared>> {
    let mut out = BTreeMap::<_, Vec<_>>::new();
    for meaning in meanings {
        for other in &meaning.words {
            let name = format!("{WORD}{}", other.to_lowercase());
            if name != item.as_str() && after.is_none_or(|after| name.as_str() > after) {
                out.entry(name).or_default().push(Shared {
                    id: meaning.id.clone(),
                    from: meaning.form.clone(),
                    to: other.replace('_', " "),
                });
            }
        }
    }
    out
}
