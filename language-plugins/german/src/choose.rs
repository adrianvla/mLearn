//! The choice between the readings of a word, by rules on its neighbours. A reading is dropped only
//! for a reason in the sentence, or because it is far rarer than the first; what no rule decides
//! stays, the most usual first.
//!
//! [`choose`] is the one entry point, so that a small trained part can later stand in its place.
//! [`prepare`] comes before the text is divided into clauses and looks at single words only.
use crate::{
    analyses::{self, ACC, Class, DAT, Form, GEN, How, NOM, Reading, agree, keep},
    clauses::{COORDINATORS, Clause, can_command, finite_verb, subordinator, text_of},
    lexicon::{Lexicon, Line},
    links,
    read::{Extra, InPhrase, Word, places_of},
    verbs::MODALS,
};
use std::rc::Rc;

/// A reading this many times rarer than the most usual one is no real doubt.
const RARE: u32 = 100;
/// Verbs whose adjective says what something is.
pub const COPULAS: [&str; 4] = ["sein", "werden", "bleiben", "scheinen"];

/// Prepositions, folded, with the cases they take, and contractions with the article in them.
const PREPOSITIONS: [(&str, u8); 31] = [
    ("mit", DAT),
    ("von", DAT),
    ("zu", DAT),
    ("aus", DAT),
    ("bei", DAT),
    ("nach", DAT),
    ("seit", DAT),
    ("gegenüber", DAT),
    ("ausser", DAT),
    ("für", ACC),
    ("durch", ACC),
    ("gegen", ACC),
    ("ohne", ACC),
    ("um", ACC),
    ("bis", ACC),
    ("an", ACC | DAT),
    ("auf", ACC | DAT),
    ("hinter", ACC | DAT),
    ("in", ACC | DAT),
    ("neben", ACC | DAT),
    ("über", ACC | DAT),
    ("unter", ACC | DAT),
    ("vor", ACC | DAT),
    ("zwischen", ACC | DAT),
    ("wegen", GEN | DAT),
    ("während", GEN | DAT),
    ("trotz", GEN | DAT),
    ("statt", GEN),
    ("innerhalb", GEN),
    ("ausserhalb", GEN),
    ("laut", DAT | GEN),
];
const CONTRACTIONS: [(&str, u8, u8); 13] = [
    ("im", DAT, analyses::MASC | analyses::NEUT),
    ("am", DAT, analyses::MASC | analyses::NEUT),
    ("beim", DAT, analyses::MASC | analyses::NEUT),
    ("vom", DAT, analyses::MASC | analyses::NEUT),
    ("zum", DAT, analyses::MASC | analyses::NEUT),
    ("zur", DAT, analyses::FEM),
    ("ins", ACC, analyses::NEUT),
    ("ans", ACC, analyses::NEUT),
    ("aufs", ACC, analyses::NEUT),
    ("durchs", ACC, analyses::NEUT),
    ("fürs", ACC, analyses::NEUT),
    ("ums", ACC, analyses::NEUT),
    ("übers", ACC, analyses::NEUT),
];

/// The cases that a preposition takes.
pub fn preposition(word: &Word) -> Option<u8> {
    let text = text_of(word);
    let found = PREPOSITIONS.iter().find(|(p, _)| *p == text);
    found.map(|&(_, case)| case)
}

/// Whether this is a preposition with its article in it: *am*, *ins*.
pub fn holds_article(text: &str) -> bool {
    CONTRACTIONS
        .iter()
        .any(|(short, ..)| text.eq_ignore_ascii_case(short))
}

fn contraction(word: &Word) -> Option<Form> {
    let text = text_of(word);
    CONTRACTIONS
        .iter()
        .find(|(c, ..)| *c == text)
        .map(|&(_, case, gender)| Form {
            case,
            number: analyses::SING,
            gender,
            person: 4,
            ..Form::default()
        })
}

/// What single words and their capitals say, before the clauses are known.
pub fn prepare(words: &mut [Word]) {
    for at in 0..words.len() {
        let near = [at.checked_sub(1), Some(at + 1)];
        let loud = near
            .into_iter()
            .flatten()
            .filter_map(|near| words.get(near))
            .any(|word| word.shouted);
        capitals(&mut words[at], loud);
        let word = &mut words[at];
        // The first word can be a verb in a form that is rare elsewhere: *Halt das mal fest!* So can a noun made
        // of a verb: *Laufen ist gesund.*
        let starts = word.token.first;
        let done = starts && word.readings.iter().any(infinitive);
        rare(&mut word.readings, |r| {
            starts && r.finite() || done && r.is(Class::Noun)
        });
    }
    for at in 0..words.len() {
        // *meine Mutter*: before a noun, what can be an article is no verb.
        if words[at].has(Class::Article) && noun_after(words, at).is_some() {
            keep(&mut words[at].readings, |r| !r.is(Class::Verb));
        }
        // *Schöne Ferien!*, *Liebe Grüße*: an adjective with an ending goes with the noun after it.
        let ending = |r: &Reading| r.is(Class::Adjective) && !uninflected(r);
        let noun = |word: &Word| word.capital() && word.has(Class::Noun);
        if words[at].token.first
            && words[at].goes_on
            && words[at].readings.iter().any(ending)
            && words.get(at + 1).is_some_and(noun)
        {
            keep(&mut words[at].readings, |r| !r.is(Class::Verb));
        }
    }
}

/// In the middle of a sentence a capital marks a noun or a name, and a small letter marks no noun.
/// At a start, and in a text in capitals, it says nothing.
#[inline(never)]
fn capitals(word: &mut Word, loud: bool) {
    let shouted = word.shouted;
    let first_upper = |r: &Reading| r.line.spelling.starts_with(char::is_uppercase);
    if shouted {
        let abbreviation = |r: &Reading| analyses::shouted(&r.line.spelling);
        keep(&mut word.readings, |r| abbreviation(r) != loud);
    } else if word.capital() {
        // *Die Zeit*: in a title a capital can stand on a word that is hardly ever a noun.
        let upper = weight(&word.readings, first_upper);
        if upper.saturating_mul(RARE * 10) < weight(&word.readings, |_| true) && upper > 0 {
            return;
        }
        if !keep(&mut word.readings, first_upper) && !word.readings.iter().any(first_upper) {
            // A name is no verb: *Bill*. An infinitive can be used as a noun: *beim Umkleiden*.
            word.readings
                .retain(|r| !r.is(Class::Verb) || r.forms().iter().any(|form| form.infinitive));
        }
    } else if !word.token.free {
        keep(&mut word.readings, |r| !first_upper(r));
    }
    if word.token.text.starts_with(char::is_lowercase) {
        // *dich* is never the *Dich* of a letter.
        let polite =
            |r: &Reading| r.is(Class::Pronoun) && r.line.lemma().starts_with(char::is_uppercase);
        keep(&mut word.readings, |r| !polite(r));
    }
}

fn weight(readings: &[Reading], pass: impl Fn(&Reading) -> bool) -> u32 {
    let weights = readings.iter().filter(|r| pass(r)).map(|r| r.line.weight);
    weights.max().unwrap_or(0)
}

/// Whether `one` is a word that began as the comparative `other` and has a meaning of its own: *später* is *plus
/// tard* and no form of *tard* to a learner. *lauter Leute* has nothing to do with *laut*.
fn own_adverb(one: &Reading, other: &Reading) -> bool {
    one.class() == "adverb"
        && one.line.lemma() == other.line.spelling
        && one.line.lemma() != "lauter"
        && other.is(Class::Adjective)
        && other.line.codes().any(|code| code == "cmp-")
}

/// Drops what is far rarer than the first. Two words of one spelling and class are kept: *die Bank*.
/// So is the pronoun beside its article: what follows decides between them, not how usual they are.
fn rare(readings: &mut Vec<Reading>, spare: impl Fn(&Reading) -> bool) {
    let Some(first) = readings.first().cloned() else {
        return;
    };
    let least = weight(readings, |_| true) / RARE;
    let leads = |r: &Reading| r.is(Class::Article) || r.is(Class::Pronoun);
    let twin = |r: &Reading| {
        r.line.lemma() == first.line.lemma()
            && (r.class() == first.class() || leads(r) && leads(&first))
            || own_adverb(r, &first)
    };
    keep(readings, |r| r.line.weight >= least || twin(r) || spare(r));
}

/// Whether one of `all`, which can stand here, is far more usual than this word of the same spelling and class. What a
/// rule has put first stays: *Rasen ist gefährlich*.
fn rare_twin(one: &Line, all: &[Rc<Line>]) -> bool {
    all.first().is_some_and(|first| first.id != one.id)
        && all.iter().any(|other| {
            other.lemma() == one.lemma()
                && other.class() == one.class()
                && other.weight / RARE > one.weight
        })
}

/// Drops a word that is far rarer than another of the same spelling and class, once every rule has
/// spoken: nothing in *jeden Tag* asks for the *Tag* with the plural *Tags*.
pub fn rare_twins(words: &mut [Word]) {
    for word in words {
        let parts = word.parts.iter_mut().map(|part| &mut part.readings);
        for readings in std::iter::once(&mut word.readings).chain(parts) {
            let all: Vec<_> = readings.iter().map(|r| r.line.clone()).collect();
            readings.retain(|r| {
                r.is(Class::Article) || r.is(Class::Pronoun) || !rare_twin(&r.line, &all)
            });
        }
    }
}

/// The noun that an article at `at` leads to, with at most three describing words between.
fn noun_after(words: &[Word], at: usize) -> Option<usize> {
    let mut next = at;
    for _ in 0..4 {
        if !words[next].goes_on {
            return None;
        }
        next += 1;
        let word = words.get(next)?;
        if word.head().iter().any(|r| r.is(Class::Noun)) {
            return Some(next);
        }
        if !describes(word) {
            return None;
        }
    }
    None
}

/// A noun with its article, as far as the sentence says.
struct Phrase {
    article: Option<usize>,
    noun: usize,
    case: u8,
    number: u8,
    /// It stands after a preposition, so it is no subject.
    governed: bool,
}

/// The phrase of the noun `at`. The phrases of a clause are in the order of its words.
fn phrase_of(phrases: &[Phrase], at: usize) -> Option<&Phrase> {
    let found = phrases.binary_search_by_key(&at, |phrase| phrase.noun);
    found.ok().map(|found| &phrases[found])
}

pub fn choose(
    words: &mut [Word],
    clauses: &[Clause],
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Extra>, String> {
    let mut extras = Vec::new();
    let mut phrases = Vec::new();
    for clause in clauses {
        without_a_verb(words, clause);
        written_together(words, clause);
        // *Komm, bitte!*: alone it is no command of *bitten*.
        if let [only] = clause.words[..]
            && text_of(&words[only]) == "bitte"
        {
            keep(&mut words[only].readings, |r| !r.is(Class::Verb));
        }
        let verb = finite_verb(words, clause);
        one_finite_verb(words, clause, verb);
        for &at in clause.words.iter().skip(1).filter(|&&at| Some(at) != verb) {
            rare(&mut words[at].readings, |_| false);
        }
        let made = infinitive_at_start(words, clause, verb);
        if let Some(&first) = clause
            .words
            .first()
            .filter(|&&at| !made && Some(at) != verb)
        {
            rare(&mut words[first].readings, |_| false);
        }
        small_words(words, clause);
        let command =
            clause.words.len() == 1 && clause.exclaimed && can_command(&words[clause.words[0]]);
        noun_at_start(words, clause, verb);
        phrases.push(noun_phrases(words, clause, &mut extras)?);
        one_class(words, clause, verb);
        // *Halt!*, *Lauf!*: alone it is a command, though it may be a noun.
        if command {
            words[clause.words[0]]
                .readings
                .sort_by_key(|r| !r.is(Class::Verb));
        }
        rather(words, clause, lexicon)?;
        no_more(words, clause);
    }
    for (clause, phrases) in clauses.iter().zip(&phrases) {
        relative_or_pointing(words, clause);
        subject(words, clause, phrases);
        extras.extend(dropped_subject(words, clause, phrases, lexicon)?);
    }
    Ok(extras)
}

/// Where somebody is, said in one word.
const PLACES: [&str; 6] = ["da", "hier", "dort", "weg", "zurück", "wieder"];
/// What signs say with a participle that is also a present: *Parken erlaubt*.
const ALLOWING: [&str; 3] = ["erlauben", "gestatten", "untersagen"];

/// *Betreten verboten!*, *Parken nicht erlaubt!*: what is done, as a noun, and a participle that says something
/// about it. Nobody does anything here, so the first word is no verb.
fn without_a_verb(words: &mut [Word], clause: &Clause) {
    let [first, .., last] = clause.words[..] else {
        return;
    };
    let done = |r: &Reading| r.is(Class::Verb) && r.forms().iter().any(|f| f.participle);
    let helps = |r: &Reading| {
        let lemma = r.line.lemma();
        lemma == "haben" || COPULAS.contains(&lemma) || MODALS.contains(&lemma)
    };
    let somebody = |&at: &usize| {
        let mut forms = words[at].readings.iter().filter(|r| r.is(Class::Pronoun));
        forms.any(|r| r.forms().iter().any(|f| f.case == NOM))
    };
    // *verboten* is also a form of *wir verboten*.
    let only_tells = |&at: &usize| {
        let mut readings = words[at].readings.iter();
        words[at].readings.iter().any(Reading::finite) && !readings.any(done)
    };
    // *Eintritt verboten!*: one thing, and *verboten* tells only of several.
    let one_thing = |word: &Word, last: &Word| {
        let mut nouns = word.readings.iter().filter(|r| r.is(Class::Noun));
        let mut forms = last.readings.iter().flat_map(|r| r.forms());
        nouns.all(|r| r.forms().iter().all(|f| f.number == analyses::SING))
            && !forms.any(|f| f.infinitive || f.finite && f.number & analyses::SING != 0)
    };
    let start = &words[first];
    let done_here = start.readings.iter().any(infinitive);
    if start.token.free
        && start.token.text.starts_with(char::is_uppercase)
        && start.has(Class::Noun)
        && (done_here || one_thing(start, &words[last]))
        && !start.readings.iter().any(helps)
        && !words[last].capital()
        && words[last].readings.iter().any(done)
        && !clause.question
        && !clause.sub
        && !clause.words[1..].iter().any(somebody)
        && !clause.words[1..].iter().any(only_tells)
    {
        if done_here {
            // *Parken* is also a form of *der Park*, which cannot stand here.
            keep(&mut words[first].readings, |r| {
                r.is(Class::Noun) && r.line.codes().any(|code| code == "ns")
            });
            only_form(&mut words[first], Class::Noun, "ns");
        }
        // *Keuchen ertönt*: what is spelled like the present is a participle only where something is allowed or not.
        let present = |r: &Reading| {
            r.forms()
                .iter()
                .any(|f| f.finite && f.number & analyses::SING != 0)
        };
        let mut told = words[last].readings.iter().filter(|r| r.is(Class::Verb));
        if told.all(|r| !present(r) || ALLOWING.contains(&r.line.lemma())) {
            only_form(&mut words[last], Class::Verb, "pp");
        }
    }
}

/// Leaves one form to the readings of this class that have it.
fn only_form(word: &mut Word, class: Class, code: &str) {
    for reading in word.readings.iter_mut().filter(|r| r.is(class)) {
        let line = &reading.line;
        if line.codes().any(|own| own == code) {
            let one = Line::new(&line.id, &line.spelling, code.into(), line.weight);
            reading.line = one.into();
        }
    }
}

/// *am liebsten* belongs to *gern*, the one adverb whose superlative has another stem.
fn rather(words: &mut [Word], clause: &Clause, lexicon: &Lexicon<'_>) -> Result<(), String> {
    for pair in clause.words.windows(2) {
        let (am, most) = (pair[0], pair[1]);
        if text_of(&words[most]) != "liebsten" || text_of(&words[am]) != "am" {
            continue;
        }
        let known = lexicon.lines("gern")?;
        let Some(gern) = known.iter().find(|line| line.class() == "adverb") else {
            continue;
        };
        let text = words[most].token.text.clone();
        let line = Line::new(&gern.id, &text, "sup-".into(), gern.weight);
        words[most].readings = vec![Reading {
            line: line.into(),
            how: How::Exact,
        }];
    }
    Ok(())
}

/// *Wir haben keine Milch mehr*: the two words say one thing together, and each of them says so.
fn no_more(words: &mut [Word], clause: &Clause) {
    for (place, &at) in clause.words.iter().enumerate() {
        if text_of(&words[at]) != "mehr" {
            continue;
        }
        // *nicht mehr als drei*, *nicht mehr Geld*
        let compares = next_in(words, clause, place)
            .is_some_and(|next| words[next].capital() || text_of(&words[next]) == "als");
        let negation = |&&at: &&usize| {
            let mut readings = words[at].readings.iter();
            matches!(text_of(&words[at]), "nicht" | "nichts" | "nie" | "niemand")
                || readings.any(|r| r.line.lemma() == "kein")
        };
        let negation = clause.words[..place].iter().rev().find(negation);
        let Some(&no) = negation.filter(|_| !compares) else {
            continue;
        };
        let no_text = text_of(&words[no]);
        let no_text = if no_text.starts_with("kein") {
            "kein"
        } else {
            no_text
        };
        let said = format!("{no_text} … mehr");
        words[no].said = Some(said.clone());
        words[at].said = Some(said);
    }
}

/// A clause has one finite verb: that word is a verb, and no other word is only a finite one.
fn one_finite_verb(words: &mut [Word], clause: &Clause, verb: Option<usize>) {
    let Some(verb) = verb else {
        return;
    };
    // *Stand: 2008*: a noun alone is no clause; a command is: *Ruf an!*
    if clause.words.len() == 1 && !clause.exclaimed && words[verb].has(Class::Noun) {
        keep(&mut words[verb].readings, |r| r.is(Class::Noun));
        return;
    }
    for &at in &clause.words {
        let finite = |r: &Reading| r.is(Class::Verb) && r.finite();
        if at == verb {
            keep(&mut words[at].readings, finite);
            // *Wir umgehen das Problem*: before the end, a separable verb has its prefix elsewhere.
            if !clause.sub && clause.words.last() != Some(&at) {
                let whole = |r: &Reading| r.forms().iter().any(|f| f.finite && !f.together);
                keep(&mut words[at].readings, whole);
            }
        } else {
            let only = |r: &Reading| finite(r) && r.forms().iter().all(|f| f.finite);
            let word = &mut words[at];
            let name = word.token.free && word.token.text.starts_with(char::is_uppercase);
            if name && word.readings.iter().all(only) && clause.words.first() == Some(&at) {
                word.readings.clear();
            }
            keep(&mut word.readings, |r| !only(r));
        }
    }
}

/// The word after `at` in the clause, with nothing between them.
fn next_in(words: &[Word], clause: &Clause, place: usize) -> Option<usize> {
    let next = clause.words.get(place + 1).copied();
    next.filter(|_| words[clause.words[place]].goes_on)
}

fn uninflected(reading: &Reading) -> bool {
    reading.is(Class::Other)
        || reading.is(Class::Adjective)
            && reading.line.codes().any(|code: &str| code.ends_with('-'))
}

/// Whether the word at `place` has something after it that a preposition can govern.
pub fn governs(words: &[Word], clause: &Clause, place: usize) -> bool {
    let word = &words[clause.words[place]];
    let Some(next) = next_in(words, clause, place) else {
        return word.number_next;
    };
    let next = &words[next];
    word.number_next
        || next.readings.is_empty()
        || contraction(next).is_none()
            && !next.has(Class::Preposition)
            && !COORDINATORS.contains(&text_of(next))
            && !matches!(text_of(next), "als" | "wie")
            && (next.capital() || !next.readings.iter().all(|r| r.is(Class::Verb)))
}

/// Prepositions and conjunctions, by their place and what follows them.
fn small_words(words: &mut [Word], clause: &Clause) {
    for (place, &at) in clause.words.iter().enumerate() {
        // Every rule here only narrows the readings, so one alone stays as it is.
        if words[at].readings.len() < 2 {
            continue;
        }
        small_word(words, clause, place);
    }
}

#[inline(never)]
fn small_word(words: &mut [Word], clause: &Clause, place: usize) {
    let at = clause.words[place];
    let text = text_of(&words[at]);
    let is_zu = text == "zu";
    let conjunction = |r: &Reading| r.class() == "conjunction";
    if subordinator(text) && words[at].readings.iter().any(conjunction) {
        let opens = clause.sub && place == 0;
        keep(&mut words[at].readings, |r| conjunction(r) == opens);
    } else if matches!(text, "um" | "ohne" | "statt" | "anstatt") {
        let opens = clause.sub && place == 0 && zu_later(words, clause);
        keep(&mut words[at].readings, |r| conjunction(r) == opens);
    } else if COORDINATORS.contains(&text) && place > 0 && matches!(text, "aber" | "denn" | "doch")
    {
        keep(&mut words[at].readings, |r| !conjunction(r));
    } else if COORDINATORS.contains(&text) {
        keep(&mut words[at].readings, conjunction);
    }
    if !words[at].has(Class::Preposition) {
        return;
    }
    let next = next_in(words, clause, place).map(|next| &words[next]);
    // *zu groß*, *zu viel*: not a preposition before a word that stands alone.
    let degree = is_zu
        && next.is_some_and(|next| {
            next.readings.iter().any(uninflected)
                && !next.has(Class::Noun)
                && next_in(words, clause, place + 1)
                    .is_none_or(|after| !words[after].has(Class::Noun))
        });
    // *meiner Meinung nach*
    let after_noun = next.is_none()
        && !words[at].number_next
        && place > 0
        && words[clause.words[place - 1]].has(Class::Noun);
    let governs = !degree && (governs(words, clause, place) || after_noun);
    keep(&mut words[at].readings, |r| {
        r.is(Class::Preposition) == governs
    });
}

fn zu_later(words: &[Word], clause: &Clause) -> bool {
    clause
        .words
        .iter()
        .any(|&at| text_of(&words[at]) == "zu" || words[at].zu())
}

fn infinitive(reading: &Reading) -> bool {
    reading.forms().iter().any(|f| f.infinitive && !f.zu)
}

/// *Reden hilft*, *Wissen kann man nicht kaufen*: right before the finite verb stands one part of the clause, and an
/// infinitive that is one is a noun. Only a modal verb can have its own infinitive there: *Schwimmen kann ich*.
/// Says whether the first word is one.
fn infinitive_at_start(words: &mut [Word], clause: &Clause, verb: Option<usize>) -> bool {
    let (Some(verb), Some(&first)) = (verb, clause.words.first()) else {
        return false;
    };
    let word = &words[first];
    if !word.token.free
        || !word.has(Class::Noun)
        || !word.readings.iter().any(infinitive)
        || next_in(words, clause, 0) != Some(verb)
    {
        return false;
    }
    let mut lemmas = words[verb].readings.iter().map(|r| r.line.lemma());
    let takes_one = lemmas.any(|lemma| MODALS.contains(&lemma) || lemma == "werden");
    let other = clause.words[2..].iter().any(|&at| {
        let word = &words[at];
        !word.capital() && word.readings.iter().any(infinitive)
    });
    if takes_one && !other {
        return false;
    }
    // *Reden hilft*: where nobody else can do it, the noun does and has the number of the verb. In *Fragen stellt
    // sie* and *Fliegen macht ihr Angst* it may, and in *Fragen hat er* it does not.
    let forms = verb_forms(&words[verb]);
    let (mut may, mut must) = (false, false);
    for &at in &clause.words[2..] {
        let own = words[at].readings.iter().filter(|r| r.is(Class::Pronoun));
        let own: Vec<&Form> = own.flat_map(|r| r.forms()).collect();
        let does = own
            .iter()
            .any(|f| f.case != analyses::ANY_CASE && fits_verb(f, &forms));
        may |= does || !words[at].names.is_empty();
        must |= does && own.iter().all(|f| f.case == NOM);
    }
    let fits = |r: &Reading| r.forms().iter().any(|f| fits_verb(f, &forms));
    let word = &mut words[first];
    word.readings.retain(|r| r.is(Class::Noun));
    if !may {
        keep(&mut word.readings, fits);
    }
    // *Packen dauert lange*: what is done comes before another noun of this spelling, *der Packen*.
    let own = |r: &Reading| analyses::same(&word.token.text, r.line.lemma()).is_some();
    let done = |r: &Reading| own(r) && r.line.mark() == Some("das");
    if !must && word.readings.iter().any(|r| done(r) && fits(r))
        || word.readings.first().is_some_and(own)
    {
        word.readings.sort_by_key(|r| !done(r));
    }
    true
}

/// *Morgen kommt sie*, *Spiele sind toll*: at the start a capital marks no noun. It is one only as the
/// subject of the verb after it, or where nothing else is usual.
fn noun_at_start(words: &mut [Word], clause: &Clause, verb: Option<usize>) {
    let forms = verb
        .map(|verb| verb_forms(&words[verb]))
        .unwrap_or_default();
    for (place, &at) in clause.words.iter().enumerate() {
        let word = &words[at];
        let noun = |r: &Reading| r.is(Class::Noun);
        let led = place > 0 && {
            let before = &words[clause.words[place - 1]];
            before.has(Class::Article)
                || before.has(Class::Preposition)
                || contraction(before).is_some()
        };
        if !word.token.free || led || !word.has(Class::Noun) {
            continue;
        }
        // *Bitte steig aus!*, *Bitte!*: said to somebody. The noun would have its article, or say what something is.
        let next = next_in(words, clause, place);
        let is = next.is_some_and(|next| {
            let mut readings = words[next].readings.iter();
            Some(next) == verb && readings.any(|r| COPULAS.contains(&r.line.lemma()))
        });
        let article = |r: &Reading| r.forms().iter().any(|f| f.number == analyses::SING);
        if word.readings.iter().any(|r| r.class() == "particle")
            && word.readings.iter().filter(|r| noun(r)).all(article)
            && (Some(at) != verb || clause.words.len() == 1)
            && !is
        {
            keep(&mut words[at].readings, |r| !noun(r));
            continue;
        }
        if Some(at) == verb || clause.words.len() == 1 {
            continue;
        }
        let subject = |at: usize| {
            words[at].head().iter().any(|r| {
                (r.is(Class::Pronoun) || r.is(Class::Noun))
                    && r.forms().iter().any(|f| fits_verb(f, &forms))
            })
        };
        let other = clause
            .words
            .iter()
            .any(|&o| o != at && Some(o) != verb && subject(o));
        let before_verb = verb.is_some() && clause.words.get(place + 1).copied() == verb;
        let pronoun = word.has(Class::Pronoun) || word.has(Class::Article);
        if before_verb && !other && !pronoun && subject(at) {
            keep(&mut words[at].readings, noun);
        } else if weight(&word.readings, |r| !noun(r)).saturating_mul(10)
            >= weight(&word.readings, noun)
        {
            keep(&mut words[at].readings, |r| !noun(r));
        }
    }
}

/// One word in several classes, such as *gut* as adjective, adverb and exclamation, is one word:
/// its place says which class it has here.
fn one_class(words: &mut [Word], clause: &Clause, verb: Option<usize>) {
    let copula = verb.is_some_and(|verb| {
        let mut readings = words[verb].readings.iter();
        words[verb].places.len() == 1 && readings.any(|r| COPULAS.contains(&r.line.lemma()))
    });
    for (place, &at) in clause.words.iter().enumerate() {
        if words[at].readings.len() < 2 {
            continue;
        }
        class_here(words, clause, place, copula);
    }
}

/// *Ich bin gleich da* says when, *Das ist mir gleich* says how. In *Wir sind gleich alt* and *Wir sind gleich fertig* only
/// the content tells, so both are named.
fn at_once(words: &mut [Word], clause: &Clause, place: usize) -> bool {
    let word = &words[clause.words[place]];
    let says = |class: &str| word.readings.iter().any(|r| r.class() == class);
    if text_of(word) != "gleich" || !says("adverb") || !says("adjective") {
        return false;
    }
    let Some(next) = next_in(words, clause, place) else {
        return false;
    };
    let next = &words[next];
    let when = place == 0 || next.has(Class::Preposition) || PLACES.contains(&text_of(next));
    let readings = &mut words[clause.words[place]].readings;
    readings.retain(|r| r.class() == "adverb" || !when && r.is(Class::Adjective));
    readings.sort_by_key(|r| r.class() != "adverb");
    true
}

#[inline(never)]
fn class_here(words: &mut [Word], clause: &Clause, place: usize, copula: bool) {
    if copula && at_once(words, clause, place) {
        return;
    }
    let at = clause.words[place];
    let next = next_in(words, clause, place);
    let describes_next = next.is_some_and(|next| {
        let next = &words[next];
        next.has(Class::Adjective)
            || next
                .readings
                .iter()
                .any(|r| r.forms().iter().any(|f| f.participle))
    });
    let led = noun_after(words, at).is_some();
    let named = next.is_some_and(|next| words[next].capital());
    let readings = &words[at].readings;
    let base = readings.iter().find(|r| {
        let mut others = readings.iter();
        others.any(|own| own_adverb(own, r))
    });
    if let Some(base) = base.cloned() {
        // *ein später Zug*, *zu später Stunde*, but *Ich trinke lieber Tee*.
        let before = place.checked_sub(1).map(|b| &words[clause.words[b]]);
        let describes = led
            && before.is_some_and(|word| {
                [Class::Article, Class::Preposition, Class::Adjective]
                    .iter()
                    .any(|&class| word.has(class))
            });
        // *Früher war alles besser*: before the verb it says when.
        let opens =
            place == 0 && next.is_some_and(|next| words[next].readings.iter().any(Reading::finite));
        let readings = &mut words[at].readings;
        if !describes && (!copula || opens) && !(place == 0 && named) {
            keep(readings, |r| own_adverb(r, &base));
        } else {
            let least = base.line.weight / RARE;
            keep(readings, |r| {
                !own_adverb(r, &base) || !describes && r.line.weight >= least
            });
        }
    }
    let alone = clause.words.len() == 1;
    let rank = |r: &Reading| {
        let class = r.class();
        let fits = match class {
            "adjective" => copula && !describes_next,
            "interjection" => alone,
            _ => !copula || describes_next,
        };
        let last = class == "interjection" && !alone;
        (
            !last,
            r.is(Class::Adjective) && fits,
            r.is(Class::Other) && fits,
            r.line.weight,
        )
    };
    let readings = &mut words[at].readings;
    let mut best: Vec<(String, String)> = Vec::new();
    for reading in readings.iter().filter(|r| uninflected(r)) {
        let lemma = reading.line.lemma();
        if best.iter().any(|(known, _)| known == lemma) {
            continue;
        }
        let same = readings
            .iter()
            .filter(|r| uninflected(r) && r.line.lemma() == lemma);
        if let Some(first) = same.rev().max_by_key(|r| rank(r)) {
            best.push((lemma.into(), first.class().into()));
        }
    }
    // *lange warten*, *Tee ist mir lieber*: with an ending an adjective stands before its noun. *lauter sprechen* has
    // none, and no adverb of its own.
    let readings = &mut words[at].readings;
    let adverbs: Vec<Reading> = readings
        .iter()
        .filter(|r| r.class() == "adverb")
        .cloned()
        .collect();
    // *Lieber Paul*: a name takes the place of the noun.
    if !adverbs.is_empty() && !led && !(place == 0 && named) {
        keep(readings, |r| {
            let compares = !adverbs.iter().any(|own| own_adverb(own, r));
            let stands = |code: &str| code == "pos-" || code == "cmp-" && compares;
            !r.is(Class::Adjective) || r.line.codes().any(stands)
        });
    }
    // *einige* and *alle* are listed as number, article and pronoun.
    let stands: Vec<String> = readings
        .iter()
        .filter(|r| r.is(Class::Article) || r.is(Class::Pronoun))
        .map(|r| r.line.lemma().to_owned())
        .collect();
    keep(readings, |r| {
        let lemma = r.line.lemma();
        if stands.iter().any(|stands| stands == lemma) {
            return r.is(Class::Article) || r.is(Class::Pronoun);
        }
        !uninflected(r)
            || best
                .iter()
                .any(|(l, class)| l == lemma && class == r.class())
    });
}

/// *umfährt* of *um·fahren* is written together only at the end of a subordinate clause.
fn written_together(words: &mut [Word], clause: &Clause) {
    if clause.sub {
        return;
    }
    for &at in &clause.words {
        keep(&mut words[at].readings, |reading| {
            reading.forms().is_empty() || reading.forms().iter().any(|form| !form.together)
        });
    }
}

/// These stand for a noun and never before one.
const PERSONAL: [&str; 12] = [
    "ich", "du", "er", "sie", "es", "wir", "ihr", "Sie", "man", "wer", "was", "sich",
];

fn can_lead(reading: &Reading) -> bool {
    (reading.is(Class::Article)
        || reading.is(Class::Pronoun) && !PERSONAL.contains(&reading.line.lemma()))
        && reading
            .forms()
            .iter()
            .any(|form| form.case != analyses::ANY_CASE)
}

/// A word that can stand between an article and its noun.
fn describes(word: &Word) -> bool {
    let describing = |r: &Reading| {
        let class = r.class();
        r.is(Class::Adjective)
            || class.starts_with("num")
            || class.starts_with("adv")
            // *die beiden Bilder*
            || r.line.lemma() == "beide"
    };
    !word.capital()
        && word.readings.iter().any(describing)
        && !word.has(Class::Preposition)
        && !word.has(Class::Noun)
}

fn case_name(case: u8) -> Option<&'static str> {
    match case {
        NOM => Some("nominative"),
        GEN => Some("genitive"),
        DAT => Some("dative"),
        ACC => Some("accusative"),
        _ => None,
    }
}

/// Article and noun agree in case, number and gender; a preposition before them sets the case.
fn noun_phrases(
    words: &mut [Word],
    clause: &Clause,
    extras: &mut Vec<Extra>,
) -> Result<Vec<Phrase>, String> {
    let mut phrases = Vec::new();
    let mut leading = Vec::new();
    for (place, &noun) in clause.words.iter().enumerate() {
        if !words[noun]
            .head()
            .iter()
            .any(|reading| reading.is(Class::Noun))
        {
            continue;
        }
        measure_first(words, clause, place);
        noun_phrase(words, clause, place, &mut phrases, &mut leading, extras)?;
    }
    // An article with no noun after it is a pronoun, where the dictionary has one. A word with a
    // capital that no dictionary knows is a noun too: *der Blorbax*.
    for (place, &at) in clause.words.iter().enumerate() {
        let before_noun = next_in(words, clause, place).is_some_and(|next| {
            let next = &words[next];
            next.capital() && next.head().is_empty()
                || matches!(text_of(&words[at]), "das" | "die")
                    && (next.capital() && next.has(Class::Noun) || text_of(next) == "beiden")
                    && !stands_alone(words, clause, place)
        });
        if before_noun && leading.binary_search(&at).is_err() && words[at].has(Class::Article) {
            keep(&mut words[at].readings, |r| r.is(Class::Article));
        } else if leading.binary_search(&at).is_err() && words[at].has(Class::Pronoun) {
            keep(&mut words[at].readings, |reading| {
                !reading.is(Class::Article)
            });
        }
    }
    Ok(phrases)
}

/// *das Geld, das Männer verdienen*, *Sind das Äpfel?*: here *das* can stand right before a noun and is no article.
/// Elsewhere it is one, also if the dictionary knows only another gender: *das Tram*.
fn stands_alone(words: &[Word], clause: &Clause, place: usize) -> bool {
    let is = |&at: &usize| {
        let mut readings = words[at].readings.iter();
        readings.any(|r| COPULAS.contains(&r.line.lemma()))
    };
    clause.sub && place == 0 || clause.words[..place].last().is_some_and(is)
}

/// *fünf Franken*: after a number, what is counted by its basic form comes before the plural of another word.
fn measure_first(words: &mut [Word], clause: &Clause, place: usize) {
    let noun = clause.words[place];
    let number = |&at: &usize| {
        let word = &words[at];
        word.goes_on && word.readings.first().is_some_and(Reading::counts)
    };
    if words[noun].after_number || clause.words[..place].last().is_some_and(number) {
        let unit = |r: &Reading| {
            r.is(Class::Noun)
                && r.line.lemma() == r.line.spelling
                && r.line.codes().any(|code| code == "np")
        };
        words[noun].readings.sort_by_key(|r| !unit(r));
    }
}

/// *ein König, der drei Töchter hatte*: the *der* before a number is who has them, not their article.
fn relative_before_number(words: &[Word], clause: &Clause, at: usize) -> bool {
    let numeral = |&next: &usize| {
        let mut readings = words[next].readings.iter();
        readings.any(|r| r.class().starts_with("num"))
    };
    let relative = |r: &Reading| r.is(Class::Pronoun) && r.line.mark() == Some("rel");
    let ends_in_verb = clause.words.last().is_some_and(|&last| {
        let mut readings = words[last].readings.iter();
        readings.any(|r| r.is(Class::Verb) && r.finite())
    });
    clause.sub
        && clause.words[0] == at
        && words[at].readings.iter().any(relative)
        && (words[at].number_next || clause.words.get(1).is_some_and(numeral))
        && ends_in_verb
        && !zu_later(words, clause)
}

/// The noun at `place` of the clause with the article or preposition before it.
#[inline(never)]
fn noun_phrase(
    words: &mut [Word],
    clause: &Clause,
    place: usize,
    phrases: &mut Vec<Phrase>,
    leading: &mut Vec<usize>,
    extras: &mut Vec<Extra>,
) -> Result<(), String> {
    let noun = clause.words[place];
    let mut before = place;
    while before > 0 && place - before < 3 && describes(&words[clause.words[before - 1]]) {
        // *ein* is also listed as an adverb and a number: it describes only after another article, *das eine Brot*.
        let article = |at: usize| words[clause.words[at]].has(Class::Article);
        if article(before - 1) && !(before > 1 && article(before - 2)) {
            break;
        }
        before -= 1;
    }
    let candidate = before.checked_sub(1).map(|at| clause.words[at]);
    // A comma or a full stop between them divides article and noun.
    let candidate = candidate
        .filter(|&at| !relative_before_number(words, clause, at))
        .filter(|_| (before..=place).all(|p| p == 0 || words[clause.words[p - 1]].goes_on));
    let shrunk = candidate.and_then(|at| contraction(&words[at]).map(|form| (at, form)));
    let article =
        candidate.filter(|&at| shrunk.is_none() && words[at].readings.iter().any(can_lead));
    let singular_noun = words[noun]
        .readings
        .iter()
        .filter(|r| r.is(Class::Noun))
        .all(|r| r.forms().iter().all(|f| f.number == analyses::SING));
    if article.is_none() && shrunk.is_none() && singular_noun && words[noun].has(Class::Pronoun) {
        // A singular noun needs an article; a pronoun of the same spelling does not: *Sie kommt.*
        keep(&mut words[noun].readings, |reading| {
            !reading.is(Class::Noun)
        });
        return Ok(());
    }
    let allowed = match (article, shrunk) {
        (Some(_), _) => before
            .checked_sub(2)
            .and_then(|at| preposition(&words[clause.words[at]])),
        (None, Some((_, form))) => Some(form.case),
        (None, None) => candidate.and_then(|at| preposition(&words[at])),
    }
    .unwrap_or(analyses::ANY_CASE);
    let lead_forms: Vec<Vec<Form>> = match (article, shrunk) {
        (Some(article), _) => words[article]
            .readings
            .iter()
            .map(|reading| {
                if can_lead(reading) {
                    reading.forms().to_vec()
                } else {
                    Vec::new()
                }
            })
            .collect(),
        (None, Some((_, form))) => vec![vec![form]],
        (None, None) => Vec::new(),
    };
    let head = words[noun].head().to_vec();
    let stands = |r: &&Reading| {
        let mut forms = r.forms().iter().filter(|form| form.case & allowed != 0);
        r.is(Class::Noun)
            && forms.any(|form| {
                lead_forms.is_empty() || lead_forms.iter().flatten().any(|lead| agree(lead, form))
            })
    };
    let standing: Vec<Rc<Line>> = head.iter().filter(stands).map(|r| r.line.clone()).collect();
    let mut case = 0;
    let mut number = 0;
    let mut cells = 0;
    let mut fits = vec![false; head.len()];
    let mut leads = vec![false; lead_forms.len()];
    for (n, reading) in head.iter().enumerate() {
        // *Der Bus* is no dative of a *die Bus* that hardly anybody says.
        if !reading.is(Class::Noun) || rare_twin(&reading.line, &standing) {
            continue;
        }
        for noun_form in reading.forms() {
            if noun_form.case & allowed == 0 {
                continue;
            }
            if lead_forms.is_empty() {
                fits[n] = true;
                case |= noun_form.case & allowed;
                number |= noun_form.number;
                cells |= analyses::cells(noun_form.case & allowed, noun_form.number);
            }
            for (l, forms) in lead_forms.iter().enumerate() {
                for lead in forms.iter().filter(|lead| agree(lead, noun_form)) {
                    fits[n] = true;
                    leads[l] = true;
                    let both = (
                        lead.case & noun_form.case & allowed,
                        lead.number & noun_form.number,
                    );
                    case |= both.0;
                    number |= both.1;
                    cells |= analyses::cells(both.0, both.1);
                }
            }
        }
    }
    if !fits.iter().any(|fit| *fit) {
        return Ok(());
    }
    // Before a noun that agrees, a word that can be an article is one.
    if let Some(article) = article {
        let readings = &words[article].readings;
        let as_article = |(reading, lead): (&Reading, &bool)| *lead && reading.is(Class::Article);
        if readings.iter().zip(&leads).any(as_article) {
            for (lead, reading) in leads.iter_mut().zip(readings) {
                *lead &= reading.is(Class::Article);
            }
        }
    }
    let compound = words[noun].readings.is_empty();
    let target = if compound {
        words[noun].parts.last_mut().map(|part| &mut part.readings)
    } else {
        Some(&mut words[noun].readings)
    };
    if let Some(target) = target {
        // Only an article makes the word a noun for sure.
        let mut at = 0;
        target.retain(|reading| {
            at += 1;
            fits[at - 1] || article.is_none() && !reading.is(Class::Noun)
        });
    }
    if article.is_some() || shrunk.is_some() {
        for &between in &clause.words[before..place] {
            keep(&mut words[between].readings, |r| {
                !r.is(Class::Verb)
                    && !(r.is(Class::Adjective)
                        && uninflected(r)
                        && r.line.codes().count() == 1
                        && r.line.spelling.ends_with("en"))
            });
        }
    }
    if let Some(article) = article {
        let mut at = 0;
        words[article].readings.retain(|_| {
            at += 1;
            leads[at - 1]
        });
        leading.push(article);
        if let Some(name) = case_name(case) {
            extras.push(Extra {
                item: links::rule_dot(name)?,
                hints: Vec::new(),
                places: places_of(words, &[article, noun]),
            });
        }
    }
    if let Some(article) = article {
        words[article].leads = true;
    }
    words[noun].phrase = Some(InPhrase {
        cells,
        governed: allowed != analyses::ANY_CASE,
        article: article.or(shrunk.map(|(at, _)| at)),
    });
    phrases.push(Phrase {
        article,
        noun,
        case,
        number,
        governed: allowed != analyses::ANY_CASE,
    });
    Ok(())
}

fn verb_forms(word: &Word) -> Vec<Form> {
    let forms = word
        .readings
        .iter()
        .filter(|r| r.is(Class::Verb))
        .flat_map(|r| r.forms().iter());
    forms.filter(|form| form.finite).copied().collect()
}

fn fits_verb(form: &Form, verb: &[Form]) -> bool {
    form.case & NOM != 0
        && verb
            .iter()
            .any(|v| v.person & form.person != 0 && v.number & form.number != 0)
}

/// A reading that can be the subject of a verb with these forms: nominative, and the same person
/// and number. A noun with an article is nominative only with a nominative article.
fn can_be_subject(reading: &Reading, leads: Option<&[Form]>, verb: &[Form]) -> bool {
    if !reading.is(Class::Pronoun) && !reading.is(Class::Noun) {
        return false;
    }
    reading.forms().iter().any(|form| {
        let with_article = match (reading.is(Class::Noun), leads) {
            (true, Some(leads)) => leads
                .iter()
                .any(|lead| lead.case & NOM != 0 && agree(lead, form)),
            _ => true,
        };
        with_article && fits_verb(form, verb)
    })
}

/// The finite verb agrees with its subject. Where only one word of the clause can be the subject,
/// it is one.
fn subject(words: &mut [Word], clause: &Clause, phrases: &[Phrase]) {
    let Some(verb) = finite_verb(words, clause) else {
        return;
    };
    let forms = verb_forms(&words[verb]);
    // *Hast du*: a pronoun that can only be the subject says which verb it is.
    let clear: Vec<Form> = clause
        .words
        .iter()
        .flat_map(|&at| &words[at].readings)
        .filter(|r| r.is(Class::Pronoun))
        .filter(|r| !r.forms().is_empty() && r.forms().iter().all(|f| f.case == NOM))
        .flat_map(|r| r.forms().to_vec())
        .collect();
    if let [only] = clear[..] {
        keep(&mut words[verb].readings, |r| {
            let forms: Vec<Form> = r
                .forms()
                .iter()
                .filter(|f| f.finite && !f.imperative)
                .copied()
                .collect();
            fits_verb(&only, &forms)
        });
    }
    let articles: Vec<usize> = phrases.iter().filter_map(|p| p.article).collect();
    let mut candidates: Vec<(usize, Option<Vec<Form>>)> = Vec::new();
    for &at in &clause.words {
        let phrase = phrase_of(phrases, at);
        let governed = phrase.is_some_and(|p| p.governed);
        if at == verb || governed || articles.binary_search(&at).is_ok() {
            continue;
        }
        let article = phrase.and_then(|p| p.article);
        let leads: Option<Vec<Form>> = article.map(|article| {
            let readings = words[article].readings.iter();
            readings.flat_map(|r| r.forms().iter().copied()).collect()
        });
        if words[at]
            .head()
            .iter()
            .any(|r| can_be_subject(r, leads.as_deref(), &forms))
        {
            candidates.push((at, leads));
        }
    }
    // *Sie sieht die Frau*: beside a pronoun next to the verb, a noun in doubt is the object.
    if candidates.len() > 1 {
        let place = clause.words.iter().position(|&w| w == verb).unwrap_or(0);
        let beside = [place.wrapping_sub(1), place + 1].map(|place| clause.words.get(place));
        let next_to_verb = |at: usize| beside.contains(&Some(&at));
        let certain = |leads: &Option<Vec<Form>>| {
            leads
                .as_ref()
                .is_some_and(|l| l.iter().all(|f| f.case == NOM))
        };
        if !candidates.iter().any(|(_, leads)| certain(leads))
            && let Some(at) = candidates
                .iter()
                .position(|&(at, _)| words[at].has(Class::Pronoun) && next_to_verb(at))
        {
            candidates.swap(0, at);
            candidates.truncate(1);
        }
    }
    let [(only, leads)] = &candidates[..] else {
        return;
    };
    // *Mia kennt sie*: the name before it does it, and then nothing says which *sie* this is. *Nach Bern fährt sie*.
    let only = *only;
    let certain = leads
        .as_ref()
        .is_some_and(|leads| leads.iter().all(|lead| lead.case == NOM));
    let mut before = clause.words.iter().take_while(|&&at| at != only);
    let named = |&at: &usize| {
        let governed = at > 0 && words[at - 1].has(Class::Preposition);
        words[at].readings.is_empty() && !words[at].names.is_empty() && !governed
    };
    if !certain && before.any(named) {
        return;
    }
    if let Some(article) = phrases
        .iter()
        .find(|p| p.noun == only)
        .and_then(|p| p.article)
    {
        keep(&mut words[article].readings, |reading| {
            reading.forms().iter().any(|f| f.case & NOM != 0)
        });
    }
    let word = &mut words[only];
    let readings = if word.readings.is_empty() {
        word.parts.last_mut().map(|part| &mut part.readings)
    } else {
        Some(&mut word.readings)
    };
    if let Some(readings) = readings {
        keep(readings, |reading| {
            can_be_subject(reading, leads.as_deref(), &forms)
        });
    }
}

/// *der* after a comma opens a relative clause; elsewhere it points: *Der kommt.*
fn relative_or_pointing(words: &mut [Word], clause: &Clause) {
    for (place, &at) in clause.words.iter().enumerate() {
        let word = &words[at];
        let has = |mark: &str| {
            word.readings
                .iter()
                .any(|r| r.is(Class::Pronoun) && r.line.mark() == Some(mark))
        };
        if !(has("rel") && has("dem")) {
            continue;
        }
        let first = words[clause.words[0]].has(Class::Preposition);
        let opens = clause.sub && (place == 0 || place == 1 && first);
        let other = if opens { "dem" } else { "rel" };
        keep(&mut words[at].readings, |reading| {
            reading.line.mark() != Some(other)
        });
    }
}

/// Hardly anyone is told to do these.
const NO_COMMANDS: [&str; 7] = [
    "haben", "wissen", "brauchen", "kennen", "hoffen", "vermuten", "bekommen",
];
/// But one is told to have these: *Hab keine Angst.*
const PLEAS: [&str; 10] = [
    "bitte",
    "verständnis",
    "angst",
    "geduld",
    "mut",
    "gnade",
    "erbarmen",
    "mitleid",
    "vertrauen",
    "nachsicht",
];
/// These go with what one does, not with what one is told to do: *Komme gleich.*
const STATING: [&str; 5] = ["gleich", "kaum", "leider", "vielleicht", "wahrscheinlich"];

/// Whether the clause is no command, although its first word can be one. In films, *Öffne die Tür.* and
/// *Lass uns gehen.* are far more usual than *Komme gleich.*, so this needs a reason.
fn no_command(words: &[Word], clause: &Clause) -> bool {
    let verb = &words[clause.words[0]];
    let is = |lemma: &str| {
        let mut readings = verb.readings.iter().filter(|r| r.is(Class::Verb));
        readings.any(|r| r.line.lemma() == lemma)
    };
    let mut others = clause.words[1..].iter().map(|&at| text_of(&words[at]));
    if NO_COMMANDS.iter().any(|lemma| is(lemma)) {
        return !others.any(|text| PLEAS.contains(&text));
    }
    if is("freuen") {
        return others.any(|text| text == "mich");
    }
    text_of(verb).ends_with('e') && others.any(|text| STATING.contains(&text))
}

/// Spoken German drops *ich*: *Hab keine Zeit*. The subject is there, with no place of its own.
fn dropped_subject(
    words: &[Word],
    clause: &Clause,
    phrases: &[Phrase],
    lexicon: &Lexicon<'_>,
) -> Result<Option<Extra>, String> {
    if clause.sub || clause.question {
        return Ok(None);
    }
    let Some(&first) = clause.words.first() else {
        return Ok(None);
    };
    if finite_verb(words, clause) != Some(first) {
        return Ok(None);
    }
    let forms = verb_forms(&words[first]);
    if forms.iter().any(|f| f.imperative) && (clause.exclaimed || !no_command(words, clause)) {
        return Ok(None);
    }
    // *Komme gleich*: the form is also a Konjunktiv I, which has its subject beside it.
    let told: Vec<Form> = words[first]
        .readings
        .iter()
        .filter(|r| r.is(Class::Verb))
        .filter(|r| r.line.codes().any(|code| code.starts_with("pi")))
        .flat_map(|r| r.line.codes().zip(r.forms()))
        .filter(|(code, _)| !code.starts_with("pk"))
        .map(|(_, form)| *form)
        .collect();
    let forms = if told.is_empty() { forms } else { told };
    let forms: Vec<Form> = forms.into_iter().filter(|f| !f.imperative).collect();
    // *Weiß nicht.* is hardly ever *er weiß*; *Muss ein Irrtum sein* is hardly ever *ich muss*.
    let knows = text_of(&words[first]) == "weiss";
    let first_person = !forms.is_empty()
        && forms
            .iter()
            .all(|f| f.number == analyses::SING && (f.person == 1 || knows && f.person == 4));
    let has_subject = clause.words.iter().skip(1).any(|&at| {
        let word = &words[at];
        phrase_of(phrases, at).is_some_and(|p| {
            let form = Form {
                case: p.case,
                number: p.number,
                person: 4,
                ..Form::default()
            };
            fits_verb(&form, &forms)
        }) || word
            .readings
            .iter()
            .any(|r| r.is(Class::Pronoun) && r.forms().iter().any(|f| fits_verb(f, &forms)))
    });
    if !first_person || has_subject {
        return Ok(None);
    }
    let ich = analyses::find(lexicon, "ich")?;
    let Some(reading) = ich.iter().find(|r| r.is(Class::Pronoun)) else {
        return Ok(None);
    };
    let at = words[first].token.start;
    Ok(Some(Extra {
        item: links::word_dot(&reading.line.id)?,
        hints: Vec::new(),
        places: vec![(at, at)],
    }))
}
