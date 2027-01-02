//! The links of an entry: from a written form to its sound, from a sound to its melody, and from
//! each of the first two to a meaning. Every spelling keeps its own links.
use super::{
    characters, hiragana, page, parts, presentation, validate_entry, DictionaryEntry,
    DictionarySense, Page, Title, ATTRIBUTION, PACKAGE,
};
use mlearn_core::{
    history::{Dot, LinkEnd, Shown},
    package::{
        Ability, Channel, EndKind, Heard, Item, ItemLink, LinkKind, Listed, OwnContent, Situation, Unit,
        MAX_LINKS,
    },
    CollectionLevelMembership, Meaning,
};
use mlearn_language_sdk::{
    links::{self as shared, end, shown, written, SOUND, TEXT},
    serde_json::Value,
    CallError, NoAnswer,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The start of every name this package gives.
const NAME: &str = "ja";
/// The writing of everything in Japanese. The meanings of the dictionary are not.
pub(super) const WRITING: &str = "ja";
/// The writing of the meanings.
pub(super) const ENGLISH: &str = "en";
/// An entry with this many links names no further meanings, unless `seen` does.
pub(super) const ENOUGH_LINKS: usize = 96;
/// The display groups an entry may have before the rest share one.
const OWN_GROUPS: usize = 4;

pub(super) fn channels() -> Vec<Channel> {
    [
        (TEXT, "Text", Unit::Text, Heard::Written),
        (SOUND, "Sound", Unit::Time, Heard::Reading),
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

thread_local! {
    static ABILITIES: Result<Rc<[Ability]>, String> = make_abilities().map(Rc::from);
}

/// The first one colours content.
pub(super) fn abilities() -> Result<Rc<[Ability]>, String> {
    ABILITIES.with(Clone::clone)
}

fn make_abilities() -> Result<Vec<Ability>, String> {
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

fn dot(parts: &[&str]) -> Result<Dot, String> {
    shared::dot(NAME, parts)
}

fn link(
    parts: &[&str],
    kind: &str,
    ends: [(&str, Dot, Vec<Shown>); 2],
    group: Option<String>,
) -> Result<ItemLink, String> {
    shared::link(NAME, parts, kind, ends, group)
}

/// The links of the learner's own card, and the one that stands for each ability.
pub(super) fn own(own: &OwnContent) -> Result<(Vec<ItemLink>, Vec<LinkEnd>), String> {
    let kinds = [
        ("written", ["form", "sense"]),
        ("reading", ["form", "sound"]),
        ("heard", ["sound", "sense"]),
    ];
    let links = shared::own_links(NAME, Some(WRITING), own, &kinds)?;
    let main = shared::main_links(&links, &abilities()?);
    Ok((links, main.into_iter().map(|(_, link)| link).collect()))
}

pub(super) fn form_dot(form: &str) -> Result<Dot, String> {
    dot(&["form", form])
}

pub(super) fn sound_dot(sound: &str) -> Result<Dot, String> {
    dot(&["sound", sound])
}

fn number(item: &Dot) -> &str {
    item.as_str().trim_start_matches("jmdict:")
}

/// An entry as a word of one class, such as つまり as an adverb.
pub(super) fn class_hint(item: &Dot, class: &str) -> String {
    format!("class/{}/{class}", number(item))
}

/// An entry in a spelling the dictionary does not have, such as ゐる for いる. It names the entry,
/// because only the text says that they belong together.
pub(super) fn spelled_hint(item: &Dot, form: &str) -> String {
    format!("spelled/{}/{form}", number(item))
}

/// The form that was met decides what an entry is called.
fn title(
    target: &Dot,
    entry: &DictionaryEntry,
    seen: &[Dot],
    hints: &[String],
) -> Result<Title, String> {
    let forms = || entry.variants.iter().map(|variant| &variant.written);
    // A rare spelling is not what a word is called, unless it was just met.
    let is_usual = |form: &&String| !entry.rare.contains(form);
    let mut usual = Some(&entry.headword).filter(is_usual);
    usual = usual.or_else(|| forms().find(is_usual));
    let usual = usual.unwrap_or(&entry.headword).clone();
    let mut out = Title {
        form: usual.clone(),
        usual,
        class: None,
        sounds: BTreeSet::new(),
    };
    if seen.is_empty() {
        return Ok(out);
    }
    let hint = |start: String| hints.iter().find_map(|hint| hint.strip_prefix(&*start));
    if let Some(form) = hint(spelled_hint(target, "")) {
        out.form = form.to_owned();
    } else if !seen.contains(&form_dot(&out.usual)?) {
        for form in forms() {
            if seen.contains(&form_dot(form)?) {
                out.form = form.clone();
                break;
            }
        }
    }
    let known = hint(class_hint(target, ""));
    let mut classes = parts::classes(&entry.senses).into_iter();
    out.class = known.and_then(|known| classes.find(|class| *class == known));
    for variant in &entry.variants {
        if seen.contains(&sound_dot(&variant.reading)?) {
            out.sounds.insert(hiragana(&variant.reading));
        }
    }
    Ok(out)
}

/// The meanings of the form that was met come first: one that was met itself, then those that are
/// written like it, and of these the ones of its class. How it is read does not count, because the
/// analyzer guesses that.
fn order_senses(
    target: &Dot,
    entry: &mut DictionaryEntry,
    title: &Title,
    seen: &[Dot],
) -> Result<(), String> {
    if seen.is_empty() {
        return Ok(());
    }
    let known = |form: &str| entry.variants.iter().any(|variant| variant.written == form);
    let is_known = known(&title.form);
    let is_sound = |variant: &super::DictionaryVariant| variant.reading == title.form;
    let is_sound = entry.variants.iter().any(is_sound);
    let owner = number(target);
    let mut order = Vec::with_capacity(entry.senses.len());
    for sense in entry.senses.drain(..) {
        let met = dot(&["sense", owner, &meaning_id(&sense.pos, &sense.glosses)])?;
        let place = (
            !seen.contains(&met),
            is_known && !written_with(&sense, &title.form, is_sound),
            title
                .class
                .is_some_and(|class| !parts::is_class(&sense, class)),
        );
        order.push((place, sense));
    }
    order.sort_by_key(|(place, _)| *place);
    entry.senses = order.into_iter().map(|(_, sense)| sense).collect();
    Ok(())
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
            [("form", dot, written(WRITING, TEXT, &form)), ("sense", sense, text)],
            group,
        ),
        (None, Some((dot, sound))) => link(
            &["heard", owner, &sound, id],
            "heard",
            [
                ("sound", dot, written(WRITING, SOUND, &sound)),
                ("sense", sense, text),
            ],
            group,
        ),
        _ => Err("A meaning belongs to one form or one sound".into()),
    }
}

/// Shows a meaning in the learner's own words. The link keeps its name.
pub(super) fn reword_meaning(link: &mut ItemLink, words: &str) -> Result<(), String> {
    if let Some(sense) = link.ends.get_mut(&end("sense")?) {
        sense.shown = shown(TEXT, words);
    }
    Ok(())
}

/// Shows the form a card was saved in where its meaning is asked. Its sound is that of the
/// dictionary form, so a question about the sound keeps showing that one.
pub(super) fn show_form(links: &mut [ItemLink], text: &str) -> Result<(), String> {
    let (form, sound) = (shared::end("form")?, shared::end("sound")?);
    for link in links
        .iter_mut()
        .filter(|link| !link.ends.contains_key(&sound))
    {
        if let Some(end) = link.ends.get_mut(&form) {
            end.shown = written(WRITING, TEXT, text);
        }
    }
    Ok(())
}

/// The meanings an entry has in one of its spellings.
pub(super) fn senses_of<'a>(entry: &'a DictionaryEntry, form: &str) -> Vec<&'a DictionarySense> {
    let is_sound = entry
        .variants
        .iter()
        .any(|variant| variant.reading == form);
    let senses = entry.senses.iter();
    senses
        .filter(|sense| written_with(sense, form, is_sound))
        .collect()
}

pub(super) fn sense_dot(item_id: &str, sense: &DictionarySense) -> Result<Dot, String> {
    let owner = item_id.trim_start_matches("jmdict:");
    dot(&["sense", owner, &meaning_id(&sense.pos, &sense.glosses)])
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
    class: Option<&'static str>,
    seen: &[Dot],
    brief: bool,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Links, String> {
    let owner = entry.item_id.trim_start_matches("jmdict:");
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
                        ("form", form_dot.clone(), written(WRITING, TEXT, form)),
                        ("sound", sound_dot.clone(), written(WRITING, SOUND, sound)),
                    ],
                    None,
                )?);
            }
        }
    }
    let tags = parts::melody_tags(class);
    for (sound_dot, sound) in &sounds {
        let mut drops = BTreeMap::<u32, bool>::new();
        for variant in entry
            .variants
            .iter()
            .filter(|variant| variant.reading == *sound)
        {
            for (drop, fits) in presentation::drops(&variant.written, sound, &tags, lookup)? {
                *drops.entry(drop).or_default() |= fits;
            }
        }
        // The melody of the class that was met stands for the word.
        let mut drops: Vec<_> = drops.into_iter().collect();
        drops.sort_by_key(|(_, fits)| !fits);
        for (drop, _) in drops {
            let number = drop.to_string();
            all.push(link(
                &["melody", owner, sound, &number],
                "melody",
                [
                    ("sound", sound_dot.clone(), written(WRITING, SOUND, sound)),
                    (
                        "tune",
                        dot(&["tune", sound, &number])?,
                        written(WRITING, TEXT, &presentation::marked(sound, drop)),
                    ),
                ],
                None,
            )?);
        }
    }
    let mut groups: Vec<String> = Vec::new();
    for sense in &entry.senses {
        let has = |kind: &str| all.iter().any(|link: &ItemLink| link.kind == kind);
        if all.len() >= ENOUGH_LINKS || brief && has("written") && has("heard") {
            more = true;
            break;
        }
        let heading = parts::labels(sense.pos.first());
        let heading = heading.first().map_or("", String::as_str);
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
        unasked: Vec::new(),
    }
}

fn item(
    target: &Dot,
    page: Page,
    links: Links,
    mut listed: Listed,
    attribution: &str,
) -> Result<Item, String> {
    let Links { mut all, mut more } = links;
    let sound = end("sound")?;
    let main: BTreeMap<_, _> = shared::main_links(&all, &abilities()?)
        .into_iter()
        .collect();
    if all.len() > MAX_LINKS {
        let kept: BTreeSet<_> = main.values().map(|main| main.link.clone()).collect();
        all.sort_by_key(|link| !kept.contains(&link.link));
        all.truncate(MAX_LINKS);
        more = true;
    }
    listed.unasked = shared::unasked(&all, &main, &super::ask::UNASKED, &super::ask::visible);
    let mut title = written(WRITING, TEXT, &page.headword);
    let heard = all.iter().find_map(|link| link.ends.get(&sound));
    let heard = heard.and_then(|end| end.shown.first()).cloned();
    let heard = heard.filter(|sound| sound.v != title[0].v);
    title.extend(heard);
    Ok(Item {
        item: target.clone(),
        label: page.label,
        shown: title,
        links: all,
        main,
        more,
        listed: Some(listed),
        senses: page.senses,
        presentation: page.presentation,
        facts: Vec::new(),
        not_studied: false,
        per_million: None,
        attribution: attribution.into(),
    })
}

/// What a list shows of an item: its title and its first meaning. It names the main links; the
/// full entry explains them.
pub(super) fn brief(
    target: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Item, CallError> {
    let mut item = build(target, &[], &[], true, lookup)?;
    item.more |= !item.links.is_empty();
    item.links.clear();
    item.senses.truncate(1);
    Ok(item)
}

/// About how many links an item has, at most. A few words have by far the most.
pub(super) fn count(
    target: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<usize, String> {
    let Some(sequence) = target.as_str().strip_prefix("jmdict:") else {
        return Ok(1);
    };
    let Some(entry) = lookup(&format!("entry/{sequence}"))? else {
        return Ok(1);
    };
    let variants = entry["variants"].as_array().map_or(&[][..], Vec::as_slice);
    let usual = |text: &Value| {
        let rare = entry["rare"].as_array();
        !rare.is_some_and(|rare| rare.contains(text))
    };
    let different = |end: &str| {
        let texts = variants.iter().map(|variant| &variant[end]);
        let texts = texts.filter(|text| usual(text)).filter_map(Value::as_str);
        texts.collect::<BTreeSet<_>>().len()
    };
    let senses = entry["senses"].as_array().map_or(0, Vec::len);
    let all = variants.len() + senses * (different("written") + different("reading"));
    Ok(all.min(ENOUGH_LINKS))
}

/// Whether this release still has the entry. A name of another kind is left to `inspect`.
pub(super) fn exists(
    target: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<bool, String> {
    let name = target.as_str();
    let key = match (name.strip_prefix("jmdict:"), name.strip_prefix("kanjidic:")) {
        (Some(sequence), _) => format!("entry/{sequence}"),
        (_, Some(character)) => format!("character/{character}"),
        _ => return Ok(true),
    };
    Ok(lookup(&key)?.is_some())
}

/// One item with its links. `seen` puts the form that was just met first.
pub(super) fn inspect(
    target: &Dot,
    seen: &[Dot],
    hints: &[String],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Item, CallError> {
    build(target, seen, hints, false, lookup)
}

fn build(
    target: &Dot,
    seen: &[Dot],
    hints: &[String],
    brief: bool,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Item, CallError> {
    let plain = |key: &str| lookup(key).map(|value| value.map(|value| value.as_ref().clone()));
    if target.as_str().starts_with("kanjidic:") {
        let (character, facts) = characters::links(target.as_str(), &plain)?;
        let owner = format!("character-{}", character.codepoint);
        let senses = character.meanings.iter().map(|definitions| {
            Ok::<_, String>(Meaning {
                dot: dot(&["sense", &owner, &meaning_id(&[], definitions)])?,
                heading: String::new(),
                labels: Vec::new(),
                texts: definitions.clone(),
                examples: Vec::new(),
                notes: Vec::new(),
                language: ENGLISH.to_owned(),
                from: None,
            })
        });
        let page = Page {
            headword: character.literal.clone(),
            label: String::new(),
            senses: senses.collect::<Result<_, _>>()?,
            presentation: None,
        };
        let character = item(
            target,
            page,
            links_of_character(character)?,
            listed("character", "kanjidic", BTreeSet::new()),
            characters::ATTRIBUTION,
        )?;
        return Ok(Item { facts, ..character });
    }
    let sequence = target
        .as_str()
        .strip_prefix("jmdict:")
        .filter(|seq| !seq.is_empty() && seq.len() <= 10 && seq.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("Unknown Japanese item")?;
    let record = lookup(&format!("entry/{sequence}"))?;
    let record = record.ok_or(NoAnswer::NoEntry)?;
    let mut entry = validate_entry(target.as_str(), &record)?;
    let about_the_file = target.as_str() == super::SOURCE_METADATA_TARGET;
    // Before the meanings are ordered for this text: an entry is a word, or none, everywhere.
    let not_studied = about_the_file || parts::only_attaches(&entry.senses);
    // The newspaper does not count what only attaches.
    let per_million = entry.per_million.filter(|_| !not_studied);
    let title = title(target, &entry, seen, hints)?;
    order_senses(target, &mut entry, &title, seen)?;
    let links = if about_the_file {
        Links {
            all: Vec::new(),
            more: false,
        }
    } else {
        word_links(&entry, title.class, seen, brief, lookup)?
    };
    let (page, levels) = page(entry, title, lookup)?;
    let word = item(
        target,
        page,
        links,
        listed("dictionary-entry", "jmdict", levels),
        ATTRIBUTION,
    )?;
    Ok(Item {
        not_studied,
        per_million,
        ..word
    })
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
                ("form", form.clone(), written(WRITING, TEXT, &facts.literal)),
                ("sound", sound_dot(sound)?, written(WRITING, SOUND, sound)),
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
