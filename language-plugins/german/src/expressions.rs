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

fn anchors(word: &Word) -> Vec<&str> {
    let mut lemmas: Vec<&str> = Vec::new();
    for reading in &word.readings {
        let class = reading.class();
        let content =
            reading.is(Class::Noun) || reading.is(Class::Verb) || reading.is(Class::Adjective);
        let lemma = reading.line.folded_lemma();
        if (content || class.starts_with("adv")) && !lemmas.contains(&lemma) {
            lemmas.push(lemma);
        }
    }
    lemmas.truncate(2);
    lemmas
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
            for lemma in anchors(&words[anchor]) {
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
                    let mut used: Vec<usize> = Vec::with_capacity(pattern.wanted.len());
                    for word in &pattern.wanted {
                        let free = there.iter().find(|(at, names)| {
                            !used.contains(at) && names.contains(&word.as_str())
                        });
                        match free {
                            Some(&(at, _)) => used.push(at),
                            None => break,
                        }
                    }
                    if used.len() != pattern.wanted.len() {
                        continue;
                    }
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
