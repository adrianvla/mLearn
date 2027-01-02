//! German, from a dictionary and rules: words with their places, the word a sentence chooses, verbs in
//! two pieces, compounds, fixed expressions and grammar rules.
mod analyses;
mod ask;
mod catalog;
mod choose;
mod clauses;
mod clock;
mod compounds;
mod expressions;
mod forms;
mod lexicon;
mod links;
// Only the guest uses it; the tests run it natively.
#[cfg(any(target_arch = "wasm32", test))]
mod memory;
mod names;
mod notes;
mod proper;
mod read;
mod texts;
mod typed;
mod verbs;
mod words;

#[cfg(test)]
mod tests;

pub use lexicon::Source;
use mlearn_language_sdk::{
    CallError, Output, output,
    serde_json::{self, Value},
};
pub use texts::Packs;

fn input<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// One call of the package contract, reading the dictionary and its packs through `source`.
pub fn answer(
    call: &str,
    value: Value,
    source: &dyn Source,
    packs: &Packs,
) -> Result<Output, CallError> {
    let lexicon = lexicon::Lexicon::new(source, packs);
    let answer = match call {
        "describe" => output(&links::describe(packs)?),
        "links" => Ok(links::answer(input(value)?, &lexicon)?),
        "read" => output(&read::read(&input(value)?, &lexicon)?),
        "ask" => output(&ask::ask(&input(value)?, &lexicon)?),
        "check" => output(&mlearn_language_sdk::links::check(&input(value)?)?),
        "sample" => output(&notes::sample(&input(value)?, &lexicon.for_notes())?),
        "match" => output(&notes::matched(&input(value)?, &lexicon.for_notes())?),
        "typed" => output(&typed::typed(&input(value)?, &lexicon)?),
        _ => return Err("Not a call of the German package".into()),
    }?;
    if answer.get().len() > links::MAX_ANSWER {
        return Err(lexicon::TOO_MUCH.into());
    }
    Ok(answer)
}

#[cfg(target_arch = "wasm32")]
mod host {
    use super::{Packs, Source, answer, lexicon};
    use mlearn_language_sdk::{
        Call, CallError, Output, ResourceKeyPage,
        packs::{PackFiles, Slot},
    };
    use std::sync::OnceLock;

    struct Host;

    /// What the guest found when it started. It lives as long as its files do.
    static PACKS: OnceLock<Packs> = OnceLock::new();

    const WORDS: &str = "lexicon.sqlite";

    impl PackFiles for Host {
        fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String> {
            mlearn_language_sdk::resource_get(slot.name(), key)
        }
    }

    impl Source for Host {
        fn word_value(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
            mlearn_language_sdk::resource_get(WORDS, key)
        }
        fn keys(
            &self,
            prefix: &str,
            after: Option<&str>,
            limit: usize,
        ) -> Result<ResourceKeyPage, String> {
            mlearn_language_sdk::resource_keys(WORDS, prefix, after, limit)
        }
    }

    fn initialize() -> Result<(), String> {
        let packs = PACKS.get_or_init(|| Packs::open(&Host));
        lexicon::Lexicon::new(&Host, packs).metadata().map(|_| ())
    }

    fn handle(call: Call) -> Result<Output, CallError> {
        let packs = PACKS.get_or_init(|| Packs::open(&Host));
        answer(&call.capability, call.input, &Host, packs)
    }

    mlearn_language_sdk::export_plugin!(handle, initialize);
}
