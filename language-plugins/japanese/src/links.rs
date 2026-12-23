//! The links of an entry: from a written form to its sound, from a sound to its melody, and from
//! each of the first two to a meaning. Every spelling keeps its own links.
use super::{
    characters, inspect_entry, presentation, validate_entry, DictionaryEntry, DictionarySense,
    ATTRIBUTION, PACKAGE,
};
use mlearn_core::{
    history::{Dot, End, EndMeaning, Link, LinkEnd, Shown},
    package::{
        Ability, Channel, EndKind, Item, ItemLink, LinkKind, Listed, OwnContent, Situation, Unit,
        MAX_LINKS,
    },
    CollectionLevelMembership, LexicalEntry,
};
use mlearn_language_sdk::serde_json::{self, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const TEXT: &str = "text";
const SOUND: &str = "sound";
/// The display groups an entry may have before the rest share one.
const OWN_GROUPS: usize = 4;

pub(super) fn channels() -> Vec<Channel> {
    [(TEXT, "Text", Unit::Text), (SOUND, "Sound", Unit::Time)]
        .map(|(id, label, unit)| Channel {
            id: id.into(),
            label: label.into(),
            unit,
        })
        .into()
}

fn end(name: &str) -> Result<End, String> {
    End::parse(name).map_err(|error| error.to_string())
}

pub(super) fn kinds() -> Result<Vec<LinkKind>, String> {
    let kind = |id: &str, label: &str, ends: [(&str, &str); 2]| {
        let ends = ends.map(|(name, label)| {
            end(name).map(|end| EndKind {
                end,
                label: label.into(),
            })
        });
        Ok::<_, String>(LinkKind {
            id: id.into(),
            label: label.into(),
            ends: ends.into_iter().collect::<Result<_, String>>()?,
        })
    };
    let form = ("form", "Written form");
    let sound = ("sound", "Reading");
    let sense = ("sense", "Meaning");
    Ok(vec![
        kind("reading", "Written form and reading", [form, sound])?,
        kind("melody", "Reading and melody", [sound, ("tune", "Melody")])?,
        kind("written", "Written form and meaning", [form, sense])?,
        kind("heard", "Sound and meaning", [sound, sense])?,
    ])
}

/// The first one colours content.
pub(super) fn abilities() -> Result<Vec<Ability>, String> {
    [
        ("meaning", "Meaning", "written", "sense"),
        ("reading", "Reading", "reading", "sound"),
        ("spelling", "Written form", "written", "form"),
        ("listening", "Listening", "heard", "sense"),
        ("speaking", "Speaking", "heard", "sound"),
        ("melody", "Melody", "melody", "tune"),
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
        ("read", "Read", vec!["meaning"]),
        ("read-aloud", "Read aloud", vec!["reading", "melody"]),
        ("listen", "Listen", vec!["listening"]),
        ("speak", "Speak", vec!["speaking", "melody"]),
        ("write", "Write", vec!["spelling"]),
    ]
    .into_iter()
    .map(|(id, label, way)| Situation {
        id: format!("{PACKAGE}:{id}"),
        label: label.into(),
        ways: vec![way.iter().map(|name| format!("{PACKAGE}:{name}")).collect()],
    })
    .collect()
}

/// A name of several parts. The signs that separate parts, or that the core reserves, are escaped.
fn name(parts: &[&str]) -> String {
    let escaped = parts.iter().map(|part| {
        part.replace('%', "%25")
            .replace('/', "%2F")
            .replace('>', "%3E")
            .replace('#', "%23")
    });
    format!("ja:{}", escaped.collect::<Vec<_>>().join("/"))
}

fn dot(parts: &[&str]) -> Result<Dot, String> {
    Dot::parse(&name(parts)).map_err(|error| error.to_string())
}

pub(super) fn form_dot(form: &str) -> Result<Dot, String> {
    dot(&["form", form])
}

pub(super) fn sound_dot(sound: &str) -> Result<Dot, String> {
    dot(&["sound", sound])
}

fn shown(channel: &str, value: &str) -> Vec<Shown> {
    vec![Shown {
        ch: channel.into(),
        v: value.into(),
        span: None,
    }]
}

/// The dictionary gives a meaning no name of its own, only a position that moves. Its content
/// names it, so another meaning never inherits the learner's history.
fn meaning_id(pos: &[String], glosses: &[String]) -> String {
    let content = format!("{}\0{}", pos.join("\n"), glosses.join("\n"));
    let mut id = format!("{:x}", Sha256::digest(content));
    id.truncate(12);
    id
}

struct Ends {
    form: Option<(Dot, String)>,
    sound: Option<(Dot, String)>,
}

fn link(
    parts: &[&str],
    kind: &str,
    ends: [(&str, Dot, Vec<Shown>); 2],
    group: Option<String>,
) -> Result<ItemLink, String> {
    let ends = ends.map(|(name, dot, shown)| Ok((end(name)?, EndMeaning { dot, shown })));
    Ok(ItemLink {
        link: Link::parse(&name(parts)).map_err(|error| error.to_string())?,
        kind: kind.into(),
        ends: ends
            .into_iter()
            .collect::<Result<BTreeMap<_, _>, String>>()?,
        group,
        place: None,
        same_as: Vec::new(),
        split_from: Vec::new(),
    })
}

fn meaning_link(
    owner: &str,
    ends: Ends,
    (id, glosses): (&str, &[String]),
    group: Option<String>,
) -> Result<ItemLink, String> {
    let sense = dot(&["sense", owner, id])?;
    let text = shown(
        TEXT,
        &glosses
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("; "),
    );
    match (ends.form, ends.sound) {
        (Some((dot, form)), None) => link(
            &["written", owner, &form, id],
            "written",
            [("form", dot, shown(TEXT, &form)), ("sense", sense, text)],
            group,
        ),
        (None, Some((dot, sound))) => link(
            &["heard", owner, &sound, id],
            "heard",
            [("sound", dot, shown(SOUND, &sound)), ("sense", sense, text)],
            group,
        ),
        _ => Err("A meaning belongs to one form or one sound".into()),
    }
}

/// The learner's own card. Its links are named by the card and not by its text, so an edited
/// card keeps its history. The order is the one of the abilities.
pub(super) fn own(own: &OwnContent) -> Result<(Vec<ItemLink>, Vec<LinkEnd>), String> {
    let end_of = |name: &str, channel: &str, text: &str| -> Result<_, String> {
        Ok((dot(&["own", &own.id, name])?, shown(channel, text.trim())))
    };
    let given = |text: &str| !text.trim().is_empty();
    let spoken = if given(&own.reading) {
        &own.reading
    } else {
        &own.phrase
    };
    let form = end_of("form", TEXT, &own.phrase)?;
    let sound = end_of("sound", SOUND, spoken)?;
    let sense = end_of("sense", TEXT, &own.meaning)?;
    let (written, read) = (given(&own.phrase), given(&own.reading));
    let mut all = Vec::new();
    for (kind, there, first, second) in [
        (
            "written",
            written && given(&own.meaning),
            ("form", &form),
            ("sense", &sense),
        ),
        (
            "reading",
            written && read,
            ("form", &form),
            ("sound", &sound),
        ),
        (
            "heard",
            given(spoken) && given(&own.meaning),
            ("sound", &sound),
            ("sense", &sense),
        ),
    ] {
        if there {
            let ends =
                [first, second].map(|(name, (dot, shown))| (name, dot.clone(), shown.clone()));
            all.push(link(&["own", &own.id, kind], kind, ends, None)?);
        }
    }
    let mut main = Vec::new();
    for ability in abilities()? {
        let link = all.iter().find(|link| link.kind == ability.kind);
        main.extend(link.map(|link| LinkEnd {
            link: link.link.clone(),
            end: ability.end,
        }));
    }
    Ok((all, main))
}

/// Shows a meaning in the learner's own words. The link keeps its name.
pub(super) fn reword_meaning(link: &mut ItemLink, words: &str) -> Result<(), String> {
    if let Some(sense) = link.ends.get_mut(&end("sense")?) {
        sense.shown = shown(TEXT, words);
    }
    Ok(())
}

/// "esp. 遭う when in kanji": this meaning is not written with the other spellings.
fn only_form(sense: &DictionarySense) -> Option<&str> {
    sense
        .notes
        .iter()
        .find_map(|note| note.strip_prefix("esp. ")?.strip_suffix(" when in kanji"))
}

fn written_with(sense: &DictionarySense, form: &str, is_sound: bool) -> bool {
    if is_sound {
        return sense.readings.is_empty() || sense.readings.iter().any(|reading| reading == form);
    }
    (sense.forms.is_empty() || sense.forms.iter().any(|allowed| allowed == form))
        && only_form(sense).is_none_or(|only| only == form)
}

/// Links in the order a learner meets them, and whether something was left out.
struct Links {
    all: Vec<ItemLink>,
    more: bool,
}

fn word_links(
    entry: &DictionaryEntry,
    seen: &[Dot],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Links, String> {
    let owner = entry.target_id.trim_start_matches("jmdict:");
    let mut more = false;
    let mut wanted = |text: &String, dot: &Dot| {
        let keep = seen.contains(dot) || !entry.rare.contains(text);
        more |= !keep;
        keep
    };
    let (mut forms, mut sounds) = (Vec::new(), Vec::new());
    for variant in &entry.variants {
        let sound = sound_dot(&variant.reading)?;
        if !sounds.iter().any(|(dot, _)| *dot == sound) && wanted(&variant.reading, &sound) {
            sounds.push((sound, variant.reading.clone()));
        }
        let form = form_dot(&variant.written)?;
        if variant.written != variant.reading
            && !forms.iter().any(|(dot, _)| *dot == form)
            && wanted(&variant.written, &form)
        {
            forms.push((form, variant.written.clone()));
        }
    }
    // A spelling in kana is a form of its own only where the word is really written that way.
    let kana = entry.senses.iter().any(|sense| sense.kana) || forms.is_empty();
    for (_, sound) in &sounds {
        let form = form_dot(sound)?;
        if kana || seen.contains(&form) {
            forms.push((form, sound.clone()));
        }
    }
    let usual = |text: &String| (*text != entry.headword, entry.rare.contains(text));
    forms.sort_by_key(|(dot, text)| (!seen.contains(dot), usual(text)));
    sounds.sort_by_key(|(dot, _)| !seen.contains(dot));

    let mut all = Vec::new();
    for (form_dot, form) in &forms {
        for (sound_dot, sound) in &sounds {
            let belongs = |variant: &super::DictionaryVariant| {
                variant.written == *form && variant.reading == *sound
            };
            if form != sound && entry.variants.iter().any(belongs) {
                all.push(link(
                    &["reading", form, sound],
                    "reading",
                    [
                        ("form", form_dot.clone(), shown(TEXT, form)),
                        ("sound", sound_dot.clone(), shown(SOUND, sound)),
                    ],
                    None,
                )?);
            }
        }
    }
    for (sound_dot, sound) in &sounds {
        let mut drops = BTreeSet::new();
        for variant in entry
            .variants
            .iter()
            .filter(|variant| variant.reading == *sound)
        {
            drops.extend(presentation::drops(&variant.written, sound, lookup)?);
        }
        for drop in drops {
            let number = drop.to_string();
            all.push(link(
                &["melody", owner, sound, &number],
                "melody",
                [
                    ("sound", sound_dot.clone(), shown(SOUND, sound)),
                    (
                        "tune",
                        dot(&["tune", sound, &number])?,
                        shown(TEXT, &presentation::marked(sound, drop)),
                    ),
                ],
                None,
            )?);
        }
    }
    let mut groups: Vec<String> = Vec::new();
    for sense in &entry.senses {
        let heading = sense
            .pos
            .first()
            .map_or("", |pos| pos.split(" (").next().unwrap_or(pos));
        if !groups.iter().any(|group| group == heading) {
            groups.push(heading.into());
        }
        let at = groups
            .iter()
            .position(|group| group == heading)
            .unwrap_or_default();
        let group = Some(if at < OWN_GROUPS {
            heading.into()
        } else {
            "Other".to_owned()
        });
        let id = meaning_id(&sense.pos, &sense.glosses);
        let meaning = (id.as_str(), sense.glosses.as_slice());
        // Where kana is usual, it leads, unless another spelling was just seen.
        let mut order: Vec<_> = forms.iter().collect();
        order.sort_by_key(|(dot, form)| {
            let is_kana = sounds.iter().any(|(_, sound)| sound == form);
            (!seen.contains(dot), is_kana != sense.kana)
        });
        for (dot, form) in order {
            if written_with(sense, form, sounds.iter().any(|(_, sound)| sound == form)) {
                let ends = Ends {
                    form: Some((dot.clone(), form.clone())),
                    sound: None,
                };
                all.push(meaning_link(owner, ends, meaning, group.clone())?);
            }
        }
        for (dot, sound) in &sounds {
            if written_with(sense, sound, true) {
                let ends = Ends {
                    form: None,
                    sound: Some((dot.clone(), sound.clone())),
                };
                all.push(meaning_link(owner, ends, meaning, group.clone())?);
            }
        }
    }
    // Two meanings with the same words are one meaning to the learner.
    let mut names = BTreeSet::new();
    all.retain(|link| names.insert(link.link.clone()));
    Ok(Links { all, more })
}

fn listed(kind: &str, scope: &str, levels: BTreeSet<u32>) -> Listed {
    let levels = levels.into_iter().map(|level| {
        let level = presentation::vocabulary_level(level);
        CollectionLevelMembership {
            scale_id: level.scale_id,
            level: level.level,
        }
    });
    Listed {
        kind: format!("{PACKAGE}:{kind}"),
        scopes: vec![format!("{PACKAGE}:{scope}")],
        levels: levels.collect(),
    }
}

fn item(
    entry: LexicalEntry,
    links: Links,
    listed: Listed,
    attribution: &str,
) -> Result<Item, String> {
    let Links { mut all, mut more } = links;
    let mut main = BTreeMap::new();
    for ability in abilities()? {
        if let Some(link) = all.iter().find(|link| link.kind == ability.kind) {
            let link = LinkEnd {
                link: link.link.clone(),
                end: ability.end,
            };
            main.insert(ability.id, link);
        }
    }
    if all.len() > MAX_LINKS {
        let kept: BTreeSet<_> = main.values().map(|main| main.link.clone()).collect();
        all.sort_by_key(|link| !kept.contains(&link.link));
        all.truncate(MAX_LINKS);
        more = true;
    }
    Ok(Item {
        item: Dot::parse(&entry.target_id).map_err(|error| error.to_string())?,
        label: entry.part_of_speech,
        shown: shown(TEXT, &entry.headword),
        links: all,
        main,
        more,
        listed: Some(listed),
        senses: entry.senses.unwrap_or_default(),
        presentation: entry.presentation,
        attribution: attribution.into(),
    })
}

/// One item with its links. `seen` puts the form that was just met first.
pub(super) fn inspect(
    target: &Dot,
    seen: &[Dot],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Item, String> {
    let plain = |key: &str| lookup(key).map(|value| value.map(|value| value.as_ref().clone()));
    let parsed = |value: Value| {
        serde_json::from_value::<LexicalEntry>(value).map_err(|error| error.to_string())
    };
    if target.as_str().starts_with("kanjidic:") {
        let (entry, links) = characters::links(target.as_str(), &plain)?;
        return item(
            parsed(entry)?,
            links_of_character(links)?,
            listed("character", "kanjidic", BTreeSet::new()),
            characters::ATTRIBUTION,
        );
    }
    let sequence = target
        .as_str()
        .strip_prefix("jmdict:")
        .filter(|seq| !seq.is_empty() && seq.len() <= 10 && seq.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("Unknown Japanese item")?;
    let record = plain(&format!("entry/{sequence}"))?.ok_or("This dictionary has no such entry")?;
    let entry = validate_entry(target.as_str(), record.clone())?;
    let links = if target.as_str() == super::SOURCE_METADATA_TARGET {
        Links {
            all: Vec::new(),
            more: false,
        }
    } else {
        word_links(&entry, seen, lookup)?
    };
    let (shown, levels) = inspect_entry(target.as_str(), record, lookup)?;
    let kind = if target.as_str() == super::SOURCE_METADATA_TARGET {
        "source-metadata"
    } else {
        "dictionary-entry"
    };
    item(
        parsed(shown)?,
        links,
        listed(kind, "jmdict", levels),
        ATTRIBUTION,
    )
}

/// What a character is read as and means by itself. It is never the word written with it.
pub(super) struct CharacterFacts {
    pub literal: String,
    pub codepoint: String,
    pub readings: Vec<String>,
    pub meanings: Vec<Vec<String>>,
}

fn links_of_character(facts: CharacterFacts) -> Result<Links, String> {
    let owner = format!("character-{}", facts.codepoint);
    let form = dot(&["character", &facts.codepoint])?;
    let mut all = Vec::new();
    for sound in &facts.readings {
        all.push(link(
            &["reading", &owner, sound],
            "reading",
            [
                ("form", form.clone(), shown(TEXT, &facts.literal)),
                ("sound", sound_dot(sound)?, shown(SOUND, sound)),
            ],
            None,
        )?);
    }
    for glosses in &facts.meanings {
        let id = meaning_id(&[], glosses);
        let ends = Ends {
            form: Some((form.clone(), facts.literal.clone())),
            sound: None,
        };
        all.push(meaning_link(&owner, ends, (&id, glosses), None)?);
    }
    let mut names = BTreeSet::new();
    all.retain(|link| names.insert(link.link.clone()));
    Ok(Links { all, more: false })
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
