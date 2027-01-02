//! What can be known about a German word, a rule or a fixed expression, and how items are near each
//! other. Only what a learner can get wrong while getting the rest right is a link; what is worked
//! out is a fact with its reason. What a word means comes from the dictionary packs, and everything the
//! learner reads from the table of texts.
use crate::{
    analyses::Class,
    catalog::{self, PACKAGE},
    lexicon::{Entry, Lexicon, Meant, Pattern, Piece, fold, work},
    names::{self, Owner, Owners},
    texts::{Packs, Texts},
};
use mlearn_core::{
    Example, Meaning,
    history::{Dot, Link, LinkEnd, Shown},
    package::{
        Ability, Bridge, BridgeKind, Channel, Description, EndKind, Fact, Heard, Item, ItemLink,
        LinkKind, LinksPage, LinksRequest, Listed, MAX_FACTS, MAX_LINKS, Situation, Unit,
    },
};
use mlearn_language_sdk::{
    CallError, MAX_MESSAGE_BYTES, NoAnswer, Output,
    links::{self as shared, end, shown, written},
    output,
    packs::{
        self, FalseFriend, MeaningName, Pack, PackExample, PackItem, PackMeaning, PackText, Slot,
        State,
    },
};
use std::collections::{BTreeMap, BTreeSet};

pub const NAME: &str = "de";
/// Of the German texts. Meanings and labels are in the language of a pack.
pub const WRITING: &str = "de";
pub const TEXT: &str = shared::TEXT;
pub const SOUND: &str = shared::SOUND;
const MAX_GROUPS: usize = 5;
const PAGE: usize = 8;
const LIST: usize = 16;
/// The envelope around an answer needs a little room of its own.
pub const MAX_ANSWER: usize = MAX_MESSAGE_BYTES - 1024;

/// A kind of link: its name, and each of its two ends with the name of its label.
const KINDS: [(&str, [(&str, &str); 2]); 11] = [
    ("written", [("form", "form"), ("sense", "sense")]),
    ("heard", [("sound", "sound"), ("sense", "sense")]),
    ("reading", [("form", "form"), ("sound", "sound")]),
    ("gender", [("form", "word"), ("gender", "gender")]),
    ("plural", [("form", "word"), ("plural", "plural")]),
    ("past", [("form", "word"), ("past", "past")]),
    (
        "participle",
        [("form", "word"), ("participle", "participle")],
    ),
    ("present", [("form", "word"), ("present", "present")]),
    ("auxiliary", [("form", "word"), ("auxiliary", "auxiliary")]),
    ("asks", [("form", "word"), ("pattern", "pattern")]),
    ("rule", [("form", "pattern"), ("use", "use")]),
];

/// An ability, the kind of link and the end it is asked at.
const ABILITIES: [(&str, &str, &str); 13] = [
    ("meaning", "written", "sense"),
    ("reading", "reading", "sound"),
    ("spelling", "written", "form"),
    ("listening", "heard", "sense"),
    ("speaking", "heard", "sound"),
    ("gender", "gender", "gender"),
    ("plural", "plural", "plural"),
    ("past", "past", "past"),
    ("participle", "participle", "participle"),
    ("present", "present", "present"),
    ("auxiliary", "auxiliary", "auxiliary"),
    ("asks", "asks", "pattern"),
    ("grammar", "rule", "use"),
];

const SITUATIONS: [(&str, &[&[&str]]); 7] = [
    ("read", &[&["meaning"]]),
    ("listen", &[&["listening"]]),
    ("speak", &[&["speaking"]]),
    ("write", &[&["spelling"]]),
    ("read-aloud", &[&["reading"]]),
    ("say-noun-phrase", &[&["speaking", "gender", "grammar"]]),
    (
        "say-past",
        &[
            &["speaking", "participle", "auxiliary", "grammar"],
            &["speaking", "past"],
        ],
    ),
];

const BRIDGES: [&str; 5] = [
    "part-of",
    "same-form",
    "same-base",
    "false-friend",
    "same-sound",
];

/// The rule for *zu* before an infinitive.
pub const ZU: &str = "zu-infinitive";
const RULES: [&str; 10] = [
    "perfect",
    "passive",
    "state-passive",
    "future",
    ZU,
    "je-desto",
    "nominative",
    "accusative",
    "dative",
    "genitive",
];

/// The labels of a meaning that give it a group of its own.
const REGISTERS: [&str; 11] = [
    "colloquial",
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

/// The name of a person or a place. `id` is that of a word, with *name* as its class.
pub fn name_dot(id: &str) -> Result<Dot, String> {
    let (name, sort) = id.split_once("/name/").unwrap_or((id, "other"));
    dot(&["name", name, sort])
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

/// What a word says together with others of its sentence: *7:30*, *kein … mehr*.
pub fn said_hint(id: &str, said: &str) -> String {
    ["said/", id, "/", said].concat()
}

const DOUBT: &str = "possible/";

/// The words of this expression can also mean just what they say.
pub fn doubt_hint(name: &str) -> String {
    [DOUBT, name].concat()
}

pub fn is_doubt(hint: &str) -> bool {
    hint.starts_with(DOUBT)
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
fn parts_of(item: &str, kind: &str) -> Option<Vec<String>> {
    let rest = item.strip_prefix(NAME)?.strip_prefix(':')?;
    let rest = rest.strip_prefix(kind)?.strip_prefix('/')?;
    Some(rest.split('/').map(unescape).collect())
}

/// The word that the name of an item stands for, as the dictionary writes it.
pub fn word_id(item: &str) -> Option<String> {
    parts_of(item, "word").map(|parts| parts.join("/"))
}

fn kinds(texts: &Texts) -> Result<Vec<LinkKind>, String> {
    let all = KINDS.iter().map(|(id, ends)| {
        let ends = ends.iter().map(|(name, label)| {
            Ok(EndKind {
                end: end(name)?,
                label: texts.say(&["end.", label].concat()),
            })
        });
        Ok(LinkKind {
            id: (*id).into(),
            label: texts.say(&["kind.", id].concat()),
            ends: ends.collect::<Result<_, String>>()?,
        })
    });
    all.collect()
}

pub fn ability_id(name: &str) -> String {
    format!("{PACKAGE}:{name}")
}

pub fn abilities(texts: &Texts) -> Result<Vec<Ability>, String> {
    let all = ABILITIES.iter().map(|(id, kind, asked)| {
        Ok(Ability {
            id: ability_id(id),
            label: texts.say(&["ability.", id].concat()),
            kind: (*kind).into(),
            end: end(asked)?,
        })
    });
    all.collect()
}

pub fn describe(packs: &Packs) -> Result<Description, String> {
    let texts = &packs.texts;
    let channel = |id: &str, unit, heard| Channel {
        id: id.into(),
        label: texts.say(&["channel.", id].concat()),
        unit,
        heard: Some(heard),
    };
    let mut attribution = texts.say("source.all");
    for pack in packs.given.all_ready() {
        attribution.push_str(&format!(". {}: {}", pack.name, pack.attribution));
    }
    let situations = SITUATIONS.iter().map(|(id, ways)| Situation {
        id: format!("{NAME}:{id}"),
        label: texts.say(&["situation.", id].concat()),
        ways: ways
            .iter()
            .map(|way| way.iter().map(|a| ability_id(a)).collect())
            .collect(),
    });
    let bridges = BRIDGES.iter().map(|id| BridgeKind {
        id: (*id).into(),
        label: texts.say(&["bridge.", id].concat()),
    });
    Ok(Description {
        language: NAME.into(),
        label: texts.say("language.de"),
        attribution,
        writing: Some(shared::writing(WRITING)?),
        channels: vec![
            channel(TEXT, Unit::Text, Heard::Written),
            channel(SOUND, Unit::Time, Heard::Notation),
        ],
        kinds: kinds(texts)?,
        abilities: abilities(texts)?,
        situations: situations.collect(),
        bridges: bridges.collect(),
        level_scales: None,
        text_coloring: None,
        catalog: Some(catalog::description(texts)?),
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

/// The link that stands for each ability: the one with what was just met in the text, and otherwise the
/// first of its kind.
fn main_links(
    links: &[ItemLink],
    seen: &[Dot],
    texts: &Texts,
) -> Result<BTreeMap<String, LinkEnd>, String> {
    let met = |link: &ItemLink| {
        let ends = link.ends.values();
        ends.filter(|end| seen.contains(&end.dot)).count()
    };
    let mut main = BTreeMap::new();
    for ability in abilities(texts)? {
        let mut best: Option<(usize, &ItemLink)> = None;
        for link in links.iter().filter(|link| link.kind == ability.kind) {
            let met = met(link);
            if best.is_none_or(|(most, _)| met > most) {
                best = Some((met, link));
            }
        }
        if let Some((_, link)) = best {
            let link = link.link.clone();
            let end = ability.end;
            main.insert(ability.id, LinkEnd { link, end });
        }
    }
    Ok(main)
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn class_label(class: &str, texts: &Texts) -> String {
    let known = texts.find(&["class.", class].concat());
    known.map_or_else(|| capital(class), String::from)
}

fn regions(codes: &[String], texts: &Texts) -> Vec<String> {
    let label = |code: &String| texts.say(&["region.", code].concat());
    codes.iter().map(label).collect()
}

fn lemma_of(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

/// The reason a value is worked out: an ending, or another word.
fn reason(from: &str, texts: &Texts) -> String {
    if from.starts_with('-') {
        texts.fill("reason.ending", from)
    } else {
        texts.fill("reason.like", lemma_of(from))
    }
}

/// A code of `form/` in words: `as` is accusative singular.
fn describe_code(code: &str, texts: &Texts) -> Option<String> {
    let find = |name: String| texts.find(&name);
    let code = code.trim_end_matches('+');
    if let Some(known) = find(["form.", code].concat()) {
        return Some(known.into());
    }
    if code.starts_with("imp-") {
        return find("form.imp".into()).map(String::from);
    }
    // The case of a pronoun: `1s-dat`.
    if let Some((_, case)) = code.split_once('-') {
        let case = case
            .get(..1)
            .filter(|_| case.len() == 2)
            .map_or(case, |letter| match letter {
                "n" => "nom",
                "g" => "gen",
                "d" => "dat",
                "a" => "acc",
                _ => case,
            });
        return find(["case.", case].concat()).map(String::from);
    }
    let letters: Vec<char> = code.chars().collect();
    match letters.as_slice() {
        [case, number] => {
            let case = match case {
                'n' => "nom",
                'g' => "gen",
                'd' => "dat",
                'a' => "acc",
                _ => return None,
            };
            let case = find(["case.", case].concat())?;
            Some(format!("{case} {}", find(format!("number.{number}"))?))
        }
        [tense, mood, person, number] => {
            let tense = find(format!("tense.{tense}{mood}"))?;
            Some(format!(
                "{tense}, {}",
                find(format!("person.{person}{number}"))?
            ))
        }
        _ => None,
    }
}

/// What a word asks for: its code, such as `sich+auf+acc`, and the English name it had before.
fn pattern_codes(asks: &crate::lexicon::Asks) -> Option<(String, String)> {
    let case = asks.case.as_deref().filter(|case| !case.is_empty());
    let case = case.map(|case| if case == "akk" { "acc" } else { case });
    let sich = asks.reflexive.then_some("sich");
    let before: Vec<&str> = sich
        .into_iter()
        .chain(asks.preposition.as_deref())
        .filter(|word| !word.is_empty())
        .collect();
    let code: Vec<&str> = before.iter().copied().chain(case).collect();
    if code.is_empty() {
        return None;
    }
    let old_case = case.map(|case| match case {
        "nom" => "+ nominative",
        "gen" => "+ genitive",
        "dat" => "+ dative",
        "acc" => "+ accusative",
        other => other,
    });
    let old: Vec<&str> = before.iter().copied().chain(old_case).collect();
    Some((code.join("+"), old.join(" ")))
}

/// *sich auf + accusative* for `sich+auf+acc`.
fn pattern_text(code: &str, texts: &Texts) -> String {
    let (before, last) = code.rsplit_once('+').unwrap_or(("", code));
    let before = before.replace('+', " ");
    match (before.as_str(), texts.find(&["case.", last].concat())) {
        ("", None) => last.into(),
        (before, None) => format!("{before} {last}"),
        ("", Some(case)) => format!("+ {case}"),
        (before, Some(case)) => format!("{before} + {case}"),
    }
}

fn example(example: &PackExample) -> Example {
    Example {
        text: example.text.clone(),
        word: example.word.clone(),
        means: example.means.clone(),
        by: example.by.clone(),
    }
}

/// *la table*, *l'école (f)*.
fn with_article(text: &PackText) -> String {
    let mut out = String::new();
    if let Some(article) = &text.article {
        out.push_str(article);
        if !article.ends_with(['\'', '’']) {
            out.push(' ');
        }
    }
    out.push_str(&text.text);
    if let Some(gender) = &text.gender {
        out.push_str(&format!(" ({gender})"));
    }
    out
}

fn fact(label: &str, values: Vec<String>, attribution: String, texts: &Texts) -> Fact {
    Fact {
        label: texts.say(label),
        values,
        attribution,
    }
}

/// Which packs have an item, in the order they are shown, and what has to be said about the packs.
struct Told<'a> {
    by: Vec<(Slot, &'a Pack, PackItem)>,
    said: Vec<String>,
}

impl Told<'_> {
    /// The words of the meaning language that look like this one. Only the shown pack is asked: false
    /// friends belong to a pair of languages.
    fn friends(&self) -> impl Iterator<Item = (&Pack, &FalseFriend)> {
        let packs = self.by.iter();
        packs.flat_map(|(_, pack, item)| item.false_friends.iter().map(move |one| (*pack, one)))
    }
}

/// Asks the packs for an item, also under its older names. The second is asked only for what the first
/// does not have, and the two are never mixed.
fn told<'a>(items: &[&str], lexicon: &Lexicon<'a>) -> Result<Told<'a>, String> {
    let packs = lexicon.packs;
    let texts = &packs.texts;
    let mut told = Told {
        by: Vec::new(),
        said: Vec::new(),
    };
    let mut say = |text: String| {
        if !told.said.contains(&text) {
            told.said.push(text);
        }
    };
    for file in Slot::ALL {
        let pack = match packs.given.state(file) {
            State::Missing => continue,
            State::Damaged => {
                say(texts.say("value.pack-damaged"));
                continue;
            }
            State::TooNew => {
                say(texts.say("value.pack-new"));
                continue;
            }
            State::OtherWords => {
                say(texts.say("value.pack-other"));
                continue;
            }
            State::Ready(pack) => pack,
        };
        if pack.without_texts {
            say(texts.say("value.entry-damaged"));
        }
        if file == Slot::Second && !told.by.is_empty() {
            continue;
        }
        for item in items {
            match lexicon.meant(file, item)? {
                Meant::Nothing => continue,
                Meant::Damaged => say(texts.fill("value.pack-item-damaged", &pack.name)),
                Meant::Item(item) => {
                    if item.incomplete {
                        say(texts.say("value.entry-damaged"));
                    }
                    told.by.push((file, pack, item));
                }
            }
            break;
        }
    }
    Ok(told)
}

/// What the meanings of an item are linked to.
struct Meanings<'a> {
    owners: &'a Owners,
    form: (&'a Dot, &'a str),
    sound: Option<(Dot, String)>,
    region: &'a [String],
    anchors: &'a [String],
    /// Only the first one, as a list needs it.
    brief: bool,
}

#[derive(Default)]
struct Built {
    links: Vec<ItemLink>,
    senses: Vec<Meaning>,
    facts: Vec<Fact>,
    more: bool,
}

impl Meanings<'_> {
    fn build(&self, told: &Told<'_>, lexicon: &Lexicon<'_>, out: &mut Built) -> Result<(), String> {
        let texts = &lexicon.packs.texts;
        let school = told.by.iter().any(|(file, ..)| *file == Slot::School);
        let most = MAX_GROUPS - usize::from(school);
        let mut groups: Vec<String> = Vec::new();
        let every = told.by.iter().flat_map(|(_, pack, item)| {
            let meanings = item.meanings.iter();
            meanings.map(move |meaning| (*pack, meaning))
        });
        let mut names = packs::of_meanings(every, self.anchors).into_iter();
        for (file, pack, item) in &told.by {
            for meaning in &item.meanings {
                if self.brief && !out.senses.is_empty() {
                    return Ok(());
                }
                lexicon.work(work::MEANING)?;
                let group = if *file == Slot::School {
                    pack.name.clone()
                } else {
                    let mut group = group_of(meaning, texts);
                    if !groups.contains(&group) {
                        if groups.len() + 1 >= most {
                            group = texts.say("group.other");
                        }
                        if !groups.contains(&group) {
                            groups.push(group.clone());
                        }
                    }
                    group
                };
                if let Some(Some(name)) = names.next() {
                    self.add(&name, meaning, group, (*file, pack), lexicon, out)?;
                }
            }
        }
        Ok(())
    }

    fn add(
        &self,
        name: &MeaningName,
        meaning: &PackMeaning,
        group: String,
        (file, pack): (Slot, &Pack),
        lexicon: &Lexicon<'_>,
        out: &mut Built,
    ) -> Result<(), String> {
        let texts = &lexicon.packs.texts;
        let own = !meaning.regions.is_empty();
        let regions = regions(if own { &meaning.regions } else { self.region }, texts);
        let place = (!regions.is_empty()).then(|| regions.join(", "));
        let sense = dot(&self.owners.of_meaning("sense", name))?;
        let said: Vec<String> = meaning.texts.iter().map(with_article).collect();
        let first: Vec<&str> = said.iter().take(3).map(String::as_str).collect();
        let text = first.join("; ");
        let form = (
            "form",
            self.form.0.clone(),
            written(WRITING, TEXT, self.form.1),
        );
        let sound = self.sound.as_ref();
        let sound = sound.map(|(dot, ipa)| ("sound", dot.clone(), shown(SOUND, ipa)));
        for (kind, from) in [("written", Some(form)), ("heard", sound)] {
            let Some(from) = from else { continue };
            let mut link = link(
                &self.owners.of_meaning(kind, name),
                kind,
                [from, ("sense", sense.clone(), shown(TEXT, &text))],
                Some(group.clone()),
            )?;
            link.place.clone_from(&place);
            if !self.brief {
                self.owners.meant(&mut link, kind, name, lexicon)?;
            }
            out.links.push(link);
        }
        let asks = meaning.asks.iter().map(|code| pattern_text(code, texts));
        let label = |label: &String| texts.say(&["label.", label].concat());
        out.senses.push(Meaning {
            dot: sense,
            heading: group,
            labels: meaning.labels.iter().map(label).collect(),
            texts: said,
            examples: meaning.examples.iter().map(example).collect(),
            notes: regions
                .into_iter()
                .chain(asks)
                .chain(meaning.notes.iter().cloned())
                .collect(),
            language: pack.meaning_language.clone(),
            from: (file == Slot::Second).then(|| pack.id.clone()),
        });
        Ok(())
    }
}

fn group_of(meaning: &PackMeaning, texts: &Texts) -> String {
    let mut labels = meaning.labels.iter();
    let register = labels.find(|label| REGISTERS.contains(&label.as_str()));
    register.map_or_else(
        || texts.say("group.meanings"),
        |label| capital(&texts.say(&["label.", label].concat())),
    )
}

/// Says that no dictionary is chosen, that a meaning is missing or that a pack could not be used, never
/// one for the other. `parts`: what an expression is made of. Its words have their meanings, so it says that too.
fn say_about_packs(told: Told<'_>, parts: Option<String>, out: &mut Built, packs: &Packs) {
    let texts = &packs.texts;
    let source = || texts.say("source.read");
    if !out.senses.is_empty() {
        if !told.said.is_empty() {
            out.facts
                .push(fact("fact.pack", told.said, source(), texts));
        }
        return;
    }
    let none = [Slot::First, Slot::Second]
        .into_iter()
        .all(|file| matches!(packs.given.state(file), State::Missing));
    let values = if !told.said.is_empty() {
        told.said
    } else if none {
        vec![texts.say("value.no-pack")]
    } else {
        if let Some(parts) = parts {
            let source = texts.say("source.parts");
            out.facts
                .push(fact("fact.made-of", vec![parts], source, texts));
        }
        vec![texts.say("value.missing")]
    };
    out.facts
        .push(fact("fact.meaning", values, source(), texts));
}

/// Who the meanings of an item come from. The rest of a word, such as its gender, is from Wiktionary.
fn attribution(told: &Told<'_>, texts: &Texts) -> String {
    let word = texts.say("source.wiktionary");
    let mut names: Vec<String> = Vec::new();
    for (_, pack, item) in &told.by {
        for source in &pack.sources {
            let name = format!("{}, {}", source.name, source.license);
            let used = item.meanings.iter().any(|one| one.source == source.id);
            if used && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if names.is_empty() {
        return word;
    }
    let meanings = texts.fill("source.meanings", &names.join("; "));
    format!("{meanings}. {}", texts.fill("source.word", &word))
}

/// The links and facts of a word that need no pack.
#[inline(never)]
fn word_facts(
    entry: &Entry,
    form: (&Dot, &str),
    owners: &Owners,
    lexicon: &Lexicon<'_>,
    out: &mut Built,
) -> Result<(), String> {
    let texts = &lexicon.packs.texts;
    let mut add =
        |kind: &str, last: Option<&str>, before: Option<&str>, end: (&str, Dot, Vec<Shown>)| {
            lexicon.work(work::LINK)?;
            let from = ("form", form.0.clone(), written(WRITING, TEXT, form.1));
            let mut link = link(&owners.parts(kind, last), kind, [from, end], None)?;
            owners.stored(&mut link, kind, last, before, lexicon)?;
            out.links.push(link);
            Ok::<_, String>(())
        };
    for ipa in entry.ipa.iter().take(3) {
        let sound = ("sound", dot(&["sound", ipa])?, shown(SOUND, ipa));
        add("reading", Some(ipa), None, sound)?;
    }
    for (kind, values, from) in [
        ("gender", &entry.gender, &entry.gender_from),
        ("plural", &entry.plural, &entry.plural_from),
        ("past", &entry.past, &entry.forms_from),
        ("participle", &entry.participle, &entry.forms_from),
        ("present", &entry.present, &entry.forms_from),
    ] {
        if values.is_empty() {
            continue;
        }
        let joined = values.join(" / ");
        if let Some(from) = from {
            let value = format!("{joined} ({})", reason(from, texts));
            let label = ["kind.", kind].concat();
            let source = texts.say("source.worked-out");
            out.facts.push(fact(&label, vec![value], source, texts));
        } else {
            let end = (
                kind,
                dot(&[kind, &joined])?,
                written(WRITING, TEXT, &joined),
            );
            add(kind, None, None, end)?;
        }
    }
    if entry.auxiliary.iter().any(|aux| aux == "sein") {
        let joined = entry.auxiliary.join(" / ");
        let end = dot(&["auxiliary", &joined])?;
        let end = ("auxiliary", end, written(WRITING, TEXT, &joined));
        add("auxiliary", None, None, end)?;
    }
    for (code, old) in entry.asks.iter().filter_map(pattern_codes) {
        let text = pattern_text(&code, texts);
        let end = ("pattern", dot(&["pattern", &code])?, shown(TEXT, &text));
        add("asks", Some(&code), Some(&old), end)?;
    }
    let mut tell = |label: &str, values: Vec<String>, source: &str| {
        if !values.is_empty() {
            out.facts
                .push(fact(label, values, texts.say(source), texts));
        }
    };
    // *Eis* is not made of *E* and *is*: such parts tell nobody anything.
    let letters = |text: &str| text.chars().count();
    let small = entry.parts.iter().all(|part| letters(&part.text) < 3)
        && entry.parts.iter().any(|part| letters(&part.text) == 1);
    let parts = entry.parts.iter().filter(|_| !small);
    let parts = parts.map(|part| part.text.clone());
    tell("fact.made-of", parts.collect(), "source.parts");
    let ways = entry.contracts.iter().map(|way| {
        let words: Vec<&str> = way.iter().map(|word| word.text.as_str()).collect();
        words.join(" + ")
    });
    tell("fact.made-of", ways.collect(), "source.wiktionary");
    let variant = entry.variant_of.iter().map(|of| {
        let kind = entry.variant.as_ref();
        let kind = kind.map(|kind| format!(" ({})", texts.say(&["variant.", kind].concat())));
        [lemma_of(of), &kind.unwrap_or_default()].concat()
    });
    tell("fact.variant-of", variant.collect(), "source.wiktionary");
    let used = regions(&entry.region, texts);
    tell("fact.used-in", used, "source.wiktionary");
    if entry.incomplete {
        let damaged = vec![texts.say("value.entry-damaged")];
        tell("fact.entry", damaged, "source.wiktionary");
    }
    Ok(())
}

/// What the text said about a word, as `read` gave it back in hints of this kind.
fn noted<'a>(
    kind: &'a str,
    ids: [&'a str; 2],
    hints: &'a [String],
) -> impl Iterator<Item = &'a str> {
    hints.iter().filter_map(move |hint| {
        let rest = hint.strip_prefix(kind)?;
        ids.iter()
            .find_map(|id| rest.strip_prefix(id)?.strip_prefix('/'))
    })
}

fn seen_forms(ids: [&str; 2], hints: &[String], texts: &Texts) -> Vec<String> {
    let mut forms: Vec<String> = Vec::new();
    for form in noted("seen/", ids, hints)
        .flat_map(|codes| codes.split(' '))
        .filter_map(|code| describe_code(code, texts))
    {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

fn finish(out: &mut Built) {
    out.facts.truncate(MAX_FACTS);
    // The same pattern can stand in the dictionary twice; it is one thing to know.
    let mut known = BTreeSet::new();
    out.links
        .retain(|link: &ItemLink| known.insert(link.link.clone()));
    if out.links.len() > MAX_LINKS {
        out.links.truncate(MAX_LINKS);
        out.more = true;
    }
}

fn listed(kind: &str, links: &[ItemLink], main: &BTreeMap<String, LinkEnd>) -> Listed {
    Listed {
        kind: catalog::kind_id(kind),
        scopes: vec![catalog::dictionary_id()],
        levels: Vec::new(),
        unasked: shared::unasked(links, main, &[], &crate::ask::visible),
    }
}

/// How an item was met: what was seen of it, and what the text told the package.
#[derive(Clone, Copy, Default)]
pub struct Met<'a> {
    pub seen: &'a [Dot],
    pub hints: &'a [String],
}

/// The word of today that a name stands for, also an older one. If the word was divided, it is the first
/// of its parts, because an answer has one item for each name.
fn word_of_today(item: &Dot, lexicon: &Lexicon<'_>) -> Result<Option<String>, String> {
    let Some(id) = word_id(item.as_str()) else {
        return Ok(None);
    };
    if lexicon.entry(&id)?.is_some() {
        return Ok(Some(id));
    }
    for name in lexicon.names_of(item.as_str())? {
        if let Some(id) = word_id(&name)
            && lexicon.entry(&id)?.is_some()
        {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// The meanings of the word `id` that pass, under its own name and only to be read: what is known about
/// them is kept with that word, so they are no links here.
fn borrow<'a>(
    id: &str,
    pass: impl Fn(&PackMeaning) -> bool,
    brief: bool,
    lexicon: &Lexicon<'a>,
    out: &mut Built,
) -> Result<Told<'a>, String> {
    let mut told = told(&[word_dot(id)?.as_str()], lexicon)?;
    for (_, _, item) in &mut told.by {
        item.meanings.retain(&pass);
        item.false_friends.clear();
    }
    told.by.retain(|(_, _, item)| !item.meanings.is_empty());
    let owners = Owners::new(Owner::word(id), Vec::new());
    let meanings = Meanings {
        owners: &owners,
        form: (&form_dot(lemma_of(id))?, lemma_of(id)),
        sound: None,
        region: &[],
        anchors: &[],
        brief,
    };
    let mut lent = Built::default();
    meanings.build(&told, lexicon, &mut lent)?;
    for sense in &mut lent.senses {
        sense.heading = lemma_of(id).into();
    }
    out.senses.append(&mut lent.senses);
    Ok(told)
}

/// *ins* means what *in* means, where no pack has a meaning of its own for it.
fn lend<'a>(
    entry: &Entry,
    told: Told<'a>,
    brief: bool,
    lexicon: &Lexicon<'a>,
    out: &mut Built,
) -> Result<Told<'a>, String> {
    let mut words = entry.contracts.iter().flatten();
    let preposition = words.find(|word| word.id.split('/').nth(1) == Some("preposition"));
    match preposition {
        Some(word) => borrow(&word.id, |_| true, brief, lexicon, out),
        None => Ok(told),
    }
}

fn word_item(
    item: &Dot,
    met: Met<'_>,
    brief: bool,
    lexicon: &Lexicon<'_>,
) -> Result<Item, CallError> {
    let texts = &lexicon.packs.texts;
    let id = word_of_today(item, lexicon)?.ok_or(NoAnswer::NoEntry)?;
    let entry = lexicon.entry(&id)?.ok_or(NoAnswer::NoEntry)?;
    let lemma = if entry.lemma.is_empty() {
        lemma_of(&id).to_owned()
    } else {
        entry.lemma.clone()
    };
    let today = word_dot(&id)?;
    let older = if brief {
        Vec::new()
    } else {
        names::older_words(today.as_str(), &id, lexicon)?
    };
    let mut named = vec![today.as_str()];
    let whole = older.iter().filter(|(_, older)| !older.divided);
    named.extend(whole.map(|(_, older)| older.name.as_str()));
    let asked = word_id(item.as_str()).unwrap_or_default();
    let said = noted("said/", [&id, &asked], met.hints);
    let mut said: Vec<String> = said.map(String::from).collect();
    let forms = noted("seen/", [&id, &asked], met.hints);
    let mut codes = forms.flat_map(|codes| codes.split(' ')).peekable();
    let plural = codes.peek().is_some() && codes.all(|code| code.ends_with('p'));
    let mut told = told(&named, lexicon)?;
    // *zu regnen*: this *zu* has no meaning of its own, and *zu groß* is another one.
    let by_rule = said.iter().any(|said| said == ZU);
    if by_rule {
        told.by.clear();
    }
    if plural && entry.class == "article" {
        // *die Karten* is *les cartes*.
        let texts = told
            .by
            .iter_mut()
            .flat_map(|(_, _, item)| &mut item.meanings);
        texts.for_each(|one| one.texts.sort_by_key(|text| !text.plural()));
    }
    let owners = older
        .iter()
        .map(|(id, older)| (Owner::word(id), older.divided));
    let owners = Owners::new(Owner::word(&id), owners.collect());
    let form = form_dot(&lemma)?;
    let sound = entry.ipa.first();
    let sound = sound.map(|ipa| Ok::<_, String>((dot(&["sound", ipa])?, ipa.clone())));
    let mut built = Built::default();
    word_facts(&entry, (&form, &lemma), &owners, lexicon, &mut built)?;
    let meanings = Meanings {
        owners: &owners,
        form: (&form, &lemma),
        sound: sound.transpose()?,
        region: &entry.region,
        anchors: &entry.anchors,
        brief,
    };
    meanings.build(&told, lexicon, &mut built)?;
    let told = if built.senses.is_empty() {
        lend(&entry, told, brief, lexicon, &mut built)?
    } else {
        told
    };
    if built.senses.is_empty()
        && entry.separable == Some(true)
        && let (Some(prefix), Some(base)) = (&entry.prefix, &entry.base)
    {
        let parts = vec![format!("{prefix} + {}", lemma_of(base))];
        let source = texts.say("source.parts");
        built.facts.push(fact("fact.made-of", parts, source, texts));
    }
    let friends = told.friends().map(|(pack, one)| {
        let language = &pack.meaning_language_name;
        format!("{} ({}) – {language}", one.word, one.means)
    });
    let friends: Vec<String> = friends.collect();
    if !friends.is_empty() {
        let source = texts.say("source.read");
        let friends = fact("fact.false-friend", friends, source, texts);
        built.facts.push(friends);
    }
    // *zum* is *zu + dem* or *zu + einem*, and the text can say which.
    for fact in &mut built.facts {
        if fact.values.len() > 1
            && let Some(one) = said.iter().position(|one| fact.values.contains(one))
        {
            fact.values = vec![said.remove(one)];
        }
    }
    if by_rule {
        said = vec![texts.say("rule.zu-infinitive.name")];
    }
    if !said.is_empty() {
        let source = texts.say("source.read");
        built
            .facts
            .push(fact("fact.in-sentence", said, source, texts));
    }
    let forms = seen_forms([&id, &asked], met.hints, texts);
    if !forms.is_empty() {
        let label = if forms.len() > 1 {
            "fact.possible-in-sentence"
        } else {
            "fact.in-sentence"
        };
        built
            .facts
            .push(fact(label, forms, texts.say("source.read"), texts));
    }
    let attribution = attribution(&told, texts);
    if !by_rule {
        say_about_packs(told, None, &mut built, lexicon.packs);
    }
    finish(&mut built);
    let main = main_links(&built.links, met.seen, texts)?;
    let mut title = written(WRITING, TEXT, &lemma);
    title.extend(entry.ipa.first().map(|ipa| Shown {
        ch: SOUND.into(),
        v: ipa.clone(),
        span: None,
        writing: None,
    }));
    let class = if entry.class.is_empty() {
        id.split('/').nth(1).unwrap_or_default()
    } else {
        &entry.class
    };
    Ok(Item {
        item: item.clone(),
        label: class_label(class, texts),
        shown: title,
        listed: Some(listed("word", &built.links, &main)),
        main,
        links: built.links,
        more: built.more,
        senses: built.senses,
        presentation: None,
        facts: built.facts,
        not_studied: false,
        per_million: None,
        attribution,
    })
}

fn rule_item(item: &Dot, name: &str, met: Met<'_>, texts: &Texts) -> Result<Item, String> {
    if !RULES.contains(&name) {
        return Err("This package has no such rule".into());
    }
    let say = |what: &str| texts.say(&["rule.", name, ".", what].concat());
    let links = vec![link(
        &["rule", name],
        "rule",
        [
            (
                "form",
                dot(&["pattern", name])?,
                shown(TEXT, &say("pattern")),
            ),
            ("use", dot(&["use", name])?, shown(TEXT, &say("does"))),
        ],
        None,
    )?];
    let main = main_links(&links, met.seen, texts)?;
    Ok(Item {
        item: item.clone(),
        label: texts.say("class.rule"),
        shown: shown(TEXT, &say("name")),
        listed: Some(listed("rule", &links, &main)),
        main,
        links,
        more: false,
        senses: Vec::new(),
        presentation: None,
        facts: Vec::new(),
        not_studied: false,
        per_million: None,
        attribution: texts.say("source.rules"),
    })
}

/// A verb that an expression only adds small words to.
struct Verb {
    id: String,
    sich: bool,
}

/// The verb whose meanings say what an expression means: *sich auf etwas freuen* and *nach etwas schmecken* have
/// no word of their own beside it. *sich in die Hosen machen* has some, and then the verb alone says nothing.
fn verb_of(pattern: &Pattern, lexicon: &Lexicon<'_>) -> Result<Option<Verb>, String> {
    let small = |piece: &Piece| {
        let verb = matches!(piece, Piece::Word { class, .. } if *class == Class::Verb);
        verb || piece.preposition() || matches!(piece, Piece::Reflexive | Piece::Open { .. })
    };
    let sich = |piece: &Piece| matches!(piece, Piece::Reflexive);
    let sich = pattern.pieces.iter().any(sich);
    let open = |piece: &Piece| matches!(piece, Piece::Open { .. });
    if !sich && !pattern.pieces.iter().any(open) || !pattern.pieces.iter().all(small) {
        return Ok(None);
    }
    let Some((_, _, lemma)) = pattern.verb() else {
        return Ok(None);
    };
    let lines = lexicon.lines(lemma)?;
    let verbs = lines.iter().filter(|line| line.kind == Class::Verb);
    let ids = verbs.filter(|line| line.folded_lemma() == lemma);
    let ids: BTreeSet<&str> = ids.map(|line| line.id.as_str()).collect();
    let only = ids.first().filter(|_| ids.len() == 1);
    Ok(only.map(|id| Verb {
        id: (*id).to_owned(),
        sich,
    }))
}

/// The words of an expression without its gaps: *an + der + Ecke*.
fn made_of(pattern: &Pattern) -> Option<String> {
    let words: Vec<&str> = pattern.name.split(' ').collect();
    let said = |piece: &Piece| !matches!(piece, Piece::Open { .. } | Piece::Words);
    let pieces = words.iter().zip(&pattern.pieces);
    let own: Vec<&str> = pieces
        .filter(|(_, piece)| said(piece))
        .map(|(word, _)| *word)
        .collect();
    (words.len() == pattern.pieces.len() && own.len() > 1).then(|| own.join(" + "))
}

/// The word that the expression with this name is kept under: the basic form of one of its words, which the name
/// need not show: *es gibt* is under *geben*. A hint only saves the search.
fn key_of_expression(
    name: &str,
    hints: &[String],
    lexicon: &Lexicon<'_>,
) -> Result<Option<String>, String> {
    let under = |key: &str| -> Result<bool, String> {
        Ok(lexicon.patterns(key)?.iter().any(|one| one.name == name))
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
        if under(word)? {
            return Ok(Some(word.clone()));
        }
    }
    let mut tried = words.clone();
    for word in &words {
        for line in lexicon.lines(word)?.iter() {
            let lemma = line.folded_lemma();
            if tried.iter().any(|known| known == lemma) {
                continue;
            }
            if under(lemma)? {
                return Ok(Some(lemma.to_owned()));
            }
            tried.push(lemma.to_owned());
        }
    }
    Ok(None)
}

/// Whether the dictionary has a fixed expression with exactly this name.
pub fn has_expression(name: &str, lexicon: &Lexicon<'_>) -> Result<bool, String> {
    Ok(name.contains(' ') && key_of_expression(name, &[], lexicon)?.is_some())
}

/// An item that is only a form with its meanings.
struct Plain<'a> {
    kind: &'a str,
    label: &'a str,
    title: &'a str,
    owners: Owners,
    facts: Vec<Fact>,
    /// The verb whose meanings are shown if no pack has one of its own.
    verb: Option<Verb>,
    /// What it is made of, said if it has no meaning at all.
    parts: Option<String>,
}

impl Plain<'_> {
    fn item(
        self,
        item: &Dot,
        told: Told<'_>,
        met: Met<'_>,
        lexicon: &Lexicon<'_>,
    ) -> Result<Item, String> {
        let texts = &lexicon.packs.texts;
        let mut built = Built {
            facts: self.facts,
            ..Built::default()
        };
        let meanings = Meanings {
            owners: &self.owners,
            form: (&form_dot(self.title)?, self.title),
            sound: None,
            region: &[],
            anchors: &[],
            brief: false,
        };
        meanings.build(&told, lexicon, &mut built)?;
        let mut told = told;
        if let Some(Verb { id, sich }) = self.verb.filter(|_| built.senses.is_empty()) {
            let fits = |meaning: &PackMeaning| {
                let has = |label: &str| meaning.labels.iter().any(|own| own == label);
                has("reflexive") == sich && !(sich && has("transitive"))
            };
            told = borrow(&id, fits, false, lexicon, &mut built)?;
            // Not every pack says which meanings go with *sich*.
            if built.senses.is_empty() {
                told = borrow(&id, |_| true, false, lexicon, &mut built)?;
            }
        }
        let attribution = attribution(&told, texts);
        say_about_packs(told, self.parts, &mut built, lexicon.packs);
        finish(&mut built);
        let main = main_links(&built.links, met.seen, texts)?;
        Ok(Item {
            item: item.clone(),
            label: texts.say(self.label),
            shown: written(WRITING, TEXT, self.title),
            listed: Some(listed(self.kind, &built.links, &main)),
            main,
            links: built.links,
            more: built.more,
            senses: built.senses,
            presentation: None,
            facts: built.facts,
            not_studied: false,
            per_million: None,
            attribution,
        })
    }
}

fn expression_item(
    item: &Dot,
    asked: &str,
    met: Met<'_>,
    lexicon: &Lexicon<'_>,
) -> Result<Item, CallError> {
    let mut name = asked.to_owned();
    let mut divided = false;
    let mut key = key_of_expression(&name, met.hints, lexicon)?;
    if key.is_none() {
        let today = lexicon.names_of(item.as_str())?;
        divided = today.len() > 1;
        let today = today.first().and_then(|name| parts_of(name, "expression"));
        name = today.map(|parts| parts.join("/")).unwrap_or_default();
        if !name.is_empty() {
            key = key_of_expression(&name, &[], lexicon)?;
        }
    }
    let key = key.ok_or(NoAnswer::NoEntry)?;
    let patterns = lexicon.patterns(&key)?;
    let pattern = patterns.iter().find(|one| one.name == name);
    let verb = pattern.map(|one| verb_of(one, lexicon)).transpose()?;
    let possible = met.hints.contains(&doubt_hint(asked));
    let possible = possible.then(|| {
        let texts = &lexicon.packs.texts;
        let source = texts.say("source.read");
        fact(
            "fact.possible-in-sentence",
            vec![name.clone()],
            source,
            texts,
        )
    });
    let older = (name != asked).then(|| (Owner::expression(asked), divided));
    let plain = Plain {
        kind: "expression",
        label: "class.expression",
        title: &name,
        owners: Owners::new(Owner::expression(&name), older.into_iter().collect()),
        facts: possible.into_iter().collect(),
        verb: verb.flatten(),
        parts: pattern.and_then(made_of),
    };
    let told = told(&[expression_dot(&name)?.as_str()], lexicon)?;
    Ok(plain.item(item, told, met, lexicon)?)
}

/// A name says that it is one, and of what. It has no link, so nobody is asked about it and no list has it.
fn name_item(item: &Dot, parts: &[String], lexicon: &Lexicon<'_>) -> Result<Item, CallError> {
    let texts = &lexicon.packs.texts;
    let known = |name: &str, sort: &str| -> Result<bool, String> {
        let last = name.rsplit(' ').next().unwrap_or(name);
        let known = lexicon.known(&fold(last))?;
        let mut names = known.names.iter();
        Ok(names.any(|line| line.lemma() == name && line.mark() == Some(sort)))
    };
    let [name, sort] = parts else {
        return Err(NoAnswer::NoEntry.into());
    };
    if !known(name, sort)? {
        return Err(NoAnswer::NoEntry.into());
    }
    Ok(Item {
        item: item.clone(),
        label: texts.say(&["class.name-", sort].concat()),
        shown: written(WRITING, TEXT, name),
        listed: None,
        main: BTreeMap::new(),
        links: Vec::new(),
        more: false,
        senses: Vec::new(),
        presentation: None,
        facts: Vec::new(),
        not_studied: true,
        per_million: None,
        attribution: texts.say("source.wiktionary"),
    })
}

const ADDED: &str = "pack:";

/// A word that only a pack has, such as one a school added.
fn added_item(item: &Dot, met: Met<'_>, lexicon: &Lexicon<'_>) -> Result<Item, CallError> {
    let name = item.as_str().strip_prefix(ADDED);
    let (id, word) = name
        .and_then(|name| name.split_once('/'))
        .ok_or(NoAnswer::NoEntry)?;
    let mut told = told(&[item.as_str()], lexicon)?;
    told.by
        .retain(|(_, pack, item)| pack.id == id && item.word.is_some());
    let own = told.by.first();
    let Some((file, pack, record, own)) =
        own.and_then(|(file, pack, item)| Some((*file, *pack, item, item.word.as_ref()?)))
    else {
        return Err(told
            .said
            .pop()
            .map_or(NoAnswer::NoEntry.into(), CallError::from));
    };
    let facts = own.facts.iter().take(8).map(|one| Fact {
        label: one.label.clone(),
        values: vec![one.value.clone()],
        attribution: pack.name.clone(),
    });
    let mut older = Vec::new();
    for old in &record.was {
        let before = old.strip_prefix(ADDED).and_then(|old| old.strip_prefix(id));
        let before = before.and_then(|before| before.strip_prefix('/'));
        if let Some(before) = before.filter(|before| *before != word)
            && lexicon.was_renamed(file, old, item.as_str())?
        {
            older.push((Owner::added(id, &unescape(before)), false));
        }
    }
    let title = own.title.clone();
    let plain = Plain {
        kind: "word",
        label: "class.own-word",
        title: &title,
        owners: Owners::new(Owner::added(id, &unescape(word)), older),
        facts: facts.collect(),
        verb: None,
        parts: None,
    };
    Ok(plain.item(item, told, met, lexicon)?)
}

/// The word of another language that a false friend looks like. It is not German and nobody is asked
/// about it.
struct Lookalike<'a> {
    language: &'a str,
    label: &'a str,
    word: &'a str,
    means: &'a str,
    /// The pack that names it and the parts of the German word it stands at. *mal* beside *Mal* is not *mal* beside
    /// the adverb. The names from before there were packs do not say it.
    at: Option<(&'a str, &'a [String])>,
    attribution: String,
}

impl Lookalike<'_> {
    fn item(self, item: &Dot) -> Result<Item, String> {
        let Self {
            language,
            word,
            means,
            at,
            ..
        } = self;
        let named = |kind: &'static str| -> Vec<&str> {
            let Some((pack, id)) = at else {
                return vec![kind, word, means];
            };
            let id = id.iter().map(String::as_str);
            [kind, language, word, pack].into_iter().chain(id).collect()
        };
        let mut link = link(
            &named(if at.is_some() { "lookalike" } else { "english" }),
            "written",
            [
                (
                    "form",
                    dot(&["lookalike-form", language, word])?,
                    written(language, TEXT, word),
                ),
                ("sense", dot(&named("lookalike-sense"))?, shown(TEXT, means)),
            ],
            None,
        )?;
        if at.is_some() {
            // Neither says at which German word, so what was known under it belongs to none of them alone.
            let mut older = vec![shared::name(NAME, &["lookalike", language, word])];
            if language == ENGLISH {
                older.push(shared::name(NAME, &["english", word, means]));
            }
            // What is too long for a name was never one.
            let older = older.iter().map(|name| Link::parse(name));
            link.split_from.extend(older.flatten());
        }
        Ok(Item {
            item: item.clone(),
            label: self.label.into(),
            shown: written(language, TEXT, word),
            listed: None,
            main: BTreeMap::new(),
            links: vec![link],
            more: false,
            senses: Vec::new(),
            presentation: None,
            facts: Vec::new(),
            not_studied: true,
            per_million: None,
            attribution: self.attribution,
        })
    }
}

const ENGLISH: &str = "en";

/// The item names the German word too, because the pack keeps the lookalike there.
fn lookalike_item(item: &Dot, parts: &[String], lexicon: &Lexicon<'_>) -> Result<Item, CallError> {
    let [language, word, id @ ..] = parts else {
        return Err(NoAnswer::NoEntry.into());
    };
    let told = told(&[word_dot(&id.join("/"))?.as_str()], lexicon)?;
    let mut friends = told.friends();
    let (pack, friend) = friends
        .find(|(pack, one)| pack.meaning_language == *language && one.word == *word)
        .ok_or(NoAnswer::NoEntry)?;
    let lookalike = Lookalike {
        language,
        label: &pack.meaning_language_name,
        word,
        means: &friend.means,
        at: Some((&pack.id, id)),
        attribution: pack.attribution.clone(),
    };
    Ok(lookalike.item(item)?)
}

/// One item with its links, of any kind this package names.
pub fn inspect(item: &Dot, met: Met<'_>, lexicon: &Lexicon<'_>) -> Result<Item, CallError> {
    let parts = |kind: &str| parts_of(item.as_str(), kind);
    if item.as_str().starts_with(ADDED) {
        return added_item(item, met, lexicon);
    }
    if parts("word").is_some() {
        return word_item(item, met, false, lexicon);
    }
    if let Some(parts) = parts("name") {
        return name_item(item, &parts, lexicon);
    }
    if let Some(parts) = parts("rule") {
        return Ok(rule_item(
            item,
            &parts.join("/"),
            met,
            &lexicon.packs.texts,
        )?);
    }
    if let Some(parts) = parts("expression") {
        return expression_item(item, &parts.join("/"), met, lexicon);
    }
    if let Some(parts) = parts("lookalike") {
        return lookalike_item(item, &parts, lexicon);
    }
    // The name of a lookalike from before there were packs says all there is to know about it.
    if let Some([word, means]) = parts("english").as_deref() {
        let lookalike = Lookalike {
            language: ENGLISH,
            label: "English",
            word,
            means,
            at: None,
            attribution: lexicon.packs.texts.say("source.wiktionary"),
        };
        return Ok(lookalike.item(item)?);
    }
    Err("Not an item of the German package".into())
}

/// The items up to the first one that cannot be answered. `next` names that one, so the caller keeps the
/// good ones before it and learns the reason when it goes on from there.
fn items(items: &[Dot], met: Met<'_>, lexicon: &Lexicon<'_>) -> Result<LinksPage, CallError> {
    let mut found = Vec::new();
    for item in items.iter().take(PAGE) {
        match inspect(item, met, lexicon) {
            Ok(item) => found.push(item),
            Err(error) if found.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    Ok(LinksPage {
        next: items.get(found.len()).map(ToString::to_string),
        items: found,
        bridges: Vec::new(),
        total: None,
    })
}

/// The answer to `links`. If the items asked for do not fit into one message, the later ones are left for
/// the next call.
pub fn answer(request: LinksRequest, lexicon: &Lexicon<'_>) -> Result<Output, CallError> {
    let by_name = matches!(request, LinksRequest::Items { .. });
    let mut page = find(request, lexicon)?;
    let mut answer = output(&page)?;
    while by_name && page.items.len() > 1 && answer.get().len() > MAX_ANSWER {
        let rest = page.items.split_off(page.items.len() / 2);
        page.next = rest.first().map(|item| item.item.to_string());
        answer = output(&page)?;
    }
    Ok(answer)
}

fn find(request: LinksRequest, lexicon: &Lexicon<'_>) -> Result<LinksPage, CallError> {
    match request {
        LinksRequest::Items {
            items: asked,
            seen,
            hints,
        } => {
            let met = Met {
                seen: &seen,
                hints: &hints,
            };
            items(&asked, met, lexicon)
        }
        LinksRequest::Page { after, limit } => page(after.as_deref(), limit, lexicon),
        LinksRequest::Around { item, after } => around(&item, after.as_deref(), lexicon),
    }
}

const ENTRIES: &str = "entry/";

/// Entries of the whole dictionary in order. A list shows little of each, so their links stay out.
fn page(after: Option<&str>, limit: u32, lexicon: &Lexicon<'_>) -> Result<LinksPage, CallError> {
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
        let mut item = word_item(&word_dot(id)?, Met::default(), true, lexicon)?;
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
    item.main.get(&ability_id(ability))
}

/// Items near this one: its parts, words of the same base, words written or sounding the same,
/// and the word of the meaning language a false friend looks like. Their strengths are not measured, so none is
/// claimed.
fn around(item: &Dot, after: Option<&str>, lexicon: &Lexicon<'_>) -> Result<LinksPage, CallError> {
    let center = inspect(item, Met::default(), lexicon)?;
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
    if let Some(id) = word_of_today(item, lexicon)? {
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
        for (pack, friend) in told(&[word_dot(&id)?.as_str()], lexicon)?.friends() {
            let mut parts = vec!["lookalike", &pack.meaning_language, &friend.word];
            parts.extend(id.split('/'));
            add(dot(&parts)?, "false-friend");
        }
    }
    let start = skip.unwrap_or(0);
    let sense = end("sense")?;
    let mut items: Vec<Item> = Vec::new();
    let mut bridges = Vec::new();
    for (other, kind) in near.iter().skip(start).take(PAGE) {
        let other_item = match items.iter().find(|i| i.item == *other) {
            Some(found) => found.clone(),
            None => inspect(other, Met::default(), lexicon)?,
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
