//! Somebody else's notes: what a field of them could be, and which word one is about.
use super::{
    calls::{Record, parsed},
    links::{self, Meaning},
    morphology::{any_class, bases, is_function_word, is_meant},
};
use mlearn_core::{
    history::Dot,
    package::{MatchPage, MatchRequest, NoteMatch, NoteText, SamplePage, SampleRequest},
};
use mlearn_language_sdk::{
    notes::{fits, pieces},
    serde_json::{self, Value},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_segmentation::UnicodeSegmentation;

/// Words that lead a gloss and say nothing.
const IDLE: [&str; 5] = ["to", "a", "an", "the", "be"];
/// So many words of a value show whether it is English. More would use up what a call may cost.
const LOOKED_AT: usize = 5;
/// So many meanings of a word are compared with a note, the most frequent first. What a note says about a
/// word is hardly ever a rarer one.
const COMPARED: usize = 12;
/// So many words of a sentence are taken back to their basic form, for the same reason.
const LOOKS: usize = 12;

fn key(form: &str) -> String {
    format!("lemma/{}", form.trim().to_lowercase().replace(' ', "_"))
}

type Records<'a> = &'a dyn Fn(&str) -> Result<Option<Record>, String>;

/// What is compared with a note. The examples of a meaning cost more to read than all the rest of it, and
/// one call compares a dozen meanings of each word.
#[derive(Deserialize, Serialize)]
struct Compared {
    pos: String,
    means: String,
}

fn compared(records: Records<'_>) -> impl Fn(&str) -> Result<Option<Value>, String> {
    move |key| {
        if !key.starts_with("sense/") {
            return parsed(&records)(key);
        }
        let record = records(key)?.map(|record| {
            let read: Compared = serde_json::from_slice(&record)?;
            serde_json::to_value(read)
        });
        record.transpose().map_err(|error| error.to_string())
    }
}

/// The senses of a form as they are listed: plain names between quotes. Reading them as text costs a
/// tenth of what a parsed list does, and the most common words have dozens.
fn senses_in(list: &Record) -> impl Iterator<Item = &str> {
    let list = std::str::from_utf8(list).unwrap_or_default();
    list.split('"').skip(1).step_by(2)
}

fn has_word(form: &str, records: Records<'_>) -> Result<bool, String> {
    let is_plain = |letter: char| letter.is_ascii_alphabetic() || " '-.".contains(letter);
    let form = form.trim();
    if form.is_empty() || !form.chars().all(is_plain) || is_function_word(&form.to_lowercase()) {
        return Ok(false);
    }
    Ok(records(&key(form))?.is_some())
}

/// Whether the dictionary has a lowercase word, as it stands or in a form it comes from.
fn is_known(word: &str, records: Records<'_>) -> Result<bool, String> {
    let has = |form: &str, tags: &BTreeSet<&str>| {
        let list = records(&format!("lemma/{form}"))?;
        let mut senses = list.iter().flat_map(senses_in);
        Ok::<_, String>(senses.any(|sense| is_meant(sense, tags, true)))
    };
    if has(word, &any_class())? {
        return Ok(true);
    }
    for (form, tags) in bases(word, &parsed(&records))? {
        if has(&form, &tags)? {
            return Ok(true);
        }
    }
    Ok(false)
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

pub(super) fn sample(request: &SampleRequest, records: Records<'_>) -> Result<SamplePage, String> {
    request.check().map_err(|error| error.to_string())?;
    let mut page = SamplePage {
        words: 0,
        sounds: 0,
        texts: 0,
        own: 0,
    };
    let mut known = BTreeMap::<String, bool>::new();
    for value in &request.values {
        if has_word(value, records)? {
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
                None => is_function_word(&word) || word.is_ascii() && is_known(&word, records)?,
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

/// The words of a note that say something, without a plural ending.
fn content(text: &str) -> BTreeSet<String> {
    let words = text.unicode_words().map(str::to_lowercase);
    let words = words.filter(|word| word.len() > 2 && !is_function_word(word));
    words
        .map(|word| word.trim_end_matches('s').to_owned())
        .collect()
}

/// Which of these words a definition has too.
fn shared<'a>(definition: &str, note: &'a BTreeSet<String>) -> BTreeSet<&'a str> {
    let is_between = |letter: char| !letter.is_alphanumeric() && letter != '\'';
    let words = definition.split(is_between);
    let words = words
        .map(|word| word.trim_matches('\''))
        .filter(|word| word.len() > 2);
    let known = words.filter_map(|word| {
        let word = word.trim_end_matches('s');
        if word.bytes().any(|letter| letter.is_ascii_uppercase()) {
            note.get(&word.to_lowercase())
        } else {
            note.get(word)
        }
    });
    known.map(String::as_str).collect()
}

/// The meaning whose definition shares the most words with the note, if that is clear, and whether
/// the note explains any of them in words of its own. Notes share few words with the dictionary, so
/// the second says only that both speak of the same thing. The word itself explains nothing: every
/// sentence with it has it, and many definitions do.
fn explained<'a>(form: &str, note: &str, meanings: &'a [Meaning]) -> (Option<&'a Meaning>, bool) {
    let (form, note) = (content(form), content(note));
    if note.is_empty() {
        return (None, false);
    }
    let (mut best, mut most, mut next) = (None, 0, 0);
    let mut is_about = false;
    for meaning in meanings {
        let shared = shared(meaning.text(), &note);
        is_about |= shared.iter().any(|word| !form.contains(*word));
        if shared.len() > most {
            (best, next, most) = (Some(meaning), most, shared.len());
        } else {
            next = next.max(shared.len());
        }
    }
    let is_clear = most >= 2 && most > next && most * 5 >= note.len() * 2;
    (best.filter(|_| is_clear), is_about)
}

/// Whether a text has the word in it, in any form that English gives it, and says more than that.
fn is_held(form: &str, text: &str, records: Records<'_>) -> Result<bool, String> {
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
                if let Some(tags) = bases(word, &parsed(&records))?.get(wanted) {
                    let list = records(&format!("lemma/{wanted}"))?;
                    let mut senses = list.iter().flat_map(senses_in);
                    is_same = senses.any(|sense| is_meant(sense, tags, true));
                }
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

/// Only something written with these letters can be compared with the dictionary.
fn is_comparable(meaning: &str) -> bool {
    meaning.chars().any(|letter| letter.is_ascii_alphabetic())
}

/// The meanings of a word that a note's meaning fits, or the only one it has, and whether any fits. Only
/// the first `most` are compared.
pub(super) fn senses(
    item: &Dot,
    meaning: &str,
    most: usize,
    lookup: &impl Fn(&str) -> Result<Option<Value>, String>,
) -> Result<(Vec<Dot>, bool), String> {
    // Where nothing can fit, only a word with a single meaning needs one to be read.
    let most = if is_comparable(meaning) { most } else { 1 };
    let all = links::meanings(item, &[], &[], most, lookup);
    let (all, is_more) = all.map_err(|error| error.to_string())?;
    let form = item.as_str().split_once(':').map_or("", |(_, form)| form);
    let form = &form.replace('_', " ");
    let note = pieces(meaning, &IDLE);
    let mut fitting: Vec<_> = all
        .iter()
        .filter(|meaning| fits(&note, &[meaning.text().to_owned()], &IDLE))
        .collect();
    let mut is_fitting = !fitting.is_empty();
    if !is_fitting {
        let (explained, is_about) = explained(form, meaning, &all);
        fitting.extend(explained);
        is_fitting = is_about;
    }
    if let (true, false, [only]) = (fitting.is_empty(), is_more, all.as_slice()) {
        fitting.push(only);
    }
    let senses = fitting
        .into_iter()
        .map(Meaning::dot)
        .collect::<Result<_, _>>()?;
    Ok((senses, is_fitting))
}

fn note(note: &NoteText, records: Records<'_>) -> Result<NoteMatch, String> {
    let form = has_word(&note.form, records)?;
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
        out.held = Some(is_held(&note.form, &note.text, records)?);
    }
    if !form {
        return Ok(out);
    }
    let item = key(&note.form).replacen("lemma/", "wordnet:", 1);
    let item = Dot::parse(&item).map_err(|error| error.to_string())?;
    let (senses, is_fitting) = senses(&item, &note.meaning, COMPARED, &compared(records))?;
    out.meaning = is_comparable(&note.meaning).then_some(is_fitting);
    out.senses = senses;
    out.item = Some(item);
    Ok(out)
}

pub(super) fn matched(request: &MatchRequest, records: Records<'_>) -> Result<MatchPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let notes = request.notes.iter().map(|one| note(one, records));
    Ok(MatchPage {
        notes: notes.collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn stored(value: Value) -> Record {
        Record::new(value.to_string().into_bytes())
    }

    fn records(key: &str) -> Result<Option<Record>, String> {
        let sense = |definition: &str| json!({"pos": "noun", "means": definition, "words": []});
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
        }
        .map(stored))
    }

    fn told(form: &str, meaning: &str) -> (bool, Vec<String>, Option<bool>) {
        let text = NoteText {
            form: form.into(),
            sound: String::new(),
            meaning: meaning.into(),
            text: String::new(),
        };
        let found = note(&text, &records).unwrap();
        let senses = found.senses.iter().map(ToString::to_string).collect();
        (found.item.is_some(), senses, found.meaning)
    }

    #[test]
    fn a_text_holds_a_word_in_every_form_and_never_a_part_of_another_word() {
        let records = |key: &str| {
            Ok(match key {
                "lemma/eat" => Some(json!(["wn30:v:1:eat"])),
                "lemma/give" => Some(json!(["wn30:v:2:give"])),
                "exception/verb/ate" => Some(json!(["eat"])),
                "exception/verb/gave" => Some(json!(["give"])),
                _ => None,
            }
            .map(stored))
        };
        let held = |form: &str, text: &str| is_held(form, text, &records).unwrap();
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
