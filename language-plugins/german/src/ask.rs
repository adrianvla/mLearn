//! Questions about German links, through the shared `ask` of the SDK.
use crate::{
    lexicon::{Lexicon, fold},
    links::{self, Met},
};
use mlearn_core::{
    history::LinkEnd,
    package::{AskPage, AskRequest, ItemLink},
};
use mlearn_language_sdk::{
    CallError,
    links::{self as shared, Subject},
};

/// Whether the answer stands in the cue as a word of its own: *der* stands in *der Tisch*, not in
/// *Leder*.
pub fn visible(answer: &str, cue: &str) -> bool {
    let answer = fold(answer.trim());
    let cue = fold(cue);
    !answer.is_empty()
        && (cue == answer
            || cue
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word == answer))
}

pub fn ask(request: &AskRequest, lexicon: &Lexicon<'_>) -> Result<AskPage, CallError> {
    let texts = &lexicon.packs.texts;
    let abilities = links::abilities(texts)?;
    let (shown, meant, main, attribution): (Vec<ItemLink>, Vec<ItemLink>, Vec<LinkEnd>, String) =
        match (&request.item, &request.own) {
            (Some(item), _) => {
                let item = links::inspect(item, Met::default(), lexicon)?;
                let main = abilities
                    .iter()
                    .filter_map(|ability| item.main.get(&ability.id).cloned())
                    .collect();
                (item.links.clone(), item.links, main, item.attribution)
            }
            (None, Some(own)) => {
                let kinds = [
                    ("written", ["form", "sense"]),
                    ("reading", ["form", "sound"]),
                    ("heard", ["sound", "sense"]),
                ];
                let own_links = shared::own_links(links::NAME, Some(links::WRITING), own, &kinds)?;
                let main = shared::main_links(&own_links, &abilities);
                let meant = shared::without_text(&own_links, &own.id);
                (
                    own_links,
                    meant,
                    main.into_iter().map(|(_, link)| link).collect(),
                    texts.say("source.own-card"),
                )
            }
            (None, None) => return Err("Nothing to ask about".into()),
        };
    let subject = Subject {
        links: &shown,
        meant: &meant,
        main: &main,
        abilities: &abilities,
        attribution: &attribution,
        unasked: &[],
        visible: &visible,
    };
    shared::ask(request, &subject, &|other| {
        Ok(links::inspect(other, Met::default(), lexicon)?.links)
    })
}
