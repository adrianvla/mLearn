//! Somebody else's notes: what a field of them could be, and which word one is about.
use super::{
    links::{self, Meaning},
    morphology::{candidates, is_function_word},
};
use mlearn_core::{
    history::Dot,
    package::{MatchPage, MatchRequest, NoteMatch, NoteText, SamplePage, SampleRequest},
};
use mlearn_language_sdk::{
    notes::{fits, pieces},
    serde_json::Value,
};
use std::collections::{BTreeMap, BTreeSet};
use unicode_segmentation::UnicodeSegmentation;

/// Words that lead a gloss and say nothing.
const IDLE: [&str; 5] = ["to", "a", "an", "the", "be"];
/// So many words of a value show whether it is English. More would use up what a call may cost.
const LOOKED_AT: usize = 5;
/// So many words of a sentence are taken back to their basic form, for the same reason.
const LOOKS: usize = 12;

fn key(form: &str) -> String {
    format!("lemma/{}", form.trim().to_lowercase().replace(' ', "_"))
}

fn has_word(
    form: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<bool, String> {
    let is_plain = |letter: char| letter.is_ascii_alphabetic() || " '-.".contains(letter);
    let form = form.trim();
    if form.is_empty() || !form.chars().all(is_plain) || is_function_word(&form.to_lowercase()) {
        return Ok(false);
    }
    Ok(lookup(&key(form))?.is_some())
}

/// Whether a word is spelled as the languages that share many words with English do not spell.
fn is_own(word: &str) -> bool {
    let word = word.trim().to_lowercase();
    let mut end = word.chars().rev();
    let is_consonant = |letter: char| letter.is_ascii_alphabetic() && !"aeiou".contains(letter);
    let ends_in_y = end.next() == Some('y') && end.next().is_some_and(is_consonant);
    ends_in_y
        || ["w", "th", "sh", "gh", "ck", "ee", "oo", "ea"]
            .iter()
            .any(|own| word.contains(own))
}

pub(super) fn sample(
    request: &SampleRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<SamplePage, String> {
    request.check().map_err(|error| error.to_string())?;
    let mut page = SamplePage {
        words: 0,
        sounds: 0,
        texts: 0,
        own: 0,
    };
    let mut known = BTreeMap::<String, bool>::new();
    for value in &request.values {
        if has_word(value, lookup)? {
            page.words += 1;
            page.own += u32::from(is_own(value));
            continue;
        }
        let words: Vec<_> = value.unicode_words().take(LOOKED_AT).collect();
        let mut found = 0;
        for word in &words {
            let word = word.to_lowercase();
            let is_known = match known.get(&word) {
                Some(is_known) => *is_known,
                None => {
                    is_function_word(&word)
                        || word.is_ascii() && !candidates(&word, lookup)?.is_empty()
                }
            };
            known.insert(word, is_known);
            found += usize::from(is_known);
        }
        let is_text = u32::from(words.len() >= 3 && found * 5 >= words.len() * 4);
        page.texts += is_text;
        page.own += is_text;
    }
    Ok(page)
}

/// The words of a definition that say something.
fn content(text: &str) -> BTreeSet<String> {
    let words = text.unicode_words().map(str::to_lowercase);
    let words = words.filter(|word| word.len() > 2 && !is_function_word(word));
    words
        .map(|word| word.trim_end_matches('s').to_owned())
        .collect()
}

/// The meaning whose definition shares the most words with the note, if that is clear.
fn explained<'a>(note: &str, meanings: &'a [Meaning]) -> Option<&'a Meaning> {
    let note = content(note);
    let shared = |meaning: &Meaning| content(meaning.plain()).intersection(&note).count();
    let mut order: Vec<_> = meanings
        .iter()
        .map(|meaning| (shared(meaning), meaning))
        .collect();
    order.sort_by_key(|(shared, _)| std::cmp::Reverse(*shared));
    let (most, best) = *order.first()?;
    let next = order.get(1).map_or(0, |(shared, _)| *shared);
    (most >= 2 && most > next && most * 5 >= note.len() * 2).then_some(best)
}

/// Whether a note explains one of the meanings in words of its own. They share few words with the
/// dictionary, so this says only that both speak of the same thing, not which meaning it is. The word
/// itself explains nothing: every sentence with it has it, and many definitions do.
fn is_about(form: &str, note: &str, meanings: &[Meaning]) -> bool {
    let note: BTreeSet<_> = content(note).difference(&content(form)).cloned().collect();
    let mut all = meanings.iter();
    all.any(|meaning| !content(meaning.plain()).is_disjoint(&note))
}

/// Whether a text has the word in it, in any form that English gives it, and says more than that.
fn is_held(
    form: &str,
    text: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<bool, String> {
    let words =
        |text: &str| -> Vec<String> { text.unicode_words().map(str::to_lowercase).collect() };
    let (wanted, words) = (words(form), words(text));
    if wanted.is_empty() || words.len() <= wanted.len() {
        return Ok(false);
    }
    let mut looks = LOOKS;
    for run in words.windows(wanted.len()) {
        let mut is_same = true;
        for (word, wanted) in run.iter().zip(&wanted) {
            is_same = word == wanted;
            if !is_same && looks > 0 && !is_function_word(word) {
                looks -= 1;
                let found = candidates(word, lookup)?;
                let mut lemmas = found.iter().filter_map(|sense| sense.splitn(4, ':').nth(3));
                is_same = lemmas.any(|lemma| lemma.to_lowercase() == *wanted);
            }
            if !is_same {
                break;
            }
        }
        if is_same {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The meanings of a word that a note's meaning fits, or the only one it has, and whether any fits.
pub(super) fn senses(
    item: &Dot,
    meaning: &str,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<(Vec<Dot>, bool), String> {
    let (all, _) = links::meanings(item, &[], &[], links::MEANINGS, lookup)?;
    let form = item.as_str().split_once(':').map_or("", |(_, form)| form);
    let form = &form.replace('_', " ");
    let note = pieces(meaning, &IDLE);
    let mut fitting: Vec<_> = all
        .iter()
        .filter(|meaning| fits(&note, &[meaning.plain().to_owned()], &IDLE))
        .collect();
    if fitting.is_empty() {
        fitting.extend(explained(meaning, &all));
    }
    let is_fitting = !fitting.is_empty() || is_about(form, meaning, &all);
    if let (true, [only]) = (fitting.is_empty(), all.as_slice()) {
        fitting.push(only);
    }
    let senses = fitting
        .into_iter()
        .map(Meaning::dot)
        .collect::<Result<_, _>>()?;
    Ok((senses, is_fitting))
}

fn note(
    note: &NoteText,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<NoteMatch, String> {
    let form = has_word(&note.form, lookup)?;
    let mut out = NoteMatch {
        item: None,
        senses: Vec::new(),
        form,
        // The dictionary has no pronunciation to compare with.
        sound: None,
        meaning: None,
        held: None,
    };
    if !note.text.trim().is_empty() {
        out.held = Some(is_held(&note.form, &note.text, lookup)?);
    }
    if !form {
        return Ok(out);
    }
    let item = key(&note.form).replacen("lemma/", "wordnet:", 1);
    let item = Dot::parse(&item).map_err(|error| error.to_string())?;
    let (senses, is_fitting) = senses(&item, &note.meaning, lookup)?;
    let is_comparable = note
        .meaning
        .chars()
        .any(|letter| letter.is_ascii_alphabetic());
    out.meaning = is_comparable.then_some(is_fitting);
    out.senses = senses;
    out.item = Some(item);
    Ok(out)
}

pub(super) fn matched(
    request: &MatchRequest,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<MatchPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let notes = request.notes.iter().map(|one| note(one, lookup));
    Ok(MatchPage {
        notes: notes.collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn lookup(key: &str) -> Result<Option<Value>, String> {
        let sense =
            |definition: &str| json!({"pos": "noun", "definition": definition, "words": []});
        Ok(match key {
            "lemma/bank" => Some(json!(["wn30:n:1:bank", "wn30:n:2:bank"])),
            "lemma/umbrella" => Some(json!(["wn30:n:3:umbrella"])),
            "lemma/bridge" => Some(json!(["wn30:n:4:bridge", "wn30:n:5:bridge"])),
            "sense/n:4" => Some(sense("a circuit that is wired as a bridge")),
            "sense/n:5" => Some(sense("something shaped like a bridge")),
            "sense/n:1" => Some(sense("sloping land beside a body of water")),
            "sense/n:2" => Some(sense(
                "a financial institution that accepts deposits of money; \"he cashed a check\"",
            )),
            "sense/n:3" => Some(sense("a lightweight handheld collapsible canopy")),
            _ => None,
        })
    }

    fn told(form: &str, meaning: &str) -> (bool, Vec<String>, Option<bool>) {
        let text = NoteText {
            form: form.into(),
            sound: String::new(),
            meaning: meaning.into(),
            text: String::new(),
        };
        let found = note(&text, &lookup).unwrap();
        let senses = found.senses.iter().map(ToString::to_string).collect();
        (found.item.is_some(), senses, found.meaning)
    }

    #[test]
    fn a_text_holds_a_word_in_every_form_and_never_a_part_of_another_word() {
        let lookup = |key: &str| {
            Ok(match key {
                "lemma/eat" => Some(json!(["wn30:v:1:eat"])),
                "lemma/give" => Some(json!(["wn30:v:2:give"])),
                "exception/verb/ate" => Some(json!(["eat"])),
                "exception/verb/gave" => Some(json!(["give"])),
                _ => None,
            })
        };
        let held = |form: &str, text: &str| is_held(form, text, &lookup).unwrap();
        assert!(held("eat", "I eat fish."));
        assert!(held("eat", "She eats fish."));
        assert!(held("eat", "We ate it."));
        assert!(held("give up", "He never gave up."));
        assert!(!held("eat", "The weather is great."));
        assert!(!held("eat", "Eat"));
        assert!(!held("", "Something else"));
    }

    #[test]
    fn a_definition_in_other_words_picks_the_meaning_and_a_translation_picks_none() {
        let sense = |id: &str| vec![format!("en:sense/{id}")];
        assert_eq!(
            told("bank", "land beside the water of a river"),
            (true, sense("n1"), Some(true))
        );
        assert_eq!(
            told("Bank", "where you keep money: a financial firm"),
            (true, sense("n2"), Some(true))
        );
        assert_eq!(told("bank", "은행"), (true, vec![], None));
        assert_eq!(told("bank", "a row of things"), (true, vec![], Some(false)));
        // One word in common says that the note is about it, and not about which of its meanings.
        assert_eq!(told("bank", "money"), (true, vec![], Some(true)));
        assert_eq!(
            told("bridge", "We talked about the bridge."),
            (true, vec![], Some(false))
        );
        assert_eq!(told("umbrella", "傘"), (true, sense("n3"), None));
        assert_eq!(told("banks", "land"), (false, vec![], None));
        assert_eq!(told("the", "der"), (false, vec![], None));
    }
}
