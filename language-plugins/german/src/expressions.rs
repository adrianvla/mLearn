//! Fixed expressions with gaps: *eine Entscheidung treffen*, *auf jemanden warten*, *sich freuen
//! auf*. Every word of the expression stands in the clause, in any order; a gap takes any word.
use crate::{
    analyses::Class,
    clauses::{Clause, text_of},
    lexicon::{Lexicon, is_article, work},
    links,
    read::{Extra, Word, places_of},
};

const PREPOSITIONS: [&str; 16] = [
    "an", "auf", "aus", "bei", "durch", "für", "gegen", "in", "mit", "nach", "über", "um", "unter",
    "von", "vor", "zu",
];
const REFLEXIVE: [&str; 5] = ["mich", "dich", "sich", "uns", "euch"];

/// The basic forms that expressions are looked up by, and whether each is a small word. A preposition goes
/// with too much to be one: *mit etwas haben*.
fn anchors(word: &Word) -> Vec<(&str, bool)> {
    let mut lemmas: Vec<(&str, bool)> = Vec::new();
    for reading in &word.readings {
        let content = reading.is(Class::Noun)
            || reading.is(Class::Verb)
            || reading.is(Class::Adjective)
            || reading.class().starts_with("adv");
        let lemma = reading.line.folded_lemma();
        // *an seiner Seite* has nothing of the verb in *an sein*.
        let possessive = reading.is(Class::Article) && lemma == "sein";
        if !reading.is(Class::Preposition)
            && !possessive
            && !lemmas.iter().any(|(known, _)| *known == lemma)
        {
            lemmas.push((lemma, !content));
        }
    }
    lemmas.truncate(2);
    lemmas
}

/// The words of an expression in any order: *Eine Entscheidung hat er getroffen*.
fn anywhere(there: &[(usize, Vec<&str>)], wanted: &[String]) -> Option<Vec<usize>> {
    let mut used: Vec<usize> = Vec::with_capacity(wanted.len());
    for word in wanted {
        let mut free = there.iter().filter(|(at, _)| !used.contains(at));
        let (at, _) = free.find(|(_, names)| names.contains(&word.as_str()))?;
        used.push(*at);
    }
    Some(used)
}

/// The words of an expression in their order, and side by side unless it has a gap. Small words are in
/// every clause, and only this makes them one expression: *zu zweit*, *weder … noch*.
fn in_order(there: &[(usize, Vec<&str>)], wanted: &[String], gap: bool) -> Option<Vec<usize>> {
    let is = |place: usize, word: &String| there[place].1.contains(&word.as_str());
    let (first, others) = wanted.split_first()?;
    let mut starts = (0..there.len()).filter(|&place| is(place, first));
    starts.find_map(|start| {
        let mut used = vec![there[start].0];
        let mut next = start + 1;
        for word in others {
            let end = if gap {
                there.len()
            } else {
                there.len().min(next + 1)
            };
            let place = (next..end).find(|&place| is(place, word))?;
            used.push(there[place].0);
            next = place + 1;
        }
        Some(used)
    })
}

/// The preposition inside a contraction (*am*, *zur*) or a word such as *darauf* and *worüber*.
pub fn preposition_in(text: &str) -> Option<&str> {
    let short = match text {
        "am" | "ans" => "an",
        "im" | "ins" => "in",
        "beim" => "bei",
        "vom" => "von",
        "zum" | "zur" => "zu",
        _ => "",
    };
    if !short.is_empty() {
        return Some(short);
    }
    let points = ["dar", "wor", "da", "wo"]
        .iter()
        .find_map(|start| text.strip_prefix(start));
    points
        .or_else(|| text.strip_suffix('s'))
        .filter(|rest| PREPOSITIONS.contains(rest))
}

/// Every folded name a word can be found by in an expression.
fn names(word: &Word) -> Vec<&str> {
    let text = text_of(word);
    let mut names: Vec<&str> = Vec::new();
    names.extend(preposition_in(text));
    if REFLEXIVE.contains(&text) {
        names.push("sich");
    }
    for reading in &word.readings {
        let lemma = reading.line.folded_lemma();
        if !names.contains(&lemma) {
            names.push(lemma);
        }
    }
    names.push(text);
    names
}

pub fn find(
    words: &[Word],
    clauses: &[Clause],
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Extra>, String> {
    let mut out: Vec<Extra> = Vec::new();
    for clause in clauses.iter().filter(|clause| clause.words.len() > 1) {
        let mut named: Vec<String> = Vec::new();
        let mut looked_up: Vec<&str> = Vec::new();
        let mut there: Vec<(usize, Vec<&str>)> = Vec::new();
        for &anchor in &clause.words {
            for (lemma, small) in anchors(&words[anchor]) {
                if looked_up.contains(&lemma) {
                    continue;
                }
                looked_up.push(lemma);
                let patterns = lexicon.patterns(lemma)?;
                lexicon.work(work::MATCH * (patterns.len() * clause.words.len() / 64))?;
                if there.is_empty() && !patterns.is_empty() {
                    there = clause
                        .words
                        .iter()
                        .map(|&at| (at, names(&words[at])))
                        .collect();
                }
                for pattern in patterns.iter() {
                    if pattern.wanted.len() < 2 || named.contains(&pattern.name) {
                        continue;
                    }
                    let found = if small {
                        in_order(&there, &pattern.wanted, pattern.gap)
                    } else {
                        anywhere(&there, &pattern.wanted)
                    };
                    let Some(mut used) = found else {
                        continue;
                    };
                    if pattern.article {
                        let before: Vec<usize> = used
                            .iter()
                            .filter_map(|&at| clause.words.iter().position(|&w| w == at))
                            .filter_map(|place| place.checked_sub(1).map(|p| clause.words[p]))
                            .filter(|at| !used.contains(at))
                            .filter(|&at| {
                                words[at].has(Class::Article) && is_article(text_of(&words[at]))
                            })
                            .collect();
                        used.extend(before);
                    }
                    named.push(pattern.name.clone());
                    out.push(Extra {
                        item: links::expression_dot(&pattern.name)?,
                        hints: vec![links::expression_hint(&pattern.name, lemma)],
                        places: places_of(words, &used),
                    });
                }
            }
        }
    }
    Ok(out)
}
