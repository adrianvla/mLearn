//! What can be known about a German word, a rule or a fixed expression, and how items are near each
//! other. Only what a learner can get wrong while getting the rest right is a link; what is worked
//! out is a fact with its reason.
use crate::lexicon::{Entry, Expression, Lexicon, Sense, fold};
use mlearn_core::{
    Meaning,
    history::{Dot, LinkEnd, Shown},
    package::{
        Ability, Bridge, BridgeKind, Channel, Description, EndKind, Fact, Item, ItemLink, LinkKind,
        LinksPage, LinksRequest, Listed, MAX_LINKS, Situation, Unit,
    },
};
use mlearn_language_sdk::links::{self as shared, end, shown};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const NAME: &str = "de";
pub const TEXT: &str = shared::TEXT;
pub const SOUND: &str = shared::SOUND;
const WIKTIONARY: &str =
    "Wiktionary (English and German editions, kaikki.org extracts), CC BY-SA 4.0";
/// What the whole dictionary is made from, as `LICENSES.md` says.
const SOURCES: &str = "Wiktionary (English and German editions, kaikki.org extracts); \
    FrequencyWords by Hermit Dave (OpenSubtitles 2018); UD German GSD; all CC BY-SA 4.0. \
    Rules and some meanings: mLearn";
const RULES_ATTRIBUTION: &str = "Grammar rules written for mLearn";
/// An item names this many meanings at most; the rest come in its senses.
const MAX_SENSES: usize = 24;
const MAX_GROUPS: usize = 5;
const PAGE: usize = 8;
const LIST: usize = 16;

/// A kind of link: name, label, and each of its two ends with a label.
type KindSpec = (
    &'static str,
    &'static str,
    [(&'static str, &'static str); 2],
);

const KINDS: [KindSpec; 11] = [
    (
        "written",
        "Written form and meaning",
        [("form", "Written form"), ("sense", "Meaning")],
    ),
    (
        "heard",
        "Sound and meaning",
        [("sound", "Sound"), ("sense", "Meaning")],
    ),
    (
        "reading",
        "Written form and sound",
        [("form", "Written form"), ("sound", "Sound")],
    ),
    ("gender", "Gender", [("form", "Word"), ("gender", "Gender")]),
    ("plural", "Plural", [("form", "Word"), ("plural", "Plural")]),
    (
        "past",
        "Past form",
        [("form", "Word"), ("past", "Past form")],
    ),
    (
        "participle",
        "Participle",
        [("form", "Word"), ("participle", "Participle")],
    ),
    (
        "present",
        "Present form",
        [("form", "Word"), ("present", "Present form")],
    ),
    (
        "auxiliary",
        "Perfect with sein",
        [("form", "Word"), ("auxiliary", "Auxiliary")],
    ),
    (
        "asks",
        "What it asks for",
        [("form", "Word"), ("pattern", "Pattern")],
    ),
    (
        "rule",
        "Using a rule",
        [("form", "Pattern"), ("use", "What it does")],
    ),
];

const ABILITIES: [(&str, &str, &str, &str); 13] = [
    ("meaning", "Meaning", "written", "sense"),
    ("reading", "Reading aloud", "reading", "sound"),
    ("spelling", "Spelling", "written", "form"),
    ("listening", "Listening", "heard", "sense"),
    ("speaking", "Speaking", "heard", "sound"),
    ("gender", "Gender", "gender", "gender"),
    ("plural", "Plural", "plural", "plural"),
    ("past", "Past form", "past", "past"),
    ("participle", "Participle", "participle", "participle"),
    ("present", "Present form", "present", "present"),
    ("auxiliary", "Auxiliary", "auxiliary", "auxiliary"),
    ("asks", "What it asks for", "asks", "pattern"),
    ("grammar", "Using the rule", "rule", "use"),
];

const SITUATIONS: [(&str, &str, &[&[&str]]); 7] = [
    ("read", "Read", &[&["meaning"]]),
    ("listen", "Listen", &[&["listening"]]),
    ("speak", "Speak", &[&["speaking"]]),
    ("write", "Write", &[&["spelling"]]),
    ("read-aloud", "Read aloud", &[&["reading"]]),
    (
        "say-noun-phrase",
        "Say a noun with its article",
        &[&["speaking", "gender", "grammar"]],
    ),
    (
        "say-past",
        "Say what happened",
        &[
            &["speaking", "participle", "auxiliary", "grammar"],
            &["speaking", "past"],
        ],
    ),
];

const BRIDGES: [(&str, &str); 5] = [
    ("part-of", "Part of"),
    ("same-form", "Written the same"),
    ("same-base", "Same base word"),
    ("false-friend", "Looks like an English word"),
    ("same-sound", "Sounds the same"),
];

/// Name, label, pattern and what the rule does.
const RULES: [(&str, &str, &str, &str); 10] = [
    (
        "perfect",
        "Perfect",
        "haben / sein + participle",
        "what has happened",
    ),
    (
        "passive",
        "Passive",
        "werden + participle",
        "what is done to someone or something",
    ),
    (
        "state-passive",
        "State after an action",
        "sein + participle",
        "how something is after it was done",
    ),
    (
        "future",
        "Future",
        "werden + infinitive",
        "what will happen",
    ),
    (
        "zu-infinitive",
        "zu with infinitive",
        "zu + infinitive",
        "to do something",
    ),
    (
        "je-desto",
        "je … desto",
        "je + comparative …, desto + comparative",
        "the more …, the more …",
    ),
    (
        "nominative",
        "Nominative",
        "der, ein + noun",
        "who or what does something",
    ),
    (
        "accusative",
        "Accusative",
        "den, einen + noun",
        "whom or what something is done to",
    ),
    (
        "dative",
        "Dative",
        "dem, einem + noun",
        "to or for whom; after mit, von, bei",
    ),
    (
        "genitive",
        "Genitive",
        "des, eines + noun",
        "whose; of someone or something",
    ),
];

const REGISTERS: [&str; 12] = [
    "colloquial",
    "informal",
    "slang",
    "figurative",
    "dated",
    "archaic",
    "obsolete",
    "vulgar",
    "derogatory",
    "formal",
    "humorous",
    "rare",
];

fn dot(parts: &[&str]) -> Result<Dot, String> {
    shared::dot(NAME, parts)
}

/// Whether a name must be escaped. Hardly any must; the others are only put together.
fn special(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'%' | b'>' | b'#'))
}

pub fn word_dot(id: &str) -> Result<Dot, String> {
    if special(id) {
        let mut parts = vec!["word"];
        parts.extend(id.split('/'));
        return dot(&parts);
    }
    plain(":word/", id)
}

fn plain(kind: &str, name: &str) -> Result<Dot, String> {
    Dot::parse(&[NAME, kind, name].concat()).map_err(|error| error.to_string())
}

pub fn form_dot(form: &str) -> Result<Dot, String> {
    if special(form) || form.contains('/') {
        return dot(&["form", form]);
    }
    plain(":form/", form)
}

pub fn gender_dot(gender: &str) -> Result<Dot, String> {
    plain(":gender/", gender)
}

pub fn rule_dot(name: &str) -> Result<Dot, String> {
    dot(&["rule", name])
}

pub fn expression_dot(name: &str) -> Result<Dot, String> {
    dot(&["expression", name])
}

/// What the text said about a word: the codes it was read with.
pub fn seen_hint(id: &str, codes: &str) -> String {
    ["seen/", id, "/", codes].concat()
}

/// Where the dictionary keeps an expression: under its rarest word.
pub fn expression_hint(name: &str, key: &str) -> String {
    format!("expression/{key}/{name}")
}

fn unescape(part: &str) -> String {
    part.replace("%2F", "/")
        .replace("%3E", ">")
        .replace("%23", "#")
        .replace("%25", "%")
}

/// The parts of a name of this package after its kind, such as `["Tisch", "noun", "der"]`.
fn parts_of<'a>(item: &'a Dot, kind: &str) -> Option<Vec<String>> {
    let rest = item.as_str().strip_prefix(NAME)?.strip_prefix(':')?;
    let rest: &'a str = rest.strip_prefix(kind)?.strip_prefix('/')?;
    Some(rest.split('/').map(unescape).collect())
}

fn kinds() -> Result<Vec<LinkKind>, String> {
    KINDS
        .iter()
        .map(|(id, label, ends)| {
            let ends = ends
                .iter()
                .map(|(name, label)| {
                    Ok(EndKind {
                        end: end(name)?,
                        label: (*label).into(),
                    })
                })
                .collect::<Result<_, String>>()?;
            Ok(LinkKind {
                id: (*id).into(),
                label: (*label).into(),
                ends,
            })
        })
        .collect()
}

pub fn abilities() -> Result<Vec<Ability>, String> {
    ABILITIES
        .iter()
        .map(|(id, label, kind, asked)| {
            Ok(Ability {
                id: format!("{NAME}:{id}"),
                label: (*label).into(),
                kind: (*kind).into(),
                end: end(asked)?,
            })
        })
        .collect()
}

pub fn describe() -> Result<Description, String> {
    let channel = |id: &str, label: &str, unit| Channel {
        id: id.into(),
        label: label.into(),
        unit,
    };
    Ok(Description {
        language: "de".into(),
        label: "German".into(),
        attribution: SOURCES.into(),
        channels: vec![
            channel(TEXT, "Text", Unit::Text),
            channel(SOUND, "Sound", Unit::Time),
        ],
        kinds: kinds()?,
        abilities: abilities()?,
        situations: SITUATIONS
            .iter()
            .map(|(id, label, ways)| Situation {
                id: format!("{NAME}:{id}"),
                label: (*label).into(),
                ways: ways
                    .iter()
                    .map(|way| way.iter().map(|a| format!("{NAME}:{a}")).collect())
                    .collect(),
            })
            .collect(),
        bridges: BRIDGES
            .iter()
            .map(|(id, label)| BridgeKind {
                id: (*id).into(),
                label: (*label).into(),
            })
            .collect(),
        level_scales: None,
        text_coloring: None,
        catalog: None,
    })
}

fn link(
    parts: &[&str],
    kind: &str,
    ends: [(&str, Dot, Vec<Shown>); 2],
    group: Option<String>,
) -> Result<ItemLink, String> {
    shared::link(NAME, parts, kind, ends, group)
}

fn hash(glosses: &[String]) -> String {
    let mut id = format!("{:x}", Sha256::digest(glosses.join("\n")));
    id.truncate(12);
    id
}

fn region_label(code: &str) -> String {
    match code {
        "AT" => "Austria".into(),
        "CH" => "Switzerland".into(),
        "DE" => "Germany".into(),
        "DE-S" => "Southern Germany".into(),
        "DE-N" => "Northern Germany".into(),
        "LI" => "Liechtenstein".into(),
        "LU" => "Luxembourg".into(),
        "BE" => "Belgium".into(),
        "IT" | "IT-BZ" => "South Tyrol".into(),
        other => other.into(),
    }
}

/// Who the meanings of an item come from. The rest of a word, such as its gender, is from Wiktionary.
fn attribution(senses: &[Sense]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for sense in senses.iter().filter(|sense| !sense.glosses.is_empty()) {
        let name = match sense.source.as_str() {
            "en" => "English Wiktionary",
            "de" => "German Wiktionary",
            "hand" => "mLearn",
            _ => continue,
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return WIKTIONARY.into();
    }
    format!("Meanings: {}. Word: {WIKTIONARY}", names.join(", "))
}

fn class_label(class: &str) -> String {
    let mut chars = class.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn lemma_of(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

/// The reason a value is worked out: an ending, or another word.
fn reason(from: &str) -> String {
    if from.starts_with('-') {
        format!("ending {from}")
    } else {
        format!("like {}", lemma_of(from))
    }
}

fn case_word(case: &str) -> &str {
    match case {
        "nom" => "nominative",
        "gen" => "genitive",
        "dat" => "dative",
        "acc" | "akk" => "accusative",
        other => other,
    }
}

/// A code of `form/` in words: `as` is accusative singular.
fn describe_code(code: &str) -> Option<String> {
    let case = |c: char| match c {
        'n' => Some("nominative"),
        'g' => Some("genitive"),
        'd' => Some("dative"),
        'a' => Some("accusative"),
        _ => None,
    };
    let number = |c: char| match c {
        's' => Some("singular"),
        'p' => Some("plural"),
        _ => None,
    };
    let b: Vec<char> = code.trim_end_matches('+').chars().collect();
    match (code, b.as_slice()) {
        ("inf", _) => Some("infinitive".into()),
        ("izu", _) => Some("infinitive with zu".into()),
        ("pp", _) => Some("participle".into()),
        ("ppr", _) => Some("present participle".into()),
        ("imp-s" | "imp-p", _) => Some("imperative".into()),
        (_, [c, n]) => Some(format!("{} {}", case(*c)?, number(*n)?)),
        (_, [t, m, p, n]) => {
            let tense = match (t, m) {
                ('p', 'i') => "present",
                ('t', 'i') => "past",
                ('p', 'k') => "Konjunktiv I",
                ('t', 'k') => "Konjunktiv II",
                _ => return None,
            };
            Some(format!("{tense}, {p}. person {}", number(*n)?))
        }
        _ => None,
    }
}

fn group_of(sense: &Sense) -> String {
    let tag = sense
        .tags
        .iter()
        .find(|tag| REGISTERS.contains(&tag.to_lowercase().as_str()));
    tag.map_or_else(|| "Meanings".into(), |tag| class_label(&tag.to_lowercase()))
}

struct Built {
    links: Vec<ItemLink>,
    senses: Vec<Meaning>,
    facts: Vec<Fact>,
    more: bool,
}

fn fact(label: &str, values: Vec<String>, attribution: &str) -> Fact {
    Fact {
        label: label.into(),
        values,
        attribution: attribution.into(),
    }
}

fn word_links(id: &str, entry: &Entry, lemma: &str, hints: &[String]) -> Result<Built, String> {
    let form = form_dot(lemma)?;
    let form_end = || ("form", form.clone(), shown(TEXT, lemma));
    let sound = entry
        .ipa
        .first()
        .map(|ipa| Ok::<_, String>((dot(&["sound", ipa])?, ipa.clone())))
        .transpose()?;
    let mut links = Vec::new();
    let mut facts = Vec::new();
    for ipa in entry.ipa.iter().take(3) {
        links.push(link(
            &["reading", id, ipa],
            "reading",
            [
                form_end(),
                ("sound", dot(&["sound", ipa])?, shown(SOUND, ipa)),
            ],
            None,
        )?);
    }
    let mut groups: Vec<String> = Vec::new();
    let mut senses = Vec::new();
    let mut more = false;
    for sense in entry
        .senses
        .iter()
        .filter(|sense| !sense.glosses.is_empty())
    {
        if senses.len() == MAX_SENSES {
            more = true;
            break;
        }
        let mut group = group_of(sense);
        if !groups.contains(&group) {
            if groups.len() + 1 >= MAX_GROUPS {
                group = "Other".into();
            }
            if !groups.contains(&group) {
                groups.push(group.clone());
            }
        }
        let regions: Vec<String> = if sense.region.is_empty() {
            &entry.region
        } else {
            &sense.region
        }
        .iter()
        .map(|code| region_label(code))
        .collect();
        let place = (!regions.is_empty()).then(|| regions.join(", "));
        let key = hash(&sense.glosses);
        let meaning = dot(&["sense", id, &key])?;
        let text = sense
            .glosses
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let mut written = link(
            &["written", id, &key],
            "written",
            [form_end(), ("sense", meaning.clone(), shown(TEXT, &text))],
            Some(group.clone()),
        )?;
        written.place.clone_from(&place);
        links.push(written);
        if let Some((sound_dot, ipa)) = &sound {
            let mut heard = link(
                &["heard", id, &key],
                "heard",
                [
                    ("sound", sound_dot.clone(), shown(SOUND, ipa)),
                    ("sense", meaning, shown(TEXT, &text)),
                ],
                Some(group.clone()),
            )?;
            heard.place.clone_from(&place);
            links.push(heard);
        }
        senses.push(Meaning {
            heading: group,
            labels: sense.tags.clone(),
            definitions: sense.glosses.clone(),
            notes: regions,
        });
    }
    let mut stored =
        |kind: &str, values: &[String], from: &Option<String>, label: &str| -> Result<(), String> {
            if values.is_empty() {
                return Ok(());
            }
            let joined = values.join(" / ");
            match from {
                Some(from) => facts.push(fact(
                    label,
                    vec![format!("{joined} ({})", reason(from))],
                    "Worked out by mLearn",
                )),
                None => links.push(link(
                    &[kind, id],
                    kind,
                    [
                        form_end(),
                        (kind, dot(&[kind, &joined])?, shown(TEXT, &joined)),
                    ],
                    None,
                )?),
            }
            Ok(())
        };
    stored("gender", &entry.gender, &entry.gender_from, "Gender")?;
    stored("plural", &entry.plural, &entry.plural_from, "Plural")?;
    for (kind, values, label) in [
        ("past", &entry.past, "Past form"),
        ("participle", &entry.participle, "Participle"),
        ("present", &entry.present, "Present form"),
    ] {
        stored(kind, values, &entry.forms_from, label)?;
    }
    if entry.auxiliary.iter().any(|aux| aux == "sein") {
        let joined = entry.auxiliary.join(" / ");
        links.push(link(
            &["auxiliary", id],
            "auxiliary",
            [
                form_end(),
                (
                    "auxiliary",
                    dot(&["auxiliary", &joined])?,
                    shown(TEXT, &joined),
                ),
            ],
            None,
        )?);
    }
    for asks in &entry.asks {
        let case = asks.case.as_deref().map(case_word).unwrap_or_default();
        let sich = asks.reflexive.then_some("sich");
        let before: Vec<&str> = sich
            .into_iter()
            .chain(asks.preposition.as_deref())
            .collect();
        let before = before.join(" ");
        let pattern = match (before.as_str(), case) {
            ("", "") => continue,
            (before, "") => before.to_owned(),
            ("", case) => format!("+ {case}"),
            (before, case) => format!("{before} + {case}"),
        };
        links.push(link(
            &["asks", id, &pattern],
            "asks",
            [
                form_end(),
                (
                    "pattern",
                    dot(&["pattern", &pattern])?,
                    shown(TEXT, &pattern),
                ),
            ],
            None,
        )?);
    }
    if !entry.parts.is_empty() {
        let parts = entry.parts.iter().map(|part| part.text.clone()).collect();
        facts.push(fact(
            "Made of",
            parts,
            "A part can help; it is not the meaning",
        ));
    }
    if let Some(of) = &entry.variant_of {
        let kind = entry
            .variant
            .as_deref()
            .map(|v| format!(" ({v})"))
            .unwrap_or_default();
        facts.push(fact(
            "Variant of",
            vec![format!("{}{kind}", lemma_of(of))],
            WIKTIONARY,
        ));
    }
    if !entry.region.is_empty() {
        facts.push(fact(
            "Used in",
            entry.region.iter().map(|r| region_label(r)).collect(),
            WIKTIONARY,
        ));
    }
    if let Some(resembles) = &entry.resembles {
        facts.push(fact(
            "Not the English word",
            vec![format!("{} ({})", resembles.word, resembles.means)],
            WIKTIONARY,
        ));
    }
    let prefix = format!("seen/{id}/");
    let seen: Vec<String> = hints
        .iter()
        .filter_map(|hint| hint.strip_prefix(&prefix))
        .flat_map(|codes| codes.split(' '))
        .filter_map(describe_code)
        .collect();
    if !seen.is_empty() {
        facts.push(fact("In this sentence", seen, "Read by mLearn"));
    }
    if entry.incomplete {
        let missing = vec!["Some of it cannot be read".into()];
        facts.push(fact("Dictionary entry", missing, WIKTIONARY));
    }
    if senses.is_empty() && !entry.incomplete {
        facts.push(fact(
            "Meaning",
            vec!["Not in the dictionaries".into()],
            WIKTIONARY,
        ));
    }
    facts.truncate(mlearn_core::package::MAX_FACTS);
    // The same meaning or pattern can stand in the dictionary twice; it is one thing to know.
    let mut known = BTreeSet::new();
    links.retain(|link: &ItemLink| known.insert(link.link.clone()));
    if links.len() > MAX_LINKS {
        links.truncate(MAX_LINKS);
        more = true;
    }
    Ok(Built {
        links,
        senses,
        facts,
        more,
    })
}

fn listed(kind: &str, links: &[ItemLink], main: &BTreeMap<String, LinkEnd>) -> Listed {
    Listed {
        kind: format!("{NAME}:{kind}"),
        scopes: vec![format!("{NAME}:dictionary")],
        levels: Vec::new(),
        unasked: shared::unasked(links, main, &[], &crate::ask::visible),
    }
}

fn word_item(
    item: &Dot,
    id: &str,
    hints: &[String],
    lexicon: &Lexicon<'_>,
) -> Result<Item, String> {
    let entry = lexicon
        .entry(id)?
        .ok_or("This dictionary has no such word")?;
    let lemma = if entry.lemma.is_empty() {
        lemma_of(id).to_owned()
    } else {
        entry.lemma.clone()
    };
    let built = word_links(id, &entry, &lemma, hints)?;
    let main: BTreeMap<_, _> = shared::main_links(&built.links, &abilities()?)
        .into_iter()
        .collect();
    let mut title = shown(TEXT, &lemma);
    title.extend(entry.ipa.first().map(|ipa| Shown {
        ch: SOUND.into(),
        v: ipa.clone(),
        span: None,
    }));
    let class = if entry.class.is_empty() {
        id.split('/').nth(1).unwrap_or_default()
    } else {
        &entry.class
    };
    Ok(Item {
        item: item.clone(),
        label: class_label(class),
        shown: title,
        listed: Some(listed("word", &built.links, &main)),
        main,
        links: built.links,
        more: built.more,
        senses: built.senses,
        presentation: None,
        facts: built.facts,
        attribution: attribution(&entry.senses),
    })
}

fn rule_item(item: &Dot, name: &str) -> Result<Item, String> {
    let (_, label, pattern, does) = RULES
        .iter()
        .find(|(rule, ..)| *rule == name)
        .ok_or("This package has no such rule")?;
    let links = vec![link(
        &["rule", name],
        "rule",
        [
            ("form", dot(&["pattern", name])?, shown(TEXT, pattern)),
            ("use", dot(&["use", name])?, shown(TEXT, does)),
        ],
        None,
    )?];
    let main: BTreeMap<_, _> = shared::main_links(&links, &abilities()?)
        .into_iter()
        .collect();
    Ok(Item {
        item: item.clone(),
        label: "Grammar rule".into(),
        shown: shown(TEXT, label),
        listed: Some(listed("rule", &links, &main)),
        main,
        links,
        more: false,
        senses: Vec::new(),
        presentation: None,
        facts: Vec::new(),
        attribution: RULES_ATTRIBUTION.into(),
    })
}

/// The expression with this name. It is kept under the basic form of one of its words, which the name
/// need not show: *es gibt* is under *geben*. A hint only saves the search.
fn expression_named(
    name: &str,
    hints: &[String],
    lexicon: &Lexicon<'_>,
) -> Result<Option<Expression>, String> {
    let under = |key: &str| -> Result<Option<Expression>, String> {
        if !lexicon.patterns(key)?.iter().any(|one| one.name == name) {
            return Ok(None);
        }
        let mut known = lexicon.expressions(key)?.into_iter();
        Ok(known.find(|expression| expression.name == name))
    };
    let suffix = format!("/{name}");
    let mut words: Vec<String> = hints
        .iter()
        .filter_map(|hint| hint.strip_prefix("expression/")?.strip_suffix(&suffix))
        .map(String::from)
        .collect();
    for word in name.split_whitespace() {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
        for written in [word, bare].map(fold) {
            if !written.is_empty() && !words.contains(&written) {
                words.push(written);
            }
        }
    }
    for word in &words {
        if let Some(found) = under(word)? {
            return Ok(Some(found));
        }
    }
    let mut tried = words.clone();
    for word in &words {
        for line in lexicon.lines(word)?.iter() {
            let lemma = line.folded_lemma();
            if tried.iter().any(|known| known == lemma) {
                continue;
            }
            if let Some(found) = under(lemma)? {
                return Ok(Some(found));
            }
            tried.push(lemma.to_owned());
        }
    }
    Ok(None)
}

fn expression_item(
    item: &Dot,
    name: &str,
    hints: &[String],
    lexicon: &Lexicon<'_>,
) -> Result<Item, String> {
    let expression =
        expression_named(name, hints, lexicon)?.ok_or("This dictionary has no such expression")?;
    let form = form_dot(name)?;
    let mut links = Vec::new();
    let mut senses = Vec::new();
    for sense in expression
        .senses
        .iter()
        .filter(|s| !s.glosses.is_empty())
        .take(MAX_SENSES)
    {
        let key = hash(&sense.glosses);
        let text = sense
            .glosses
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        links.push(link(
            &["written", "expression", name, &key],
            "written",
            [
                ("form", form.clone(), shown(TEXT, name)),
                (
                    "sense",
                    dot(&["sense", "expression", name, &key])?,
                    shown(TEXT, &text),
                ),
            ],
            Some("Meanings".into()),
        )?);
        senses.push(Meaning {
            heading: "Meanings".into(),
            labels: sense.tags.clone(),
            definitions: sense.glosses.clone(),
            notes: Vec::new(),
        });
    }
    let facts = if senses.is_empty() {
        vec![fact(
            "Meaning",
            vec!["Not in the dictionaries".into()],
            WIKTIONARY,
        )]
    } else {
        Vec::new()
    };
    let main: BTreeMap<_, _> = shared::main_links(&links, &abilities()?)
        .into_iter()
        .collect();
    Ok(Item {
        item: item.clone(),
        label: "Fixed expression".into(),
        shown: shown(TEXT, name),
        listed: Some(listed("expression", &links, &main)),
        main,
        links,
        more: false,
        senses,
        presentation: None,
        facts,
        attribution: attribution(&expression.senses),
    })
}

/// The English word a false friend looks like. It is not German and nobody is asked about it.
fn english_item(item: &Dot, word: &str, means: &str) -> Result<Item, String> {
    let links = vec![link(
        &["english", word, means],
        "written",
        [
            ("form", dot(&["english-form", word])?, shown(TEXT, word)),
            (
                "sense",
                dot(&["english-sense", word, means])?,
                shown(TEXT, means),
            ),
        ],
        None,
    )?];
    Ok(Item {
        item: item.clone(),
        label: "English word".into(),
        shown: shown(TEXT, word),
        listed: None,
        main: BTreeMap::new(),
        links,
        more: false,
        senses: Vec::new(),
        presentation: None,
        facts: Vec::new(),
        attribution: WIKTIONARY.into(),
    })
}

/// One item with its links, of any kind this package names.
pub fn inspect(item: &Dot, hints: &[String], lexicon: &Lexicon<'_>) -> Result<Item, String> {
    if let Some(parts) = parts_of(item, "word") {
        return word_item(item, &parts.join("/"), hints, lexicon);
    }
    if let Some(parts) = parts_of(item, "rule") {
        return rule_item(item, &parts.join("/"));
    }
    if let Some(parts) = parts_of(item, "expression") {
        return expression_item(item, &parts.join("/"), hints, lexicon);
    }
    if let Some([word, means]) = parts_of(item, "english").as_deref() {
        return english_item(item, word, means);
    }
    Err("Not an item of the German package".into())
}

pub fn find(request: LinksRequest, lexicon: &Lexicon<'_>) -> Result<LinksPage, String> {
    match request {
        LinksRequest::Items { items, hints, .. } => {
            let found = items
                .iter()
                .take(PAGE)
                .map(|item| inspect(item, &hints, lexicon))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(LinksPage {
                next: items.get(found.len()).map(ToString::to_string),
                items: found,
                bridges: Vec::new(),
                total: None,
            })
        }
        LinksRequest::Page { after, limit } => page(after.as_deref(), limit, lexicon),
        LinksRequest::Around { item, after } => around(&item, after.as_deref(), lexicon),
    }
}

const ENTRIES: &str = "entry/";

/// Entries of the whole dictionary in order. A list shows little of each, so their links stay out.
fn page(after: Option<&str>, limit: u32, lexicon: &Lexicon<'_>) -> Result<LinksPage, String> {
    if after.is_some_and(|after| !after.starts_with(ENTRIES)) {
        return Err("Not a place in this list".into());
    }
    let total = lexicon.metadata()?.entries;
    let limit = usize::try_from(limit)
        .map_err(|error| error.to_string())?
        .clamp(1, LIST);
    let window = lexicon.keys(ENTRIES, after, limit)?;
    let mut items = Vec::with_capacity(window.keys.len());
    for key in &window.keys {
        let id = key.trim_start_matches(ENTRIES);
        let mut item = word_item(&word_dot(id)?, id, &[], lexicon)?;
        item.more |= !item.links.is_empty();
        item.links.clear();
        item.senses.truncate(1);
        item.facts.clear();
        items.push(item);
    }
    Ok(LinksPage {
        items,
        bridges: Vec::new(),
        next: window.next,
        total: Some(total),
    })
}

fn main_of<'a>(item: &'a Item, ability: &str) -> Option<&'a LinkEnd> {
    item.main.get(&format!("{NAME}:{ability}"))
}

/// Items near this one: its parts, words of the same base, words written or sounding the same,
/// and the English word a false friend looks like. Their strengths are not measured, so none is
/// claimed.
fn around(item: &Dot, after: Option<&str>, lexicon: &Lexicon<'_>) -> Result<LinksPage, String> {
    let center = inspect(item, &[], lexicon)?;
    let skip = after
        .map(|after| {
            after
                .parse::<usize>()
                .map_err(|_| "Not a place in this list")
        })
        .transpose()?;
    let mut near: Vec<(Dot, &str)> = Vec::new();
    let mut add = |dot: Dot, kind: &'static str| {
        if dot != *item && !near.iter().any(|(d, k)| *d == dot && *k == kind) {
            near.push((dot, kind));
        }
    };
    if let Some(parts) = parts_of(item, "word") {
        let id = parts.join("/");
        let entry = lexicon.entry(&id)?.unwrap_or_default();
        let lemma = if entry.lemma.is_empty() {
            lemma_of(&id).to_owned()
        } else {
            entry.lemma.clone()
        };
        for part in entry.parts.iter().filter_map(|part| part.id.as_deref()) {
            add(word_dot(part)?, "part-of");
        }
        if let Some(base) = &entry.base {
            add(word_dot(base)?, "same-base");
        }
        if id.split('/').nth(1) == Some("verb") {
            for other in lexicon.joins(&lemma, None)? {
                add(word_dot(&other)?, "same-base");
            }
        }
        for line in lexicon.lines(&fold(&lemma))?.iter() {
            if line.spelling == lemma && line.id != id {
                add(word_dot(&line.id)?, "same-form");
                let other = lexicon.entry(&line.id)?.unwrap_or_default();
                if other.ipa.iter().any(|ipa| entry.ipa.contains(ipa)) {
                    add(word_dot(&line.id)?, "same-sound");
                }
            }
        }
        if let Some(resembles) = &entry.resembles {
            add(
                dot(&["english", &resembles.word, &resembles.means])?,
                "false-friend",
            );
        }
    }
    let start = skip.unwrap_or(0);
    let sense = end("sense")?;
    let mut items: Vec<Item> = Vec::new();
    let mut bridges = Vec::new();
    for (other, kind) in near.iter().skip(start).take(PAGE) {
        let other_item = match items.iter().find(|i| i.item == *other) {
            Some(found) => found.clone(),
            None => inspect(other, &[], lexicon)?,
        };
        let ability = if *kind == "same-sound" {
            "listening"
        } else {
            "meaning"
        };
        let to = main_of(&other_item, ability).cloned().or_else(|| {
            let mut links = other_item.links.iter();
            let meant = links.find(|link| link.ends.iter().any(|(end, _)| *end == sense))?;
            Some(LinkEnd {
                link: meant.link.clone(),
                end: sense.clone(),
            })
        });
        if let (Some(from), Some(to)) = (main_of(&center, ability), to) {
            bridges.push(Bridge {
                kind: (*kind).into(),
                from: from.clone(),
                to,
                helps: None,
                confuses: None,
            });
        }
        if !items.iter().any(|i| i.item == *other) {
            items.push(other_item);
        }
    }
    let shown = start + near.iter().skip(start).take(PAGE).count();
    Ok(LinksPage {
        items,
        bridges,
        next: (shown < near.len()).then(|| shown.to_string()),
        total: None,
    })
}
