//! Somebody else's notes: what a field of them could be, and which entry one is about.
use super::{hiragana, links, validate_entry, Candidate};
use crate::Token;
use mlearn_core::{
    history::Dot,
    package::{MatchPage, MatchRequest, NoteMatch, NoteText, SamplePage, SampleRequest},
};
use mlearn_language_sdk::{
    notes::{can_fit, fits, pieces},
    serde_json::Value,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// Words that lead an English gloss and say nothing.
const IDLE: [&str; 5] = ["to", "a", "an", "the", "be"];
/// A word is made of at most so many parts of the analyzer.
const PARTS: usize = 6;
/// More entries than this share no form and sound that anybody could tell apart.
const SAME: usize = 16;

/// So much of a value shows whether it is Japanese, and so much of a text whether it has a word. A
/// call holds many of them, and reading a text costs far more than anything else here.
const VALUE_BYTES: usize = 120;
const TEXT_BYTES: usize = 180;

fn cut(text: &str, from: usize, most: usize) -> &str {
    let at = |wanted: usize| {
        let mut places = (0..=wanted.min(text.len())).rev();
        places.find(|at| text.is_char_boundary(*at)).unwrap_or(0)
    };
    &text[at(from)..at(from + most)]
}

fn is_kana(letter: char) -> bool {
    matches!(letter, '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}' | 'ー')
}

/// The sound a note writes, also as 食[た]べる. Nothing if it is not written in kana.
pub(super) fn sound(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text.trim();
    while let Some(start) = rest.find(['[', '［']) {
        let (before, after) = rest.split_at(start);
        let after = after.trim_start_matches(['[', '［']);
        let (inside, after) = after.split_once([']', '］'])?;
        // The brackets tell how the characters right before them sound.
        out.push_str(before.trim_end_matches(|letter: char| !is_kana(letter) && letter != ' '));
        out.push_str(inside.split([',', ';']).next().unwrap_or_default());
        rest = after;
    }
    out.push_str(rest);
    let is_quiet =
        |letter: char| letter.is_whitespace() || "、。・．.！？!?,()（）「」-~〜".contains(letter);
    let kana: String = out.chars().filter(|letter| !is_quiet(*letter)).collect();
    (!kana.is_empty() && kana.chars().all(is_kana)).then(|| hiragana(&kana))
}

pub(super) fn entries(
    form: &str,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<Candidate>, String> {
    if form.is_empty() || form.len() + 5 > 256 {
        return Ok(Vec::new());
    }
    let Some(found) = lookup(&format!("form/{form}"))? else {
        return Ok(Vec::new());
    };
    Vec::<Candidate>::deserialize(found.as_ref()).map_err(|error| error.to_string())
}

pub(super) fn sample(
    request: &SampleRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<SamplePage, String> {
    request.check().map_err(|error| error.to_string())?;
    let mut page = SamplePage {
        words: 0,
        sounds: 0,
        texts: 0,
        own: 0,
    };
    for value in &request.values {
        let value = value.trim();
        page.sounds += u32::from(sound(value).is_some());
        if !entries(value, lookup)?.is_empty() {
            page.words += 1;
            // Characters alone can be a word of another language too.
            page.own += u32::from(value.chars().any(is_kana));
            continue;
        }
        // Without a single hiragana it could as well be another language written with characters.
        if !value
            .chars()
            .any(|letter| ('\u{3041}'..='\u{3096}').contains(&letter))
        {
            continue;
        }
        let tokens = analyze(cut(value, 0, VALUE_BYTES))?;
        let is_word = |token: &&Token| {
            token
                .pos
                .first()
                .is_none_or(|class| !class.ends_with("記号"))
        };
        let (known, all) = tokens
            .iter()
            .filter(is_word)
            .fold((0, 0), |(known, all), token| {
                (known + usize::from(!token.oov), all + 1)
            });
        let is_text = u32::from(all >= 3 && known * 10 >= all * 8);
        page.texts += is_text;
        page.own += is_text;
    }
    Ok(page)
}

/// The meanings of an entry that a note's meaning fits, or the only one it has. Only those that are
/// written with this form.
pub(super) fn senses(
    item: &Dot,
    form: &str,
    meaning: &str,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<(Vec<Dot>, bool), String> {
    let number = item.as_str().trim_start_matches("jmdict:");
    let Some(entry) = lookup(&format!("entry/{number}"))? else {
        return Ok((Vec::new(), false));
    };
    let entry = validate_entry(item.as_str(), &entry)?;
    let note = pieces(meaning, &IDLE);
    let all = links::senses_of(&entry, form);
    let fitting = all
        .iter()
        .filter(|sense| fits(&note, &sense.glosses, &IDLE));
    let fitting: Vec<_> = fitting.copied().collect();
    let is_fitting = !fitting.is_empty();
    let senses = match (is_fitting, all.as_slice()) {
        (false, [_]) => all,
        _ => fitting,
    };
    let dots = senses
        .into_iter()
        .map(|sense| links::sense_dot(&entry.item_id, sense));
    Ok((dots.collect::<Result<_, _>>()?, is_fitting))
}

/// Whether a text has the word in it, in any form, and says more than that. The end of a word
/// changes, so its last part is compared as the dictionary writes it too.
fn is_held(
    form: &str,
    text: &str,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
) -> Result<bool, String> {
    let (form, text) = (form.trim(), text.trim());
    if form.is_empty() || form == text {
        return Ok(false);
    }
    // Only the end of a word changes, so a long text is read around the place where it may begin.
    let begin = form.chars().next();
    let place = text
        .find(form)
        .or_else(|| text.find(begin?))
        .unwrap_or_default();
    let from = if text.len() > TEXT_BYTES {
        place.saturating_sub(TEXT_BYTES / 3)
    } else {
        0
    };
    let tokens = analyze(cut(text, from, TEXT_BYTES))?;
    for start in 0..tokens.len() {
        let mut before = String::new();
        for token in tokens[start..].iter().take(PARTS) {
            let ends = [&token.surface, &token.lemma, &token.normalized];
            let mut ends = ends
                .into_iter()
                .filter_map(|end| form.strip_suffix(end.as_str()));
            if ends.any(|rest| rest == before) {
                return Ok(true);
            }
            before.push_str(&token.surface);
            if !form.starts_with(&before) {
                break;
            }
        }
    }
    Ok(false)
}

fn note(
    note: &NoteText,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    records: &impl Fn(&str) -> Result<Option<Rc<String>>, String>,
) -> Result<NoteMatch, String> {
    let form = note.form.trim();
    let found = entries(form, lookup)?;
    let mut out = NoteMatch {
        item: None,
        senses: Vec::new(),
        form: !found.is_empty(),
        sound: None,
        meaning: None,
        held: None,
    };
    if !note.text.trim().is_empty() {
        out.held = Some(is_held(form, &note.text, analyze)?);
    }
    let spoken = sound(&note.sound);
    let has_sound = |found: &&Candidate| {
        spoken
            .as_ref()
            .is_none_or(|sound| *sound == hiragana(&found.reading))
    };
    let same: BTreeSet<_> = found
        .iter()
        .filter(has_sound)
        .map(|found| found.id.as_str())
        .collect();
    if out.form {
        out.sound = spoken.is_some().then_some(!same.is_empty());
    }
    if same.is_empty() || same.len() > SAME {
        return Ok(out);
    }
    // The dictionary explains in English, so a meaning in another script cannot be compared, and tells
    // no two entries apart.
    let is_comparable = note
        .meaning
        .chars()
        .any(|letter| letter.is_ascii_alphabetic());
    if !is_comparable && same.len() > 1 {
        return Ok(out);
    }
    // A short word in kana can be a dozen entries, and most of them are ruled out as they are stored.
    let meant = pieces(&note.meaning, &IDLE);
    let is_open = |id: &str| {
        let record = records(&format!("entry/{}", id.trim_start_matches("jmdict:")))?;
        Ok::<_, String>(record.is_some_and(|record| can_fit(&meant, &record)))
    };
    let mut fitting = BTreeMap::new();
    for id in &same {
        if same.len() > 1 && !is_open(id)? {
            continue;
        }
        let item = Dot::parse(id).map_err(|error| error.to_string())?;
        fitting.insert(*id, senses(&item, form, &note.meaning, lookup)?);
    }
    out.meaning = is_comparable.then(|| fitting.values().any(|(_, fits)| *fits));
    if same.len() > 1 {
        fitting.retain(|_, (_, fits)| *fits);
    }
    if fitting.len() == 1 {
        if let Some((id, (senses, _))) = fitting.pop_first() {
            out.item = Some(Dot::parse(id).map_err(|error| error.to_string())?);
            out.senses = senses;
        }
    }
    Ok(out)
}

pub(super) fn matched(
    request: &MatchRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    records: &impl Fn(&str) -> Result<Option<Rc<String>>, String>,
) -> Result<MatchPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let notes = request.notes.iter();
    let notes = notes.map(|one| note(one, analyze, lookup, records));
    Ok(MatchPage {
        notes: notes.collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn lookup(key: &str) -> Result<Option<Rc<Value>>, String> {
        let entry = |id: u32, form: &str, reading: &str, senses: &[&str]| {
            let senses: Vec<_> = senses
                .iter()
                .enumerate()
                .map(|(at, gloss)| json!({"name": format!("m{at}"), "pos": ["noun"], "glosses": [gloss]}))
                .collect();
            json!({"targetId": format!("jmdict:{id}"), "headword": form, "senses": senses,
                "variants": [{"written": form, "reading": reading}]})
        };
        let found = |id: u32, reading: &str| json!({"id": format!("jmdict:{id}"), "reading": reading, "classes": ["名詞"]});
        Ok(match key {
            "form/橋" => Some(json!([found(1, "はし"), found(2, "きょう")])),
            "form/バス" => Some(json!([found(3, "バス"), found(4, "バス")])),
            "form/山" => Some(json!([found(5, "やま")])),
            "entry/1" => Some(entry(1, "橋", "はし", &["bridge"])),
            "entry/2" => Some(entry(2, "橋", "きょう", &["pons"])),
            "entry/3" => Some(entry(3, "バス", "バス", &["bus"])),
            "entry/4" => Some(entry(4, "バス", "バス", &["bath"])),
            "entry/5" => Some(entry(5, "山", "やま", &["mountain", "mine"])),
            _ => None,
        }
        .map(Rc::new))
    }

    fn told(
        form: &str,
        sound: &str,
        meaning: &str,
    ) -> (Option<String>, usize, Option<bool>, Option<bool>) {
        let text = NoteText {
            form: form.into(),
            sound: sound.into(),
            meaning: meaning.into(),
            text: String::new(),
        };
        let records = |key: &str| Ok(lookup(key)?.map(|value| Rc::new(value.to_string())));
        let found = note(&text, &mut |_| Ok(Vec::new()), &lookup, &records).unwrap();
        (
            found.item.map(|item| item.to_string()),
            found.senses.len(),
            found.sound,
            found.meaning,
        )
    }

    #[test]
    fn a_note_is_certain_only_when_form_sound_and_meaning_leave_one_entry() {
        let item = |number: u32| Some(format!("jmdict:{number}"));
        assert_eq!(
            told("橋", "はし", "bridge"),
            (item(1), 1, Some(true), Some(true))
        );
        assert_eq!(told("橋", "ハシ", "다리"), (item(1), 1, Some(true), None));
        assert_eq!(told("橋", "", "a bridge"), (item(1), 1, None, Some(true)));
        assert_eq!(told("橋", "", "다리"), (None, 0, None, None));
        assert_eq!(told("橋", "はな", "bridge"), (None, 0, Some(false), None));
        assert_eq!(
            told("バス", "バス", "bus"),
            (item(3), 1, Some(true), Some(true))
        );
        assert_eq!(told("バス", "バス", "버스"), (None, 0, Some(true), None));
        assert_eq!(
            told("バス", "バス", "vehicle"),
            (None, 0, Some(true), Some(false))
        );
        assert_eq!(told("山", "やま", "산"), (item(5), 0, Some(true), None));
        assert_eq!(
            told("山", "山[やま]", "mine"),
            (item(5), 1, Some(true), Some(true))
        );
        assert_eq!(told("谷", "たに", "valley"), (None, 0, None, None));
    }

    #[test]
    fn a_text_holds_a_word_in_every_form_and_never_a_part_of_another_word() {
        let mut analyze = |text: &str| {
            let parts: &[(&str, &str)] = match text {
                "魚を食べました" => &[
                    ("魚", "魚"),
                    ("を", "を"),
                    ("食べ", "食べる"),
                    ("まし", "ます"),
                    ("た", "た"),
                ],
                "勉強しています" => &[
                    ("勉強", "勉強"),
                    ("し", "する"),
                    ("て", "て"),
                    ("い", "いる"),
                    ("ます", "ます"),
                ],
                "日本" => &[("日本", "日本")],
                _ => &[],
            };
            let token = |(surface, lemma): &(&str, &str)| Token {
                start: 0,
                end: surface.len(),
                surface: (*surface).into(),
                display_text: None,
                lemma: (*lemma).into(),
                normalized: (*lemma).into(),
                reading: String::new(),
                pos: Vec::new(),
                oov: false,
            };
            Ok(parts.iter().map(token).collect())
        };
        let mut held = |form: &str, text: &str| is_held(form, text, &mut analyze).unwrap();
        assert!(held("食べる", "魚を食べました"));
        assert!(held("魚", "魚を食べました"));
        assert!(held("勉強する", "勉強しています"));
        assert!(!held("日", "日本"));
        assert!(!held("日本", "日本"));
        assert!(!held("飲む", "魚を食べました"));
    }

    #[test]
    fn a_long_text_is_read_around_the_word_and_no_further() {
        let mut read = Vec::new();
        let mut analyze = |text: &str| {
            read.push(text.to_owned());
            Ok(Vec::new())
        };
        let long = format!("{}魚を食べました{}", "あ".repeat(90), "い".repeat(90));
        is_held("食べる", &long, &mut analyze).unwrap();
        is_held("魚", "魚を食べました", &mut analyze).unwrap();
        assert!(read[0].contains("魚を食べました") && read[0].len() <= TEXT_BYTES);
        assert_eq!(read[1], "魚を食べました");
    }

    #[test]
    fn a_sound_is_read_from_kana_and_from_brackets_and_from_nothing_else() {
        assert_eq!(sound("タベ る").as_deref(), Some("たべる"));
        assert_eq!(sound(" 食[た]べ 物[もの]").as_deref(), Some("たべもの"));
        assert_eq!(sound("コーヒー").as_deref(), Some("こーひー"));
        for other in ["", "hashi", "橋", "xué", "たべる [0", "。"] {
            assert_eq!(sound(other), None, "{other}");
        }
    }
}
