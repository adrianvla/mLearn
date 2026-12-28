use mlearn_language_sdk::serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
/// Closed-class words: WordNet lists no sense for their grammatical role, only homographs
/// ("at" = astatine, "a" = angstrom, "can" = container), so they get no lexical target and are
/// neither glossed nor captured. Auxiliaries (be, have, do) are not here: "is" resolves to "be".
pub(super) fn is_function_word(normalized: &str) -> bool {
    matches!(
        normalized,
        // articles and determiners
        "a" | "an" | "the" | "this" | "that" | "these" | "those" | "each" | "every" | "either"
            | "neither" | "any" | "no" | "another"
            // pronouns
            | "i" | "me" | "my" | "mine" | "myself" | "you" | "your" | "yours" | "yourself"
            | "yourselves" | "he" | "him" | "his" | "himself" | "she" | "her" | "hers"
            | "herself" | "it" | "its" | "itself" | "we" | "us" | "our" | "ours" | "ourselves"
            | "they" | "them" | "their" | "theirs" | "themselves" | "who" | "whom" | "whose"
            | "which" | "what"
            // prepositions
            | "at" | "of" | "to" | "for" | "from" | "with" | "by" | "in" | "on" | "into" | "onto"
            | "upon" | "among" | "between" | "during" | "toward" | "towards" | "until" | "till"
            | "unto" | "via" | "within" | "without" | "despite" | "except" | "since" | "per"
            // conjunctions
            | "and" | "or" | "but" | "nor" | "if" | "because" | "although" | "though" | "unless"
            | "whether" | "while" | "than" | "as"
            // modals
            | "can" | "could" | "may" | "might" | "must" | "shall" | "should" | "will" | "would"
    )
}
/// The forms a word can come from, each with WordNet's letters for what it can be there.
pub(super) type Bases = BTreeMap<String, BTreeSet<&'static str>>;

pub(super) fn bases(
    normalized: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Bases, String> {
    let mut forms = Bases::new();
    // Morphy substitutions and POS constraints belong exclusively to this package.
    for (pos, tags, rules) in [
        (
            "noun",
            &["n"][..],
            &[
                ("s", ""),
                ("ses", "s"),
                ("xes", "x"),
                ("zes", "z"),
                ("ches", "ch"),
                ("shes", "sh"),
                ("men", "man"),
                ("ies", "y"),
            ][..],
        ),
        (
            "verb",
            &["v"][..],
            &[
                ("s", ""),
                ("ies", "y"),
                ("es", "e"),
                ("es", ""),
                ("ed", "e"),
                ("ed", ""),
                ("ing", "e"),
                ("ing", ""),
            ][..],
        ),
        (
            "adj",
            &["a", "s"][..],
            &[("er", ""), ("est", ""), ("er", "e"), ("est", "e")][..],
        ),
        ("adv", &["r"][..], &[][..]),
    ] {
        let mut bases = BTreeSet::new();
        if let Some(Value::Array(exceptions)) = lookup(&format!("exception/{pos}/{normalized}"))? {
            for value in exceptions {
                if let Some(v) = value.as_str() {
                    bases.insert(v.to_owned());
                }
            }
        }
        for (suffix, ending) in rules {
            if let Some(stem) = normalized.strip_suffix(suffix) {
                if !stem.is_empty() {
                    bases.insert(format!("{stem}{ending}"));
                }
            }
        }
        for base in bases {
            forms.entry(base).or_default().extend(tags.iter().copied());
        }
    }
    Ok(forms)
}

/// Whether a listed sense is one of these classes. A lowercase surface is not a proper noun or
/// symbol: "may" is not "May", "us" is not "US".
pub(super) fn is_meant(sense: &str, tags: &BTreeSet<&str>, lowercase_surface: bool) -> bool {
    let mut parts = sense.splitn(4, ':').skip(1);
    parts.next().is_some_and(|tag| tags.contains(tag))
        && !(lowercase_surface
            && parts
                .nth(1)
                .is_some_and(|lemma| lemma.chars().any(char::is_uppercase)))
}

/// Everything a word can be as it stands.
pub(super) fn any_class() -> BTreeSet<&'static str> {
    BTreeSet::from(["n", "v", "a", "s", "r"])
}

pub(super) fn candidates(
    word: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<Vec<String>, String> {
    let normalized = word.to_lowercase().replace('’', "'");
    if is_function_word(&normalized) {
        return Ok(Vec::new());
    }
    let lowercase_surface = !word.chars().any(char::is_uppercase);
    let mut forms = bases(&normalized, lookup)?;
    forms.insert(normalized.clone(), any_class());
    // The lexicon lists each lemma's targets most frequent sense first; the first target is the
    // nearby meaning, so keep that order and only drop repeats. The surface form leads its bases.
    let mut seen = BTreeSet::new();
    let mut targets = Vec::new();
    let surface = forms.remove_entry(&normalized);
    for (form, tags) in surface.into_iter().chain(forms) {
        if let Some(Value::Array(values)) = lookup(&format!("lemma/{form}"))? {
            for value in values {
                if let Some(id) = value.as_str() {
                    if is_meant(id, &tags, lowercase_surface) && seen.insert(id.to_owned()) {
                        targets.push(id.to_owned());
                    }
                }
            }
        }
    }
    Ok(targets)
}
#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;
    // Rows as they are in the built WordNet 3.0 lexicon.
    fn lexicon(key: &str) -> Result<Option<Value>, String> {
        Ok(match key {
            "lemma/at" => Some(json!(["wn30:n:14629561:At", "wn30:n:13681048:at"])),
            "lemma/a" => Some(json!(["wn30:n:13658027:A", "wn30:n:06831177:a"])),
            "lemma/mark" => Some(json!(["wn30:n:06438126:Mark", "wn30:n:06797169:mark"])),
            "exception/verb/is" => Some(json!(["be"])),
            "lemma/be" => Some(json!(["wn30:v:02604760:be"])),
            _ => None,
        })
    }
    #[test]
    fn function_words_have_no_lexical_target_and_auxiliaries_keep_their_verb() {
        for word in ["at", "At", "a", "A", "may"] {
            assert_eq!(
                candidates(word, &lexicon).unwrap(),
                Vec::<String>::new(),
                "{word}"
            );
        }
        assert_eq!(
            candidates("is", &lexicon).unwrap(),
            vec!["wn30:v:02604760:be"]
        );
    }
    #[test]
    fn a_lowercase_surface_does_not_match_a_capitalised_lemma() {
        assert_eq!(
            candidates("mark", &lexicon).unwrap(),
            vec!["wn30:n:06797169:mark"]
        );
        assert_eq!(
            candidates("Mark", &lexicon).unwrap(),
            vec!["wn30:n:06438126:Mark", "wn30:n:06797169:mark"]
        );
    }
}
