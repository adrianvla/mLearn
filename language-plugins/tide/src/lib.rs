//! Tide, an invented signed language without writing. It proves that the app needs no script, no
//! sound and no "word": one sign is made in two halves around another, and standing still is a
//! sign of its own that takes no time.
use mlearn_core::{
    CollectionDescription, LinguisticLabel,
    history::{Dot, Link, Shown},
    package::{
        Ability, AskRequest, Bridge, BridgeKind, Channel, Description, EndKind, Found, FoundItem,
        Item, ItemLink, LinkKind, LinksPage, LinksRequest, Listed, ReadPage, ReadRequest,
        Situation, Unit,
    },
};
use mlearn_language_sdk::{
    Call, CallError, NoAnswer,
    links::{self, Subject},
    serde_json::{self, Value},
};

const HANDS: &str = "hands";
const PICTURE: &str = "picture";
/// Each sign with the picture of what it means, and how often it is met.
const SIGNS: [(&str, &str, Option<f64>); 3] = [
    ("boat", "a-boat", Some(120.0)),
    ("still", "calm-water", None),
    ("wave", "the-sea", None),
];
/// Everybody stands still between two signs. Nobody has to learn that.
const NOT_STUDIED: &str = "still";

/// Signs whose link had another name in the first release.
const OLDER: [(&str, &str); 1] = [("still", "tide:means/calm")];

fn abilities() -> Result<Vec<Ability>, String> {
    [
        ("understand", "Understand", "idea"),
        ("sign", "Sign", "sign"),
    ]
    .into_iter()
    .map(|(id, label, end)| {
        Ok(Ability {
            id: format!("example.tide:{id}"),
            label: label.into(),
            kind: "means".into(),
            end: links::end(end)?,
        })
    })
    .collect()
}

fn describe() -> Result<Description, String> {
    let channel = |id: &str, label: &str| Channel {
        id: id.into(),
        label: label.into(),
        unit: Unit::Time,
        heard: None,
    };
    let end = |id: &str, label: &str| {
        links::end(id).map(|end| EndKind {
            end,
            label: label.into(),
        })
    };
    Ok(Description {
        language: "x-tide".into(),
        label: "Tide".into(),
        attribution: "Invented for tests".into(),
        writing: None,
        channels: vec![channel(HANDS, "Hands"), channel(PICTURE, "Picture")],
        kinds: vec![LinkKind {
            id: "means".into(),
            label: "Sign and meaning".into(),
            ends: vec![end("sign", "Sign")?, end("idea", "Meaning")?],
        }],
        abilities: abilities()?,
        situations: vec![Situation {
            id: "tide:talk".into(),
            label: "Talk".into(),
            ways: vec![vec![
                "example.tide:understand".into(),
                "example.tide:sign".into(),
            ]],
        }],
        bridges: vec![BridgeKind {
            id: "made-around".into(),
            label: "One is made around the other".into(),
        }],
        level_scales: None,
        text_coloring: None,
        catalog: Some(CollectionDescription {
            abilities: abilities()?,
            word_sync_abilities: Some(vec!["example.tide:understand".into()]),
            kinds: vec![LinguisticLabel {
                id: "example.tide:gesture".into(),
                label: "Sign".into(),
                color: None,
                attribution: "Invented for tests".into(),
            }],
            scopes: Vec::new(),
            levels: Vec::new(),
            outcomes: None,
        }),
    })
}

fn sign_dot(sign: &str) -> Result<Dot, String> {
    links::dot("tide", &["sign", sign])
}

fn link(sign: &str, idea: &str) -> Result<ItemLink, String> {
    let sign_end = ("sign", sign_dot(sign)?, links::shown(HANDS, sign));
    let idea_dot = links::dot("tide", &["idea", idea])?;
    let idea_end = ("idea", idea_dot, links::shown(PICTURE, idea));
    links::link(
        "tide",
        &["means", sign],
        "means",
        [sign_end, idea_end],
        None,
    )
    .map(|link| ItemLink {
        same_as: OLDER
            .iter()
            .filter(|(now, _)| *now == sign)
            .filter_map(|(_, before)| Link::parse(before).ok())
            .collect(),
        ..link
    })
}

fn item(dot: &Dot) -> Result<Item, CallError> {
    for (sign, idea, per_million) in SIGNS {
        if sign_dot(sign)? == *dot {
            let links = vec![link(sign, idea)?];
            return Ok(Item {
                item: dot.clone(),
                label: "Sign".into(),
                shown: links::shown(HANDS, sign),
                main: links::main_links(&links, &abilities()?)
                    .into_iter()
                    .collect(),
                links,
                more: false,
                listed: Some(Listed {
                    kind: "example.tide:gesture".into(),
                    scopes: Vec::new(),
                    levels: Vec::new(),
                    unasked: Vec::new(),
                }),
                senses: Vec::new(),
                presentation: None,
                facts: Vec::new(),
                not_studied: sign == NOT_STUDIED,
                per_million,
                attribution: "Invented for tests".into(),
            });
        }
    }
    Err(NoAnswer::NoEntry.into())
}

/// A wave is made in the middle of a boat. Who sees a boat easily takes it for a wave; the other
/// way round Tide claims nothing.
fn around(center: &Dot) -> Result<LinksPage, CallError> {
    let (boat, wave) = (sign_dot("boat")?, sign_dot("wave")?);
    let is_boat = *center == boat;
    let other = match center {
        center if *center == boat => Some(wave),
        center if *center == wave => Some(boat),
        _ => None,
    };
    let items: Vec<_> = other.iter().map(item).collect::<Result<_, _>>()?;
    let from = item(center)?.main["example.tide:sign"].clone();
    let bridges = items.iter().map(|other| Bridge {
        kind: "made-around".into(),
        from: from.clone(),
        to: other.main["example.tide:sign"].clone(),
        helps: None,
        confuses: is_boat.then_some(0.2),
    });
    Ok(LinksPage {
        bridges: bridges.collect(),
        items,
        next: None,
        total: None,
    })
}

fn find(request: LinksRequest) -> Result<LinksPage, CallError> {
    let (items, total) = match request {
        LinksRequest::Items { items, .. } => (items, None),
        LinksRequest::Page { .. } => {
            let all = SIGNS.map(|(sign, ..)| sign_dot(sign));
            (all.into_iter().collect::<Result<_, _>>()?, Some(3))
        }
        LinksRequest::Around { item, .. } => return around(&item),
    };
    Ok(LinksPage {
        items: items.iter().map(item).collect::<Result<_, _>>()?,
        bridges: Vec::new(),
        next: None,
        total,
    })
}

/// A recording is written as its movements, such as `boat- 0 300, wave 300 500, -boat 500 800`.
fn movements(recording: &Shown) -> Result<Vec<(&str, u32, u32)>, String> {
    if recording.ch != HANDS {
        return Err("Tide is read from the hands".into());
    }
    let parts = recording.v.split(", ").map(|part| {
        let mut fields = part.split(' ');
        let mut next = || fields.next().ok_or("A movement has a name and two times");
        let (name, from, to) = (next()?, next()?, next()?);
        let time = |text: &str| text.parse::<u32>().map_err(|error| error.to_string());
        Ok((name, time(from)?, time(to)?))
    });
    parts.collect()
}

fn read(request: &ReadRequest) -> Result<ReadPage, String> {
    let mut found = Vec::with_capacity(request.content.len());
    for recording in &request.content {
        let mut signs: Vec<(&str, Vec<(u32, u32)>)> = Vec::new();
        let mut end = None;
        for (name, from, to) in movements(recording)? {
            if end.is_some_and(|end| end < from) {
                // The hands stopped. That is a sign at one moment, with no length.
                signs.push(("still", vec![(from, from)]));
            }
            end = Some(to);
            match name.strip_prefix('-') {
                Some(second) => {
                    let first = signs.iter_mut().rev().find(|(sign, _)| *sign == second);
                    let (_, places) = first.ok_or("The second half has no first half")?;
                    places.push((from, to));
                }
                None => signs.push((name.trim_end_matches('-'), vec![(from, to)])),
            }
        }
        let signs = signs.into_iter().map(|(sign, places)| {
            let dot = sign_dot(sign)?;
            // A sign that nobody wrote down is one all the same.
            let is_known = SIGNS.iter().any(|(known, ..)| *known == sign);
            let item = FoundItem {
                hints: Vec::new(),
                item: dot.clone(),
                dots: vec![dot],
            };
            Ok(Found {
                items: is_known.then_some(item).into_iter().collect(),
                places,
                of: Vec::new(),
                clean: None,
                content: true,
                presentation: None,
            })
        });
        found.push(signs.collect::<Result<_, String>>()?);
    }
    Ok(ReadPage { found })
}

fn ask(request: &AskRequest) -> Result<mlearn_core::package::AskPage, CallError> {
    let dot = request.item.as_ref().ok_or("Which sign?")?;
    let abilities = abilities()?;
    let links = item(dot)?.links;
    let main = links::main_links(&links, &abilities);
    let main: Vec<_> = main.into_iter().map(|(_, link)| link).collect();
    let subject = Subject {
        links: &links,
        meant: &links,
        main: &main,
        abilities: &abilities,
        attribution: "Invented for tests",
        unasked: &[],
        visible: &|answer, cue| answer == cue,
    };
    links::ask(request, &subject, &|other| Ok(item(other)?.links))
}

fn handle(call: Call) -> Result<Value, CallError> {
    fn input<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
        serde_json::from_value(value).map_err(|error| error.to_string())
    }
    let answer = match call.capability.as_str() {
        "describe" => serde_json::to_value(describe()?),
        "links" => serde_json::to_value(find(input(call.input)?)?),
        "read" => serde_json::to_value(read(&input(call.input)?)?),
        "ask" => serde_json::to_value(ask(&input(call.input)?)?),
        "check" => serde_json::to_value(links::check(&input(call.input)?)?),
        _ => return Err("Not a call of a language package".into()),
    };
    answer.map_err(|error| error.to_string().into())
}

mlearn_language_sdk::export_plugin!(handle);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_without_an_entry_is_named_all_the_same() {
        let request = serde_json::json!({"content": [{"ch": HANDS, "v": "boat 0 300, zorp 300 500"}]});
        let page = read(&serde_json::from_value(request).unwrap()).unwrap();
        let found = page.found[0].iter();
        let found: Vec<_> = found.map(|one| (one.items.len(), one.places[0])).collect();
        assert_eq!(found, [(1, (0, 300)), (0, (300, 500))]);
    }
}
