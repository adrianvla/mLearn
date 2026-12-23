//! Questions about links: one end is shown, the other is asked for.
use super::{hiragana, links, ATTRIBUTION, PACKAGE};
use mlearn_core::{
    choice_mix,
    history::{Dot, Got, LinkEnd, LinkUse, Need, Response, Share, Shown},
    package::{
        AskPage, AskRequest, AskedPart, CheckRequest, CheckResult, CheckedPart, Item, ItemLink,
        Options, Question,
    },
    ChoiceOption, ResponseSpec,
};
use mlearn_language_sdk::serde_json::{self, Value};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const LIMITATIONS: &str = "Dictionary facts, not the meaning in one sentence. You rate yourself.";
const CHOICE_LIMITATIONS: &str =
    "The other options come from the same list. Recognizing one of a few is easier than recalling it.";

/// Everything needed to make the same question again when its answer is checked.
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
    cue: (&'a Dot, &'a [Shown]),
    answer: (&'a Dot, &'a [Shown]),
}

fn text(shown: &[Shown]) -> String {
    let values: Vec<_> = shown.iter().map(|shown| shown.v.as_str()).collect();
    values.join("\n")
}

/// Whether the answer can be read off the cue, also when one is in hiragana and one in katakana.
fn visible(answer: &[Shown], cue: &[Shown]) -> bool {
    let answer = hiragana(&text(answer));
    !answer.trim().is_empty() && hiragana(&text(cue)).contains(answer.trim())
}

fn split<'a>(links: &'a [ItemLink], wanted: &LinkEnd) -> Option<Asked<'a>> {
    let link = links.iter().find(|link| link.link == wanted.link)?;
    let answer = link.ends.get(&wanted.end)?;
    let (_, cue) = link.ends.iter().find(|(end, _)| **end != wanted.end)?;
    Some(Asked {
        kind: &link.kind,
        link: wanted.clone(),
        cue: (&cue.dot, &cue.shown),
        answer: (&answer.dot, &answer.shown),
    })
}

/// The links to ask about, with the learner's own words where they wrote some.
fn material(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Vec<ItemLink>, Vec<LinkEnd>, String), String> {
    let own = request.own.as_ref();
    let Some(target) = &request.item else {
        let own = own.ok_or("Nothing to ask about")?;
        let (links, main) = links::own(own)?;
        return Ok((links, main, String::new()));
    };
    let seen = own
        .map(|own| links::form_dot(own.phrase.trim()))
        .transpose()?;
    let item = links::inspect(target, seen.as_slice(), lookup)?;
    if let (Some(own), Some(seen)) = (own, &seen) {
        // A card about another form than the dictionary knows is only the learner's own.
        let known = |link: &ItemLink| link.ends.values().any(|end| end.dot == *seen);
        if !item.links.iter().any(known) && !target.as_str().starts_with("kanjidic:") {
            let (links, main) = links::own(own)?;
            return Ok((links, main, String::new()));
        }
    }
    let Item {
        mut links,
        main,
        attribution,
        ..
    } = item;
    let main: Vec<_> = links::abilities()?
        .iter()
        .filter_map(|ability| main.get(&ability.id).cloned())
        .collect();
    if let Some(own) = own.filter(|own| !own.meaning.trim().is_empty()) {
        let shown: BTreeSet<_> = main.iter().map(|main| &main.link).collect();
        for link in links.iter_mut().filter(|link| shown.contains(&link.link)) {
            links::reword_meaning(link, own.meaning.trim())?;
        }
    }
    Ok((links, main, attribution))
}

pub(super) fn ask(
    request: &AskRequest,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<AskPage, String> {
    let (links, main, attribution) = material(request, lookup)?;
    let audio = request.own.as_ref().and_then(|own| own.audio.as_ref());
    let wanted = if request.links.is_empty() {
        &main
    } else {
        &request.links
    };
    let mut left_out = Vec::new();
    let mut together: Vec<Vec<Asked<'_>>> = Vec::new();
    for link in wanted {
        let Some(asked) = split(&links, link) else {
            left_out.push(link.clone());
            continue;
        };
        let heard = asked.cue.1.iter().any(|shown| shown.ch == "sound");
        let tune = asked.kind == "melody";
        if tune || (heard && audio.is_none()) || visible(asked.answer.1, asked.cue.1) {
            left_out.push(link.clone());
            continue;
        }
        match together
            .iter_mut()
            .find(|parts| parts[0].cue.0 == asked.cue.0)
        {
            Some(parts) => parts.push(asked),
            None => together.push(vec![asked]),
        }
    }
    let mut questions = Vec::with_capacity(together.len());
    for parts in together {
        questions.push(question(request, &links, parts, &attribution, lookup)?);
    }
    Ok(AskPage {
        questions,
        left_out,
    })
}

fn question(
    request: &AskRequest,
    links: &[ItemLink],
    parts: Vec<Asked<'_>>,
    attribution: &str,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Question, String> {
    let cue = parts[0].cue;
    let mut known: BTreeSet<_> = parts.iter().map(|part| part.answer.0).collect();
    known.insert(cue.0);
    let (mut gives, mut reveals) = (BTreeMap::new(), BTreeMap::new());
    for link in links {
        for (end, meaning) in &link.ends {
            let this = LinkEnd {
                link: link.link.clone(),
                end: end.clone(),
            };
            if meaning.dot == *cue.0 || visible(&meaning.shown, cue.1) {
                gives.insert(this.clone(), Share::All);
            }
            if link.ends.values().all(|end| known.contains(&end.dot)) {
                reveals.insert(this, Share::All);
            }
        }
    }
    let labels: BTreeMap<_, _> = links::abilities()?
        .into_iter()
        .map(|ability| ((ability.kind, ability.end), ability.label))
        .collect();
    let mut answer = Vec::new();
    let mut asked = Vec::new();
    for part in &parts {
        for shown in part.answer.1 {
            // A sound is shown as its reading; the recording belongs to the card.
            let shown = Shown {
                ch: "text".into(),
                ..shown.clone()
            };
            if !answer.contains(&shown) {
                answer.push(shown);
            }
        }
        let kind = links
            .iter()
            .find(|link| link.link == part.link.link)
            .map(|link| &link.kind);
        let label = kind.and_then(|kind| labels.get(&(kind.clone(), part.link.end.clone())));
        asked.push(AskedPart {
            id: part.link.to_string(),
            label: label.cloned().unwrap_or_default(),
            need: Need::Link(LinkUse {
                of: part.link.clone(),
                number: None,
            }),
        });
    }
    let heard = cue.1.iter().any(|shown| shown.ch == "sound");
    let audio = request.own.as_ref().and_then(|own| own.audio.clone());
    let shown = match audio.filter(|_| heard) {
        Some(clip) => vec![Shown {
            ch: "sound".into(),
            v: clip,
            span: None,
        }],
        None => cue.1.to_vec(),
    };
    let response = match &request.options {
        None => ResponseSpec::SelfReport,
        Some(options) => ResponseSpec::ChoiceId {
            options: choices(request, options, &parts, lookup)?,
        },
    };
    let task = Task {
        item: request.item.clone(),
        own: request.own.as_ref().map(|own| own.id.clone()),
        links: parts.iter().map(|part| part.link.clone()).collect(),
        options: request.options.clone(),
    };
    Ok(Question {
        task: serde_json::to_string(&task).map_err(|error| error.to_string())?,
        cue: shown,
        answer,
        parts: asked,
        gives,
        reveals,
        help: Vec::new(),
        response,
        attribution: if attribution.is_empty() {
            PACKAGE
        } else {
            ATTRIBUTION
        }
        .into(),
        limitations: match request.options {
            None => LIMITATIONS,
            Some(_) => CHOICE_LIMITATIONS,
        }
        .into(),
    })
}

/// Where the right option stands. It depends on the item, so no position is favoured.
fn right_place(options: &Options, link: &LinkEnd) -> usize {
    let count = options.others.len() as u64 + 1;
    (choice_mix(options.seed, &link.to_string(), u64::MAX) % count) as usize
}

fn choices(
    request: &AskRequest,
    options: &Options,
    parts: &[Asked<'_>],
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<ChoiceOption>, String> {
    let [part] = parts else {
        return Err("Options are for one link at a time".into());
    };
    if !(1..=7).contains(&options.others.len())
        || options
            .others
            .iter()
            .any(|other| Some(other) == request.item.as_ref())
    {
        return Err("Options need one to seven other items".into());
    }
    let mut labels = Vec::with_capacity(options.others.len() + 1);
    for other in &options.others {
        let item = links::inspect(other, &[], lookup)?;
        let same = item.links.iter().find(|link| link.kind == part.kind);
        let end = same.and_then(|link| link.ends.get(&part.link.end));
        labels.push(text(&end.ok_or("An option has no such link")?.shown));
    }
    labels.insert(right_place(options, &part.link), text(part.answer.1));
    if labels.iter().collect::<BTreeSet<_>>().len() != labels.len() {
        return Err("Two options look the same".into());
    }
    let numbered = labels.into_iter().enumerate();
    Ok(numbered
        .map(|(at, label)| ChoiceOption {
            id: (at + 1).to_string(),
            label,
        })
        .collect())
}

/// Only a question with options has an answer the package can judge.
pub(super) fn check(request: &CheckRequest) -> Result<CheckResult, String> {
    let task: Task = serde_json::from_str(&request.task).map_err(|_| "Not a Japanese question")?;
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

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
