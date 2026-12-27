//! Words glued together that no dictionary has: the parts, each a word of the dictionary. The last
//! part decides the class; a linking letter (*Arbeit·s·zimmer*) may stand before it.
use crate::{
    analyses::{self, Class, How, Reading},
    lexicon::{Lexicon, Line, fold},
    words::Token,
};
use std::rc::Rc;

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
/// In so many compounds of the dictionary a first part of three letters must stand: *Bus*, but not *Kon*.
const FEW: u32 = 5;
/// The least weight of a last part of three letters: *Tag*, but not *Gun*.
const USUAL: u32 = 300;
/// Prefixes that make new words freely: *Ein·wahl*, *mit·steigern*. They are a closed class.
const PREFIXES: [&str; 12] = [
    "auf", "aus", "bei", "ein", "her", "hin", "los", "mit", "nach", "vor", "weg", "weiter",
];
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
                None => divide(lexicon, piece, noun, &mut tries)?,
            };
            // *US-Qualität*: a name before the last part is left out, not the whole word.
            last_known = found.is_some();
            let placed = found.into_iter().flatten();
            parts.extend(placed.map(|(a, b, readings)| (from + a, from + b, readings)));
            from += piece.len() + 1;
        }
        return Ok(last_known.then_some(parts));
    }
    divide(lexicon, word, noun, &mut tries)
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

/// The stems that a part before another one can have, the whole text first: *Klassen*, *Klasse·n*.
fn stems(text: &str) -> impl Iterator<Item = &str> {
    let linked = LINKS.iter().filter_map(|link| text.strip_suffix(link));
    std::iter::once(text)
        .chain(linked)
        .filter(|stem| stem.chars().count() >= SHORTEST)
}

/// What `text` means before another part, and how long it is without its linking letter. The dictionary says it by
/// its own compounds: *Straf·* is *Strafe* and not *strafen*. A text that begins none of them must be a word
/// that can stand there, and not a form such as *sprach* or *ham*.
fn before_another(
    lexicon: &Lexicon<'_>,
    text: &str,
) -> Result<Option<(usize, Vec<Reading>)>, String> {
    let mut best: Option<(u32, usize, Vec<Reading>)> = None;
    for stem in stems(text) {
        let known = lexicon.known(&fold(stem))?;
        let Some(first) = known.firsts.first() else {
            continue;
        };
        let least = if stem.chars().count() == SHORTEST {
            FEW
        } else {
            1
        };
        if first.weight < least
            || best
                .as_ref()
                .is_some_and(|(most, ..)| *most >= first.weight)
        {
            continue;
        }
        let readings = known.firsts.iter().map(|line| Reading {
            line: line.clone(),
            how: How::Exact,
        });
        best = Some((first.weight, stem.len(), readings.collect()));
    }
    if let Some((_, length, readings)) = best {
        return Ok(Some((length, readings)));
    }
    for stem in stems(text).filter(|stem| stem.chars().count() > SHORTEST) {
        let Some(mut readings) = known(lexicon, stem)? else {
            continue;
        };
        readings.retain(|r| match r.line.kind {
            Class::Verb => r.forms().iter().any(|f| f.infinitive || f.imperative),
            Class::Article | Class::Pronoun => false,
            _ => !matches!(r.class(), "interjection" | "contraction" | "conjunction"),
        });
        analyses::keep(&mut readings, |r| r.is(Class::Noun));
        if !readings.is_empty() {
            return Ok(Some((stem.len(), readings)));
        }
    }
    Ok(None)
}

/// Everything before the last part: one part, or several, each longest first.
fn lead(
    lexicon: &Lexicon<'_>,
    left: &str,
    depth: usize,
    tries: &mut usize,
) -> Result<Option<Vec<Found>>, String> {
    if let Some((length, readings)) = before_another(lexicon, left)? {
        return Ok(Some(vec![(0, length, readings)]));
    }
    if PREFIXES.contains(&&*fold(left)) {
        // *ein* is no article here, and then nothing is said about it.
        let mut readings = analyses::find(lexicon, left)?;
        readings.retain(|r| r.is(Class::Preposition) || r.is(Class::Other));
        let shown = (!readings.is_empty()).then_some((0, left.len(), readings));
        return Ok(Some(shown.into_iter().collect()));
    }
    let bounds: Vec<usize> = left.char_indices().map(|(at, _)| at).collect();
    if bounds.len() < 2 * SHORTEST || depth > 1 {
        return Ok(None);
    }
    for &at in &bounds[SHORTEST..=bounds.len() - SHORTEST] {
        if *tries >= TRIES {
            break;
        }
        *tries += 1;
        if needs_s(&left[..at]) {
            continue;
        }
        let Some((length, readings)) = before_another(lexicon, &left[at..])? else {
            continue;
        };
        if let Some(mut parts) = lead(lexicon, &left[..at], depth + 1, tries)? {
            parts.push((at, at + length, readings));
            return Ok(Some(parts));
        }
    }
    Ok(None)
}

/// The longest last part first, then the parts before it.
fn divide(
    lexicon: &Lexicon<'_>,
    word: &str,
    noun: bool,
    tries: &mut usize,
) -> Result<Option<Vec<Found>>, String> {
    let bounds: Vec<usize> = word.char_indices().map(|(at, _)| at).collect();
    let count = bounds.len();
    if count < 2 * SHORTEST {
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
        // *begleitende* does not end in *Ende* or *enden*: a verb has only a prefix or an adjective before it, as in
        // *hochsetzen*.
        let left = fold(&word[..at]);
        let before = lexicon.known(&left)?;
        // The dictionary has the longer ones as adverbs and prepositions: *heraus·springen*, *entgegen·hob*.
        let small = |line: &Rc<Line>| line.kind == Class::Preposition || line.class() == "adverb";
        let prefix = PREFIXES.contains(&&*left)
            || left.chars().count() > SHORTEST && before.words.first().is_some_and(small);
        let adjective = before
            .firsts
            .first()
            .is_some_and(|line| line.kind == Class::Adjective);
        head.retain(|reading| match reading.line.kind {
            Class::Noun => noun,
            _ if noun => false,
            Class::Verb => reading
                .forms()
                .iter()
                .any(|form| prefix || form.participle || adjective && form.infinitive),
            Class::Article | Class::Pronoun | Class::Preposition => false,
            _ => true,
        });
        let short = word[at..].chars().count() == SHORTEST;
        let usual = head.iter().map(|r| r.line.weight).max();
        if usual.is_none_or(|usual| short && usual < USUAL) || needs_s(&word[..at]) {
            continue;
        }
        if let Some(mut parts) = lead(lexicon, &word[..at], 0, tries)? {
            // A last part that the dictionary has stays whole: its own entry says what it is made of.
            parts.push((at, word.len(), head));
            return Ok(Some(parts));
        }
        if noun && only_last.is_none() && word[at..].chars().count() >= SURE {
            only_last = Some(vec![(at, word.len(), head)]);
        }
    }
    Ok(only_last)
}

/// The last part of a word, known or not: *satz* of *Nebensatz*.
pub fn head(lexicon: &Lexicon<'_>, word: &str) -> Result<Option<String>, String> {
    let mut tries = 0;
    let parts = divide(lexicon, word, true, &mut tries)?;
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
