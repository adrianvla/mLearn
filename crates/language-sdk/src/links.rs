//! Names, links and questions that work the same in every language. A package says what its links
//! are; this shows one end, asks for the other, and works out what that gives away.
use mlearn_core::{
    choice_mix,
    history::{
        Dot, End, EndMeaning, Got, Link, LinkEnd, LinkUse, Need, Response, Scaffold, ScaffoldKind, Share, Shown, WritingTag,
    },
    package::{
        Ability, AskPage, AskRequest, AskedPart, CheckRequest, CheckResult, CheckedPart, ItemLink,
        Options, OwnContent, Question,
    },
    ChoiceOption, ResponseSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const TEXT: &str = "text";
pub const SOUND: &str = "sound";

const SELF_REPORT: &str = "Dictionary facts, not the meaning in one sentence. You rate yourself.";
const CHOICE: &str = "The other options come from the same list. Recognizing one of a few is easier than recalling it.";

/// A name of several parts, such as `ja:form/橋`. The signs that separate parts, or that the
/// core reserves, are escaped.
#[must_use]
pub fn name(package: &str, parts: &[&str]) -> String {
    let mut name = String::with_capacity(64);
    name.push_str(package);
    for (at, part) in parts.iter().enumerate() {
        name.push(if at == 0 { ':' } else { '/' });
        for letter in part.chars() {
            match letter {
                '%' => name.push_str("%25"),
                '/' => name.push_str("%2F"),
                '>' => name.push_str("%3E"),
                '#' => name.push_str("%23"),
                _ => name.push(letter),
            }
        }
    }
    name
}

pub fn dot(package: &str, parts: &[&str]) -> Result<Dot, String> {
    Dot::parse(&name(package, parts)).map_err(|error| error.to_string())
}

pub fn end(name: &str) -> Result<End, String> {
    End::parse(name).map_err(|error| error.to_string())
}

#[must_use]
pub fn shown(channel: &str, value: &str) -> Vec<Shown> {
    vec![Shown {
        ch: channel.into(),
        v: value.into(),
        span: None,
        writing: None,
    }]
}

/// The writing of a package's own texts, for its description.
pub fn writing(tag: &str) -> Result<WritingTag, String> {
    WritingTag::parse(tag).map_err(|error| error.to_string())
}

/// The same for a text in the language itself. A tag that is not well formed is refused with the
/// description, before anything is shown.
#[must_use]
pub fn written(tag: &str, channel: &str, value: &str) -> Vec<Shown> {
    let mut all = shown(channel, value);
    for shown in &mut all {
        shown.writing = WritingTag::parse(tag).ok();
    }
    all
}

pub fn link(
    package: &str,
    parts: &[&str],
    kind: &str,
    ends: [(&str, Dot, Vec<Shown>); 2],
    group: Option<String>,
) -> Result<ItemLink, String> {
    let ends = ends.map(|(name, dot, shown)| Ok((end(name)?, EndMeaning { dot, shown })));
    Ok(ItemLink {
        link: Link::parse(&name(package, parts)).map_err(|error| error.to_string())?,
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

/// The first link of each ability's kind stands for it. The order is the one of the abilities.
#[must_use]
pub fn main_links(links: &[ItemLink], abilities: &[Ability]) -> Vec<(String, LinkEnd)> {
    let main = abilities.iter().filter_map(|ability| {
        let link = links.iter().find(|link| link.kind == ability.kind)?;
        let main = LinkEnd {
            link: link.link.clone(),
            end: ability.end.clone(),
        };
        Some((ability.id.clone(), main))
    });
    main.collect()
}

/// The learner's own card. Its links are named by the card and not by its text, so an edited
/// card keeps its history. `kinds` names each kind with its two ends out of `form`, `sound` and
/// `sense`. `tag` is the writing of the form and the sound; the learner may write a meaning in
/// any language.
pub fn own_links(
    package: &str,
    tag: Option<&str>,
    own: &OwnContent,
    kinds: &[(&str, [&str; 2])],
) -> Result<Vec<ItemLink>, String> {
    let given = |text: &str| !text.trim().is_empty();
    let spoken = if given(&own.sound) {
        &own.sound
    } else {
        &own.form
    };
    let mut links = Vec::new();
    for (kind, ends) in kinds {
        let texts = ends.map(|end| match end {
            "form" => (TEXT, own.form.trim()),
            // Without a sound of its own, form and sound are the same text and nothing links them.
            "sound" if ends.contains(&"form") => (SOUND, own.sound.trim()),
            "sound" => (SOUND, spoken.trim()),
            _ => (TEXT, own.meaning.trim()),
        });
        if texts.iter().any(|(_, text)| text.is_empty()) {
            continue;
        }
        let [first, second] = [0, 1].map(|at| {
            let (channel, text) = texts[at];
            let tag = tag.filter(|_| matches!(ends[at], "form" | "sound"));
            let text = tag.map_or_else(|| shown(channel, text), |tag| written(tag, channel, text));
            dot(package, &["own", &own.id, ends[at]]).map(|dot| (ends[at], dot, text))
        });
        links.push(link(
            package,
            &["own", &own.id, kind],
            kind,
            [first?, second?],
            None,
        )?);
    }
    Ok(links)
}

/// The links of the learner's own card for the history. They name the card and hold none of its
/// text, because a definition is never erased.
#[must_use]
pub fn without_text(links: &[ItemLink], card: &str) -> Vec<ItemLink> {
    let mut links = links.to_vec();
    let ends = links.iter_mut().flat_map(|link| link.ends.values_mut());
    for shown in ends.flat_map(|end| &mut end.shown) {
        shown.v = card.into();
        shown.writing = None;
    }
    links
}

/// What the questions are about, and how the language reads.
pub struct Subject<'a> {
    /// As the card shows them.
    pub links: &'a [ItemLink],
    /// The same links as the package explains them, for the history.
    pub meant: &'a [ItemLink],
    /// Asked if the request names no links.
    pub main: &'a [LinkEnd],
    pub abilities: &'a [Ability],
    pub attribution: &'a str,
    /// Kinds of link that cannot be asked yet.
    pub unasked: &'a [&'a str],
    /// Whether an answer can be read off a cue, such as in another script.
    pub visible: &'a dyn Fn(&str, &str) -> bool,
}

/// Everything needed to judge an answer without the question.
#[derive(Deserialize, Serialize)]
struct Task {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item: Option<Dot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own: Option<String>,
    links: Vec<LinkEnd>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    options: Option<Options>,
}

struct Asked<'a> {
    kind: &'a str,
    link: LinkEnd,
    cue: &'a EndMeaning,
    answer: &'a EndMeaning,
}

fn text(shown: &[Shown]) -> String {
    let values: Vec<_> = shown.iter().map(|shown| shown.v.as_str()).collect();
    values.join("\n")
}

fn is_heard(shown: &[Shown]) -> bool {
    shown.iter().any(|shown| shown.ch == SOUND)
}

fn split<'a>(links: &'a [ItemLink], wanted: &LinkEnd) -> Option<Asked<'a>> {
    let link = links.iter().find(|link| link.link == wanted.link)?;
    let answer = link.ends.get(&wanted.end)?;
    let (_, cue) = link.ends.iter().find(|(end, _)| **end != wanted.end)?;
    Some(Asked {
        kind: &link.kind,
        link: wanted.clone(),
        cue,
        answer,
    })
}

fn fair<'a>(
    links: &'a [ItemLink],
    wanted: &LinkEnd,
    unasked: &[&str],
    visible: &dyn Fn(&str, &str) -> bool,
    recorded: bool,
) -> Option<Asked<'a>> {
    split(links, wanted).filter(|asked| {
        !unasked.contains(&asked.kind)
            && (recorded || !is_heard(&asked.cue.shown))
            && !visible(&text(&asked.answer.shown), &text(&asked.cue.shown))
    })
}

/// The abilities of an item that `ask` would leave out, so that a list can say so.
pub fn unasked(
    links: &[ItemLink],
    main: &BTreeMap<String, LinkEnd>,
    kinds: &[&str],
    visible: &dyn Fn(&str, &str) -> bool,
) -> Vec<String> {
    main.iter()
        .filter(|(_, link)| fair(links, link, kinds, visible, false).is_none())
        .map(|(ability, _)| ability.clone())
        .collect()
}

/// One question for each cue. What cannot be asked fairly is named as left out: a kind the
/// language does not ask, a sound without a recording, an answer that stands in the cue.
/// `other` gives the links of another item, for options.
pub fn ask(
    request: &AskRequest,
    subject: &Subject<'_>,
    other: &dyn Fn(&Dot) -> Result<Vec<ItemLink>, String>,
) -> Result<AskPage, String> {
    let recorded = request.own.as_ref().is_some_and(|own| own.audio.is_some());
    let wanted = if request.links.is_empty() {
        subject.main
    } else {
        &request.links
    };
    let mut left_out = Vec::new();
    let mut together: Vec<Vec<Asked<'_>>> = Vec::new();
    for link in wanted {
        let fair = fair(
            subject.links,
            link,
            subject.unasked,
            subject.visible,
            recorded,
        );
        let Some(asked) = fair else {
            left_out.push(link.clone());
            continue;
        };
        let same = together
            .iter_mut()
            .find(|parts| parts[0].cue.dot == asked.cue.dot);
        match same {
            Some(parts) => parts.push(asked),
            None => together.push(vec![asked]),
        }
    }
    let questions = together
        .iter()
        .map(|parts| question(request, subject, parts, other))
        .collect::<Result<_, _>>()?;
    Ok(AskPage {
        questions,
        left_out,
    })
}

fn question(
    request: &AskRequest,
    subject: &Subject<'_>,
    parts: &[Asked<'_>],
    other: &dyn Fn(&Dot) -> Result<Vec<ItemLink>, String>,
) -> Result<Question, String> {
    let cue = parts[0].cue;
    let mut known: BTreeSet<_> = parts.iter().map(|part| &part.answer.dot).collect();
    known.insert(&cue.dot);
    let (mut gives, mut reveals) = (BTreeMap::new(), BTreeMap::new());
    for link in subject.links {
        for (end, meaning) in &link.ends {
            let this = LinkEnd {
                link: link.link.clone(),
                end: end.clone(),
            };
            let stands_in_cue = (subject.visible)(&text(&meaning.shown), &text(&cue.shown));
            if meaning.dot == cue.dot || stands_in_cue {
                gives.insert(this.clone(), Share::All);
            }
            if link.ends.values().all(|end| known.contains(&end.dot)) {
                reveals.insert(this, Share::All);
            }
        }
    }
    let mut answer = Vec::new();
    let mut asked = Vec::with_capacity(parts.len());
    for part in parts {
        for shown in &part.answer.shown {
            // A sound is answered in writing; the recording belongs to the card.
            let mut shown = shown.clone();
            if shown.ch == SOUND {
                shown.ch = TEXT.into();
            }
            if !answer.contains(&shown) {
                answer.push(shown);
            }
        }
        let mut abilities = subject.abilities.iter();
        let ability =
            abilities.find(|ability| ability.kind == part.kind && ability.end == part.link.end);
        asked.push(AskedPart {
            id: part.link.to_string(),
            label: ability.map_or_else(String::new, |ability| ability.label.clone()),
            ability: ability.map(|ability| ability.id.clone()),
            need: Need::Link(LinkUse {
                of: part.link.clone(),
                number: None,
            }),
        });
    }
    let recording = request.own.as_ref().and_then(|own| own.audio.as_deref());
    let task = Task {
        item: request.item.clone(),
        own: request.own.as_ref().map(|own| own.id.clone()),
        links: parts.iter().map(|part| part.link.clone()).collect(),
        options: request.options.clone(),
    };
    let asked_links = subject.meant.iter();
    let mut links: Vec<_> = asked_links
        .filter(|link| parts.iter().any(|part| part.link.link == link.link))
        .cloned()
        .collect();
    let (response, stands_for, limitations) = match &request.options {
        None => (ResponseSpec::SelfReport, BTreeMap::new(), SELF_REPORT),
        Some(options) => {
            let choices = choices(request, options, parts, other)?;
            links.extend(choices.links);
            let options = choices.options;
            (ResponseSpec::ChoiceId { options }, choices.stands_for, CHOICE)
        }
    };
    Ok(Question {
        task: serde_json::to_string(&task).map_err(|error| error.to_string())?,
        cue: match recording.filter(|_| is_heard(&cue.shown)) {
            Some(recording) => shown(SOUND, recording),
            None => cue.shown.clone(),
        },
        answer,
        parts: asked,
        links,
        scaffolds: vec![
            Scaffold {
                kind: ScaffoldKind::Cue,
                gives,
            },
            Scaffold {
                kind: ScaffoldKind::Solution,
                gives: reveals,
            },
        ],
        offered: Vec::new(),
        response,
        stands_for,
        attribution: subject.attribution.into(),
        limitations: limitations.into(),
    })
}

/// Where the right option stands. It depends on the link, so no position is favoured.
fn right_place(options: &Options, link: &LinkEnd) -> usize {
    let count = options.others.len() as u64 + 1;
    (choice_mix(options.seed, &link.to_string(), u64::MAX) % count) as usize
}

struct Choices {
    options: Vec<ChoiceOption>,
    stands_for: BTreeMap<String, LinkEnd>,
    /// The links of the wrong ones.
    links: Vec<ItemLink>,
}

fn choices(
    request: &AskRequest,
    options: &Options,
    parts: &[Asked<'_>],
    other: &dyn Fn(&Dot) -> Result<Vec<ItemLink>, String>,
) -> Result<Choices, String> {
    let [part] = parts else {
        return Err("Options are for one link at a time".into());
    };
    let mut others = options.others.iter();
    if !(1..=7).contains(&others.len()) || others.any(|other| Some(other) == request.item.as_ref())
    {
        return Err("Options need one to seven other items".into());
    }
    let writing = |shown: &[Shown]| shown.first().and_then(|shown| shown.writing.clone());
    let mut labels = Vec::with_capacity(options.others.len() + 1);
    let mut wrong = Vec::with_capacity(options.others.len());
    for item in &options.others {
        let mut links = other(item)?.into_iter();
        let same = links.find(|link| link.kind == part.kind);
        let same = same.ok_or("An option has no such link")?;
        let end = same.ends.get(&part.link.end);
        let shown = &end.ok_or("An option has no such link")?.shown;
        let of = LinkEnd {
            link: same.link.clone(),
            end: part.link.end.clone(),
        };
        labels.push((text(shown), writing(shown), of));
        wrong.push(same);
    }
    let right = &part.answer.shown;
    let right = (text(right), writing(right), part.link.clone());
    labels.insert(right_place(options, &part.link), right);
    if labels.iter().map(|(label, ..)| label).collect::<BTreeSet<_>>().len() != labels.len() {
        return Err("Two options look the same".into());
    }
    let mut stands_for = BTreeMap::new();
    let mut options = Vec::with_capacity(labels.len());
    for (at, (label, writing, of)) in labels.into_iter().enumerate() {
        let id = (at + 1).to_string();
        stands_for.insert(id.clone(), of);
        options.push(ChoiceOption { id, label, writing });
    }
    Ok(Choices {
        options,
        stands_for,
        links: wrong,
    })
}

/// Judges a question with options. The learner judges every other question made here.
pub fn check(request: &CheckRequest) -> Result<CheckResult, String> {
    let task: Task =
        serde_json::from_str(&request.task).map_err(|_| "Not a question of this package")?;
    let (Some(options), [link]) = (&task.options, task.links.as_slice()) else {
        return Err("The learner judges this question".into());
    };
    let Response::Chose { chosen, .. } = &request.response else {
        return Err("This question takes one of its options".into());
    };
    let right = right_place(options, link) + 1;
    let (got, reason) = match chosen {
        Some(chosen) if chosen.get() as usize == right => (Got::Right, "right option"),
        Some(_) => (Got::Wrong, "another option"),
        None => (Got::Wrong, "no option"),
    };
    Ok(CheckResult {
        parts: vec![CheckedPart {
            id: link.to_string(),
            got,
            reason: reason.into(),
        }],
    })
}
