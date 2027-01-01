//! What somebody typed: the words it is a form of, or those it may be a slip of.
use super::{calls::found_items, morphology::is_function_word};
use mlearn_core::package::{MAX_CLOSE, TypedPage, TypedRequest};
use mlearn_language_sdk::{ResourceKeyPage, serde_json::Value, slips::slips};

pub(super) fn typed(
    request: &TypedRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<TypedPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let mut page = TypedPage {
        exact: Vec::new(),
        close: Vec::new(),
    };
    let text = request.text.trim().replace(' ', "_");
    let lower = text.to_lowercase().replace('’', "'");
    let is_letter = |letter: char| letter.is_ascii_alphabetic() || "_'’-.".contains(letter);
    // The dictionary leaves out words such as "the", so nothing close to them was meant either.
    if !text.chars().all(is_letter) || is_function_word(&lower) {
        return Ok(page);
    }
    page.exact = found_items(&text, lookup)?;
    if !page.exact.is_empty() {
        return Ok(page);
    }
    let mut close = Vec::new();
    for name in slips("lemma/", &lower, keys)? {
        let word = format!("wordnet:{name}");
        let found = found_items(&name, lookup)?.into_iter();
        for found in found.filter(|found| found.item.as_str() == word) {
            let often = lookup(&format!("frequency/{name}"))?.and_then(|often| often.as_f64());
            close.push((often.unwrap_or(0.0), found.item));
        }
    }
    close.sort_by(|one, other| other.0.total_cmp(&one.0));
    page.close = close.into_iter().map(|(_, item)| item).take(MAX_CLOSE).collect();
    Ok(page)
}
