//! Names of people and places: *Berlin*, *Lukas*, *Frau Klein*. A name is named as one and is never a
//! word to learn. Where a name is also a word, the sentence decides; where it cannot, both are named, and
//! the dictionary says which of them is more usual.
use crate::{
    analyses::{self, Class, Reading},
    choose::{COPULAS, holds_article},
    clauses::{Clause, finite_verb, text_of},
    lexicon::{Lexicon, Line, fold},
    read::Word,
};
use std::rc::Rc;

/// What follows is the name of a person.
const TITLES: [&str; 14] = [
    "herr",
    "herrn",
    "frau",
    "fräulein",
    "familie",
    "dr.",
    "doktor",
    "prof.",
    "professor",
    "tante",
    "onkel",
    "oma",
    "opa",
    "cousin",
];
/// Who has such an office is called by it: *Herr Richter*, *Frau Lehrer*.
const OFFICES: [&str; 19] = [
    "doktor",
    "professor",
    "direktor",
    "präsident",
    "minister",
    "kanzler",
    "richter",
    "lehrer",
    "kommissar",
    "inspektor",
    "general",
    "major",
    "hauptmann",
    "oberst",
    "graf",
    "pfarrer",
    "ober",
    "wirt",
    "nachbar",
];
/// What is counted comes after them: *53 Milliarden Mark*.
const AMOUNTS: [&str; 6] = [
    "million",
    "millionen",
    "milliarde",
    "milliarden",
    "billionen",
    "mio.",
];
/// Places stand after these without an article: *in Bern*.
const TO_PLACES: [&str; 4] = ["in", "nach", "aus", "bei"];

/// A name of several words, with its place.
pub struct Whole {
    pub line: Rc<Line>,
    pub place: (usize, usize),
}

fn has(line: &Line, code: &str) -> bool {
    line.codes().any(|own| own == code)
}

fn person(line: &Line) -> bool {
    line.mark() == Some("person")
}

/// Whether the dictionary says that this is the name of a person or a place, and not only a name.
pub fn known(line: &Rc<Line>) -> bool {
    line.mark() != Some("other")
}

/// The names that a word of the text can be. *Jonas* is a name before it is the genitive of *Jona*.
pub fn find(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Rc<Line>>, String> {
    if !text.starts_with(char::is_uppercase) {
        return Ok(Vec::new());
    }
    let known = lexicon.known(&fold(text))?;
    let same = known
        .names
        .iter()
        .filter(|line| analyses::same(text, &line.spelling).is_some());
    let mut same: Vec<Rc<Line>> = same.cloned().collect();
    if same.iter().any(|line| line.lemma() == line.spelling) {
        same.retain(|line| line.lemma() == line.spelling);
    }
    Ok(same)
}

/// The longest name that ends in the word `at`: *Schwarze Meer*, *Frankfurt am Main*. Its words stay
/// words, but none of them is a name of its own.
pub fn whole(
    words: &mut [Word],
    at: usize,
    lexicon: &Lexicon<'_>,
) -> Result<Option<Whole>, String> {
    if !words[at].token.text.starts_with(char::is_uppercase) {
        return Ok(None);
    }
    let all = lexicon.known(&words[at].folded)?;
    let start = |line: &Line| {
        let count = line.spelling.split(' ').count();
        let start = (at + 1).checked_sub(count).filter(|_| count > 1)?;
        let texts = words[start..=at].iter().map(|word| &*word.token.text);
        let together = words[start..at].iter().all(|word| word.goes_on);
        (together && line.spelling.split(' ').eq(texts)).then_some(start)
    };
    let found = all
        .names
        .iter()
        .filter_map(|line| Some((start(line)?, line.clone())));
    let Some((start, line)) = found.min_by_key(|(start, _)| *start) else {
        return Ok(None);
    };
    for word in &mut words[start..=at] {
        word.names.clear();
        word.hidden |= word.readings.is_empty();
    }
    let place = (words[start].token.start, words[at].token.end);
    Ok(Some(Whole { line, place }))
}

fn before(words: &[Word], at: usize) -> Option<&Word> {
    let before = &words[at.checked_sub(1)?];
    (before.goes_on && before.sentence == words[at].sentence).then_some(before)
}

/// *die*, *im*, *schöne*, *zwei*: a name hardly ever stands after them.
fn leads(word: &Word) -> bool {
    let ending = |r: &Reading| {
        r.class().starts_with("num")
            || r.is(Class::Adjective) && !r.line.codes().any(|code| code.ends_with('-'))
    };
    word.has(Class::Article)
        || holds_article(text_of(word))
        || !word.capital() && word.readings.iter().any(ending)
        || AMOUNTS.contains(&text_of(word))
}

/// What a title or a capital says before anything else is known. A name has no other reading then, so no
/// rule takes *Klein* in *Frau Klein* for an adjective.
pub fn introduced(words: &mut [Word]) {
    // Whether the word before is a first name.
    let mut first = false;
    for at in 0..words.len() {
        let was_first = std::mem::take(&mut first);
        let word = &words[at];
        if word.names.is_empty() {
            continue;
        }
        let before = before(words, at);
        let title = before.is_some_and(|word| TITLES.contains(&text_of(word)));
        // *Meine Frau*, *der Familie*: with an article it is often the noun and no title, and what follows is a word.
        let noun_title = title
            && at
                .checked_sub(1)
                .and_then(|title| self::before(words, title))
                .is_some_and(leads);
        let usual_name = word
            .names
            .iter()
            .any(|line| person(line) && has(line, "alone"));
        let title = title && (!noun_title || usual_name || !word.has(Class::Noun));
        let led = word.after_number || before.is_some_and(leads);
        let after_first = was_first && before.is_some();
        let upper = |r: &Reading| r.line.spelling.starts_with(char::is_uppercase);
        let word = &mut words[at];
        if title && word.names.iter().any(|line| person(line)) {
            word.names.retain(|line| person(line));
            word.titled = true;
            if !OFFICES.contains(&&*word.folded) {
                word.readings.retain(|r| noun_title && r.is(Class::Noun));
            }
        } else if after_first
            && word
                .names
                .iter()
                .any(|l| has(l, "family") && has(l, "alone"))
            || word.capital()
                && !led
                && !word.readings.iter().any(upper)
                && word.names.iter().any(|line| has(line, "starts"))
        {
            word.readings.clear();
        }
        first = word.readings.is_empty() && word.names.iter().any(|line| has(line, "first"));
    }
}

/// Settles which name a word is, and whether it is one at all.
pub fn choose(words: &mut [Word], clauses: &[Clause]) {
    for clause in clauses {
        if clause.words.iter().all(|&at| words[at].names.is_empty()) {
            continue;
        }
        let verb = finite_verb(words, clause);
        let is = |lemmas: &[&str]| {
            verb.is_some_and(|verb| {
                let mut readings = words[verb].readings.iter();
                readings.any(|r| lemmas.contains(&r.line.lemma()))
            })
        };
        let says_who = is(&["heißen"]);
        // *Rose hat mir …*: beside the verb of one person, a noun that is counted would need its article.
        let one_does = !is(&COPULAS)
            && verb.is_some_and(|verb| {
                let mut forms = words[verb].readings.iter().flat_map(|r| r.forms());
                forms.any(|f| f.finite && f.person == 4 && f.number == analyses::SING)
            });
        let verb = verb.and_then(|verb| clause.words.iter().position(|&at| at == verb));
        for (place, &at) in clause.words.iter().enumerate() {
            if !words[at].names.is_empty() {
                let near = verb.is_some_and(|verb| verb.abs_diff(place) == 1);
                let name = here(words, at, one_does && near, says_who);
                words[at].names = name.into_iter().collect();
            }
        }
    }
    for word in words {
        word.names.truncate(1);
    }
}

/// The name that the word `at` is. `one_does`: it stands where one person does something. `says_who`: the
/// clause says what someone is called.
fn here(words: &[Word], at: usize, one_does: bool, says_who: bool) -> Option<Rc<Line>> {
    let word = &words[at];
    let before = before(words, at);
    let text = before.map_or("", text_of);
    let to_place = TO_PLACES.contains(&text);
    let led = word.after_number || before.is_some_and(leads);
    let place = word.names.iter().find(|l| l.mark() == Some("place"));
    let first = word.names.iter().find(|l| has(l, "first"));
    let family = word.names.iter().find(|l| person(l));
    let other = word.names.first();
    let person = first.or(family);
    if word.readings.is_empty() || word.titled {
        let moving = to_place && text != "bei";
        let of_place = place.filter(|line| moving || has(line, "article") && led);
        // *Berlin* is a town before it is a surname, and *Clinton* a surname before it is a town.
        // The *Lena* is a river, and without an article *Lena* is a woman.
        let of_place =
            of_place.or(place.filter(|line| has(line, "known") && (led || !has(line, "article"))));
        let sure = if word.titled { person } else { of_place };
        return sure.or(person).or(place).or(other).cloned();
    }
    let small = [Class::Pronoun, Class::Article, Class::Preposition];
    if small.iter().any(|&class| word.has(class)) {
        return None;
    }
    let when = |line: Option<&Rc<Line>>, code: &str| line.filter(|l| has(l, code)).cloned();
    if led {
        return when(place, "article").filter(|line| has(line, "mostly"));
    }
    if !word.has(Class::Noun) {
        // *Kurz vor acht*, but *Frank kommt*.
        return when(first.or(place).or(other), "starts");
    }
    if to_place && let Some(place) = when(place, "there") {
        return Some(place);
    }
    if says_who && person.is_some() {
        return person.cloned();
    }
    when(first, "mostly")
        .or_else(|| when(first, "one").filter(|_| one_does))
        .or_else(|| when(place, "mostly"))
}
