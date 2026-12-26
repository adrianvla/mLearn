//! Words glued together that no dictionary has: the parts, each a word of the dictionary. The last
//! part decides the class; a linking letter (*Arbeit·s·zimmer*) may stand before it.
use crate::{
    analyses::{self, Class, Reading},
    lexicon::Lexicon,
    words::Token,
};

/// A part of a compound, with its place in bytes.
#[derive(Clone, Debug)]
pub struct Part {
    pub from: usize,
    pub to: usize,
    pub readings: Vec<Reading>,
}

const LINKS: [&str; 7] = ["s", "es", "n", "en", "er", "e", "ens"];
const SHORTEST: usize = 3;
/// A last part of so many letters is sure even when nothing is known before it: *Donau·schifffahrt*.
const SURE: usize = 8;
/// How many endings one word may try, so that a long unknown word stays cheap.
const TRIES: usize = 48;

/// A part found in the text: from and to in bytes of the word, and its readings.
type Found = (usize, usize, Vec<Reading>);

/// The parts of a word that no dictionary has, with their places in the text.
#[inline(never)]
pub fn parts(lexicon: &Lexicon<'_>, text: &str, token: &Token) -> Result<Vec<Part>, String> {
    let found = split(lexicon, &token.text)?;
    Ok(found.map_or_else(Vec::new, |parts| placed(parts, text, token)))
}

fn split(lexicon: &Lexicon<'_>, word: &str) -> Result<Option<Vec<Found>>, String> {
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 2 * SHORTEST || word.contains('\'') || word.contains('.') {
        return Ok(None);
    }
    let noun = word.chars().next().is_some_and(char::is_uppercase);
    let mut tries = 0;
    if word.contains('-') {
        let mut parts = Vec::new();
        let mut from = 0;
        let mut last_known = false;
        for piece in word.split('-') {
            if piece.is_empty() {
                return Ok(None);
            }
            let noun = piece.starts_with(char::is_uppercase);
            let last = from + piece.len() == word.len();
            let mut whole = known(lexicon, piece)?;
            if noun && last {
                whole = whole.and_then(ending);
            }
            let found = match whole {
                Some(readings) => Some(vec![(0, piece.len(), readings)]),
                None => split_at(lexicon, piece, noun, 0, &mut tries)?,
            };
            // *US-Qualität*: a name before the last part is left out, not the whole word.
            last_known = found.is_some();
            let placed = found.into_iter().flatten();
            parts.extend(placed.map(|(a, b, readings)| (from + a, from + b, readings)));
            from += piece.len() + 1;
        }
        return Ok(last_known.then_some(parts));
    }
    split_at(lexicon, word, noun, 0, &mut tries)
}

/// What the last part with a capital can be: a noun, else a verb used as one or an abbreviation.
/// *Online-Angeboten* does not end in *anbieten*.
fn ending(mut readings: Vec<Reading>) -> Option<Vec<Reading>> {
    let noun = readings.iter().any(|r| r.is(Class::Noun));
    readings.retain(|r| {
        r.is(Class::Noun)
            || !noun
                && (r.class() == "abbreviation" || r.forms().iter().any(|form| form.infinitive))
    });
    (!readings.is_empty()).then_some(readings)
}

/// Nouns with these endings always take an *s* before the next part: *Abrechnung·s·panne*, never
/// *Abrechnung·spanne*. *Sprung* and *Schwung* only look like them.
fn needs_s(left: &str) -> bool {
    const ENDINGS: [&str; 7] = ["ung", "heit", "keit", "schaft", "tion", "tät", "ling"];
    const OTHERS: [&str; 4] = ["sprung", "schwung", "Sprung", "Schwung"];
    ENDINGS.iter().any(|ending| left.ends_with(ending))
        && !OTHERS.iter().any(|other| left.ends_with(other))
}

fn known(lexicon: &Lexicon<'_>, text: &str) -> Result<Option<Vec<Reading>>, String> {
    let readings = analyses::find(lexicon, text)?;
    Ok((!readings.is_empty()).then_some(readings))
}

/// The longest last part first, then the parts before it.
fn split_at(
    lexicon: &Lexicon<'_>,
    word: &str,
    noun: bool,
    depth: usize,
    tries: &mut usize,
) -> Result<Option<Vec<Found>>, String> {
    let bounds: Vec<usize> = word.char_indices().map(|(at, _)| at).collect();
    let count = bounds.len();
    if count < 2 * SHORTEST || depth > 2 {
        return Ok(None);
    }
    let mut only_last = None;
    for &at in &bounds[SHORTEST..=count - SHORTEST] {
        if *tries >= TRIES {
            break;
        }
        *tries += 1;
        let Some(mut head) = known(lexicon, &word[at..])? else {
            continue;
        };
        if noun {
            if !head.iter().any(|reading| reading.is(Class::Noun)) {
                continue;
            }
            head.retain(|reading| reading.is(Class::Noun));
        }
        let left = &word[..at];
        if needs_s(left) {
            continue;
        }
        if let Some(readings) = known(lexicon, left)? {
            return Ok(Some(vec![(0, at, readings), (at, word.len(), head)]));
        }
        for link in LINKS {
            let Some(stem) = left.strip_suffix(link) else {
                continue;
            };
            if stem.chars().count() < SHORTEST {
                continue;
            }
            if let Some(readings) = known(lexicon, stem)? {
                return Ok(Some(vec![
                    (0, stem.len(), readings),
                    (at, word.len(), head),
                ]));
            }
        }
        if let Some(mut parts) = split_at(lexicon, left, false, depth + 1, tries)? {
            parts.push((at, word.len(), head));
            return Ok(Some(parts));
        }
        if depth == 0 && noun && only_last.is_none() && word[at..].chars().count() >= SURE {
            only_last = Some(vec![(at, word.len(), head)]);
        }
    }
    Ok(only_last)
}

/// The last part of a word, known or not: *satz* of *Nebensatz*.
pub fn head(lexicon: &Lexicon<'_>, word: &str) -> Result<Option<String>, String> {
    let mut tries = 0;
    let parts = split_at(lexicon, word, true, 0, &mut tries)?;
    Ok(parts.and_then(|parts| parts.last().map(|(from, _, _)| word[*from..].to_owned())))
}

/// The parts in bytes of the whole text. The word as looked up may lack signs of the text, such as
/// a hyphen at the end of a line.
fn placed(parts: Vec<Found>, text: &str, token: &Token) -> Vec<Part> {
    let source = &text[token.start..token.end];
    let mut map: Vec<usize> = Vec::with_capacity(token.text.len() + 1);
    let mut source_chars = source.char_indices().peekable();
    for (_, c) in token.text.char_indices() {
        let same = |s: char| s == c || c == '\'' && matches!(s, '’' | 'ʼ');
        while let Some(&(_, s)) = source_chars.peek() {
            if same(s) {
                break;
            }
            source_chars.next();
        }
        let at = source_chars.next().map_or(source.len(), |(at, _)| at);
        for _ in 0..c.len_utf8() {
            map.push(token.start + at);
        }
    }
    map.push(token.end);
    let end_of = |byte: usize| {
        if byte >= token.text.len() {
            return token.end;
        }
        let before = token.text[..byte]
            .chars()
            .next_back()
            .map_or(0, char::len_utf8);
        map[byte - before] + before
    };
    parts
        .into_iter()
        .map(|(from, to, readings)| Part {
            from: map[from.min(map.len() - 1)],
            to: end_of(to),
            readings,
        })
        .collect()
}
