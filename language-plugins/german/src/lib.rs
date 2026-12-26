//! German, from a dictionary and rules: words with their places, the word a sentence chooses, verbs in
//! two pieces, compounds, fixed expressions and grammar rules.
mod analyses;
mod ask;
mod choose;
mod clauses;
mod compounds;
mod expressions;
mod lexicon;
mod links;
// Only the guest uses it; the tests run it natively.
#[cfg(any(target_arch = "wasm32", test))]
mod memory;
mod read;
mod verbs;
mod words;

#[cfg(test)]
mod tests;

pub use lexicon::Source;
use mlearn_language_sdk::{
    MAX_MESSAGE_BYTES, Output, output,
    serde_json::{self, Value},
};

pub const RESOURCE: &str = "lexicon.sqlite";

fn input<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// One call of the package contract, reading the dictionary through `source`.
pub fn answer(call: &str, value: Value, source: &dyn Source) -> Result<Output, String> {
    let lexicon = lexicon::Lexicon::new(source);
    let answer = match call {
        "describe" => output(&links::describe()?),
        "links" => output(&links::find(input(value)?, &lexicon)?),
        "read" => output(&read::read(&input(value)?, &lexicon)?),
        "ask" => output(&ask::ask(&input(value)?, &lexicon)?),
        "check" => output(&mlearn_language_sdk::links::check(&input(value)?)?),
        _ => Err("Not a call of the German package".into()),
    }?;
    // The envelope around the answer needs a little room of its own.
    if answer.get().len() > MAX_MESSAGE_BYTES - 1024 {
        return Err(lexicon::TOO_MUCH.into());
    }
    Ok(answer)
}

#[cfg(target_arch = "wasm32")]
mod host {
    use super::{RESOURCE, Source, answer, lexicon};
    use mlearn_language_sdk::{Call, Output, ResourceKeyPage};

    struct Host;

    impl Source for Host {
        fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
            mlearn_language_sdk::resource_get(RESOURCE, key)
        }
        fn keys(
            &self,
            prefix: &str,
            after: Option<&str>,
            limit: usize,
        ) -> Result<ResourceKeyPage, String> {
            mlearn_language_sdk::resource_keys(RESOURCE, prefix, after, limit)
        }
    }

    fn initialize() -> Result<(), String> {
        lexicon::Lexicon::new(&Host).metadata().map(|_| ())
    }

    fn handle(call: Call) -> Result<Output, String> {
        answer(&call.capability, call.input, &Host)
    }

    mlearn_language_sdk::export_plugin!(handle, initialize);
}
