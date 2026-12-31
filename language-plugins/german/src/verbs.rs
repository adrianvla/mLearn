//! Verbs in two pieces and the rules made of several words. *Er fährt den Baum um* is one word,
//! *umfahren*, in two places. *hat … gegessen* is the verb *essen* and the rule for the perfect.
use crate::{
    analyses::{ACC, Class, DAT, Reading, keep},
    choose::{governs, holds_article},
    clauses::{COORDINATORS, Clause, finite_verb, text_of},
    expressions::preposition_in,
    lexicon::{Entry, Lexicon, Line, fold, work},
    links,
    read::{Extra, Word, places_of},
};
use std::rc::Rc;

pub const MODALS: [&str; 7] = [
    "wollen", "können", "müssen", "sollen", "dürfen", "mögen", "möchten",
];
/// After these an adjective or adverb stands on its own: *sehr gut*.
const DEGREES: [&str; 8] = [
    "sehr",
    "so",
    "zu",
    "ganz",
    "ziemlich",
    "recht",
    "besonders",
    "wie",
];
/// These stand after a verb as words of their own, hardly ever as its prefix: in `gsd-train` 4 of 240
/// times. *daran* is not one of them: *Er machte sich daran*.
const FREE: [&str; 9] = [
    "gut", "gleich", "wieder", "da", "so", "dazu", "davon", "dabei", "gern",
];
/// An adjective is a prefix only if it makes this verb at least once in so many uses.
const ADJECTIVE_USES: u32 = 4000;
/// The weight from which a verb is a usual one.
const USUAL: u32 = 20;

/// Whether the word at `place` can be the prefix of the verb before it. It need not be the last word:
/// *Wir laden euch ein zum Fest*.
fn can_be_prefix(words: &[Word], clause: &Clause, place: usize) -> bool {
    let word = &words[clause.words[place]];
    // *teil* and *statt* are also commands, *teile* and *geht* are only verbs.
    let command = |r: &Reading| r.forms().iter().any(|form| form.imperative);
    let only_verb = !word.readings.is_empty()
        && word
            .readings
            .iter()
            .all(|r| r.is(Class::Verb) && !command(r));
    // *Wir lernen uns kennen* is the one verb whose first part is an infinitive.
    let infinitive_part = text_of(word) == "kennen";
    if !word.token.text.starts_with(char::is_lowercase)
        || only_verb && !infinitive_part
        || word.token.cut
    {
        return false;
    }
    if word.has(Class::Preposition) || word.has(Class::Article) {
        // *mit und ohne Leine*: both govern the noun. *ab und im Haus* does not.
        let shared = clause.words[place + 1..]
            .windows(2)
            .next()
            .is_some_and(|pair| {
                COORDINATORS.contains(&text_of(&words[pair[0]]))
                    && words[pair[1]].has(Class::Preposition)
                    && text_of(&words[pair[1]]) != "in"
            });
        // *um über vier Dollar*
        let measure = matches!(text_of(word), "um" | "von" | "bis")
            && clause
                .words
                .get(place + 1)
                .is_some_and(|&next| words[next].has(Class::Preposition));
        // *nach wie vor*
        let still = text_of(word) == "nach"
            && clause
                .words
                .get(place + 1)
                .is_some_and(|&next| text_of(&words[next]) == "wie");
        if word.goes_on && (shared || measure || still) {
            return false;
        }
        // *zu* before an infinitive belongs to the infinitive.
        let next = clause.words.get(place + 1).filter(|_| word.goes_on);
        let zu = text_of(word) == "zu"
            && next.is_some_and(|&next| words[next].readings.iter().any(infinitive));
        return !zu && !governs(words, clause, place);
    }
    let before = text_of(&words[clause.words[place - 1]]);
    let next = clause.words.get(place + 1).filter(|_| word.goes_on);
    let ends = next.is_none_or(|&next| {
        let text = text_of(&words[next]);
        COORDINATORS.contains(&text) || matches!(text, "als" | "wie")
    });
    let again = before == "immer" && text_of(word) == "wieder";
    ends && !again && !word.number_next && !DEGREES.contains(&before)
}

/// A form that is no word without the prefix of its verb.
fn only_apart(reading: &Reading) -> bool {
    let forms = reading.forms();
    !forms.is_empty() && forms.iter().all(|form| form.apart)
}

/// The verbs that the finite verb `verb` makes with this prefix.
fn joined(
    words: &[Word],
    verb: usize,
    prefix: &Word,
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Reading>, String> {
    let text = text_of(prefix);
    let mut out: Vec<Reading> = Vec::new();
    let mut lemmas: Vec<&str> = Vec::new();
    for reading in words[verb]
        .readings
        .iter()
        .filter(|r| r.is(Class::Verb) && r.finite())
    {
        let lemma = reading.line.lemma();
        if lemmas.contains(&lemma) {
            continue;
        }
        lemmas.push(lemma);
        let ids = if only_apart(reading) {
            // The line names the whole verb already: *strengt* has *anstrengen*.
            let entry = lexicon.entry(&reading.line.id)?;
            let fits = entry.is_some_and(|entry| entry.prefix.as_deref() == Some(text));
            fits.then(|| reading.line.id.clone()).into_iter().collect()
        } else {
            lexicon.joins(lemma, Some(text))?
        };
        for id in ids {
            if out.iter().any(|r| r.line.id == id) {
                continue;
            }
            let codes: Vec<&str> = reading
                .line
                .codes()
                .filter(|code| !code.ends_with('+'))
                .map(|code| code.trim_end_matches('-'))
                .collect();
            let line = Line::new(
                &id,
                &reading.line.spelling,
                codes.join(" "),
                reading.line.weight,
            );
            // Only a separable verb stands in two pieces; its twin is written in one word.
            if line.mark() == Some("insep") || !usual(&line, prefix, lexicon)? {
                continue;
            }
            out.push(Reading {
                line: line.into(),
                how: reading.how,
            });
        }
    }
    Ok(out)
}

/// *vom ersten Tag an* has its *an* already, unless the verb is as usual as *anfangen*.
fn from_on(words: &[Word], clause: &Clause, place: usize) -> bool {
    text_of(&words[clause.words[place]]) == "an"
        && clause.words[..place]
            .iter()
            .any(|&at| matches!(text_of(&words[at]), "von" | "vom"))
}

/// *gut* is hardly ever a prefix, although *gutschreiben* exists; *fest* often is one.
fn usual(line: &Line, prefix: &Word, lexicon: &Lexicon<'_>) -> Result<bool, String> {
    let adjective = prefix.readings.first().filter(|r| r.is(Class::Adjective));
    let Some(adjective) = adjective else {
        return Ok(true);
    };
    let own = own_weight(line, lexicon)?;
    Ok(own.saturating_mul(ADJECTIVE_USES) >= adjective.line.weight)
}

/// How usual the whole verb is, by its infinitive.
fn own_weight(line: &Line, lexicon: &Lexicon<'_>) -> Result<u32, String> {
    let lines = lexicon.lines(&fold(line.lemma()))?;
    let own = lines.iter().find(|own| own.id == line.id);
    Ok(own.map_or(0, |own| own.weight))
}

/// Whether the sentence asks for the verb with one of the [`FREE`] words as its prefix.
fn belongs(
    words: &[Word],
    clause: &Clause,
    verb: usize,
    place: usize,
    whole: &Reading,
    lexicon: &Lexicon<'_>,
) -> Result<bool, String> {
    match text_of(&words[clause.words[place]]) {
        // *Ich hab dich gern*, but *Das hätt ich gern* is a wish.
        "gern" => {
            let mut finite = words[verb].readings.iter().filter(|r| r.finite());
            Ok(!finite.all(|r| r.line.codes().all(|code| code.starts_with("tk"))))
        }
        // *Er gibt mir das Buch wieder*, but *Er kommt wieder* and *Ich mache das nie wieder*.
        "wieder" => Ok(place > 0
            && object_cases(words, clause, place - 1) & ACC != 0
            && accusative_object(words, clause)
            && own_weight(&whole.line, lexicon)? >= USUAL
            && known(lexicon, whole)?.auxiliary != ["sein"]),
        // *Das kommt einem Verbot gleich*, *Das tut mir gut*, but *Er kommt gleich*.
        _ => Ok(dative_object(words, clause) && asks_for(&*known(lexicon, whole)?, "dat")),
    }
}

/// A finite verb and the prefix later in its clause, if the dictionary joins them.
pub fn join(
    words: &mut [Word],
    clauses: &mut [Clause],
    lexicon: &Lexicon<'_>,
) -> Result<(), String> {
    for clause in clauses.iter_mut().filter(|clause| !clause.sub) {
        // Where no word is likely to be the verb, a prefix can still show it: *Ich weiche oft aus*.
        let found = finite_verb(words, clause).or_else(|| {
            let mut all = clause.words.iter().copied();
            all.find(|&at| !words[at].capital() && words[at].readings.iter().any(Reading::finite))
        });
        let Some(verb) = found else {
            continue;
        };
        // *Er hat mich mit übernommen*: the auxiliary of a participle has no prefix.
        if lemma_is(&words[verb], &["haben", "sein"])
            && last_with(words, clause, verb, participle).is_some()
        {
            continue;
        }
        let from = clause.words.iter().position(|&at| at == verb).unwrap_or(0) + 1;
        for place in (from..clause.words.len()).rev() {
            if !can_be_prefix(words, clause, place) {
                continue;
            }
            let prefix = clause.words[place];
            let mut readings = joined(words, verb, &words[prefix], lexicon)?;
            if FREE.contains(&text_of(&words[prefix])) {
                let mut own = Vec::with_capacity(readings.len());
                for reading in readings {
                    if belongs(words, clause, verb, place, &reading, lexicon)? {
                        own.push(reading);
                    }
                }
                readings = own;
            }
            if from_on(words, clause, place) {
                let mut own = Vec::with_capacity(readings.len());
                for reading in readings {
                    if own_weight(&reading.line, lexicon)? >= USUAL {
                        own.push(reading);
                    }
                }
                readings = own;
            }
            if readings.is_empty() {
                continue;
            }
            let place_of_prefix = words[prefix].places[0];
            words[verb].readings = readings;
            words[verb].places.push(place_of_prefix);
            words[prefix].hidden = true;
            clause.words.remove(place);
            break;
        }
    }
    for word in words {
        word.readings.retain(|reading| !only_apart(reading));
    }
    Ok(())
}

fn lemma_is(word: &Word, lemmas: &[&str]) -> bool {
    word.readings
        .iter()
        .any(|r| r.is(Class::Verb) && r.finite() && lemmas.contains(&r.line.lemma()))
}

fn last_with(
    words: &[Word],
    clause: &Clause,
    skip: usize,
    form: impl Fn(&Reading) -> bool,
) -> Option<usize> {
    let found = clause
        .words
        .iter()
        .rev()
        .copied()
        .filter(|&at| at != skip && !words[at].hidden);
    found
        .into_iter()
        .find(|&at| words[at].readings.iter().any(&form))
}

fn participle(reading: &Reading) -> bool {
    reading.is(Class::Verb) && reading.forms().iter().any(|form| form.participle)
}

fn infinitive(reading: &Reading) -> bool {
    reading.is(Class::Verb)
        && reading
            .forms()
            .iter()
            .any(|form| form.infinitive && !form.zu)
}

fn rule(name: &str, words: &[Word], at: &[usize]) -> Result<Extra, String> {
    Ok(Extra {
        item: links::rule_dot(name)?,
        hints: Vec::new(),
        places: places_of(words, at),
    })
}

fn dative_object(words: &[Word], clause: &Clause) -> bool {
    clause.words.iter().enumerate().any(|(place, &at)| {
        let word = &words[at];
        let governed = place > 0 && words[clause.words[place - 1]].has(Class::Preposition);
        let mut forms = word
            .readings
            .iter()
            .filter(|r| r.is(Class::Article) || r.is(Class::Pronoun))
            .flat_map(|r| r.forms())
            .peekable();
        !governed && forms.peek().is_some() && forms.all(|form| form.case == DAT)
    })
}

/// Whether the clause has what the verb asks for. Only a verb that asks for a dative and never for
/// an accusative says something here: *Das hat mir gehört*, but *Hast du das gehört?*
fn asked_for(entry: &Entry, dative: bool) -> bool {
    !asks_for(entry, "dat") || asks_for(entry, "acc") || dative
}

fn known(lexicon: &Lexicon<'_>, reading: &Reading) -> Result<Rc<Entry>, String> {
    Ok(lexicon.entry(&reading.line.id)?.unwrap_or_default())
}

/// Whether the verb asks for an object in this case, without a preposition.
fn asks_for(entry: &Entry, case: &str) -> bool {
    let mut plain = entry
        .asks
        .iter()
        .filter(|asks| asks.preposition.is_none() && !asks.reflexive);
    plain.any(|asks| asks.case.as_deref() == Some(case))
}

/// *gefallen*, *gehören*: the verb asks for a dative and for no accusative.
pub fn only_dative(verb: &Word, lexicon: &Lexicon<'_>) -> Result<bool, String> {
    let Some(reading) = verb.readings.iter().find(|r| r.is(Class::Verb)) else {
        return Ok(false);
    };
    let entry = known(lexicon, reading)?;
    Ok(asks_for(&entry, "dat") && !asks_for(&entry, "acc"))
}

/// The cases that the noun or pronoun at `place` can have as an object or subject. None: it is neither, or
/// it belongs to a preposition.
pub fn object_cases(words: &[Word], clause: &Clause, place: usize) -> u8 {
    let word = &words[clause.words[place]];
    let names = |r: &&Reading| r.is(Class::Noun) || r.is(Class::Pronoun);
    let case = |word: &Word, pass: &dyn Fn(&&Reading) -> bool| {
        let readings = word.head().iter().filter(pass);
        readings
            .flat_map(|r| r.forms())
            .fold(0, |all, form| all | form.case)
    };
    let mut own = case(word, &names);
    if own == 0 || text_of(word) == "sich" {
        return 0;
    }
    let mut before = clause.words[..place].iter().rev().map(|&at| &words[at]);
    let mut lead = before.by_ref().find(|word| !word.has(Class::Adjective));
    if let Some(article) = lead.filter(|word| word.has(Class::Article)) {
        own &= case(article, &|r| r.is(Class::Article));
        lead = before.next();
    }
    let governed =
        lead.is_some_and(|word| word.has(Class::Preposition) || holds_article(text_of(word)));
    if governed { 0 } else { own }
}

/// Whether a noun or pronoun of the clause can only be the accusative object, or one of several is it.
fn accusative_object(words: &[Word], clause: &Clause) -> bool {
    let (mut several, mut objects) = (0, 0);
    for place in 0..clause.words.len() {
        let cases = object_cases(words, clause, place);
        if cases == ACC {
            return true;
        }
        several += usize::from(cases != 0);
        objects += usize::from(cases & ACC != 0);
    }
    several > 1 && objects > 0
}

/// What a verb asks of its clause, looked for once however many verbs there are.
#[derive(Default)]
struct Around {
    object: Option<bool>,
    prepositions: Option<Vec<String>>,
}

impl Around {
    fn object(&mut self, words: &[Word], clause: &Clause) -> bool {
        *self
            .object
            .get_or_insert_with(|| accusative_object(words, clause))
    }

    /// Whether the clause has a preposition that the verb asks for.
    fn asked(&mut self, words: &[Word], clause: &Clause, entry: &Entry) -> bool {
        let there = self.prepositions.get_or_insert_with(|| {
            let mut there: Vec<String> = Vec::new();
            for &at in &clause.words {
                let text = text_of(&words[at]);
                let alone = words[at].has(Class::Preposition).then_some(text);
                for found in [alone, preposition_in(text)].into_iter().flatten() {
                    if !there.iter().any(|known| known == found) {
                        there.push(found.to_owned());
                    }
                }
            }
            there
        });
        let mut wanted = entry.asks.iter().filter_map(|a| a.preposition.as_deref());
        wanted.any(|wanted| there.iter().any(|known| known == wanted))
    }
}

/// Of a separable verb and its inseparable twin, drops the one that does not go with what the clause
/// has: *den Text übersetzen*, *mit Geld umgehen*. Where nothing decides, both stay, the more usual
/// first: *den Baum umfahren*.
#[inline(never)]
fn twins(
    words: &mut [Word],
    clause: &Clause,
    at: usize,
    around: &mut Around,
    lexicon: &Lexicon<'_>,
) -> Result<(), String> {
    let [one, other] = &words[at].readings[..] else {
        return Ok(());
    };
    let marks = [one.line.mark(), other.line.mark()];
    let twins = marks.contains(&Some("sep")) && marks.contains(&Some("insep"));
    if one.line.lemma() != other.line.lemma() || !twins {
        return Ok(());
    }
    lexicon.work(work::TWINS)?;
    let entries = [known(lexicon, one)?, known(lexicon, other)?];
    let object = entries.each_ref().map(|entry| asks_for(entry, "acc"));
    let wrong = if around.object(words, clause) {
        // *das Problem umgehen*: a verb with *sein* has no object.
        let moves = entries.each_ref().map(|entry| entry.auxiliary == ["sein"]);
        (0..2).find(|&n| {
            moves[n] && !moves[1 - n] || object[1 - n] && !object[n] && !entries[n].asks.is_empty()
        })
    } else {
        let asked = entries
            .each_ref()
            .map(|entry| around.asked(words, clause, entry));
        (0..2).find(|&n| asked[1 - n] && !asked[n] && !object[1 - n])
    };
    if let Some(wrong) = wrong {
        words[at].readings.remove(wrong);
    } else if own_weight(&one.line, lexicon)? < own_weight(&other.line, lexicon)? {
        words[at].readings.swap(0, 1);
    }
    Ok(())
}

/// *Er war verlegen*, *Das kommt mir gelegen*: an adjective made of a participle, which says how
/// something is. It comes before the verb if it is about as usual, after *werden* clearly more usual, or if the
/// verb cannot stand here. In `gsd-train` linguists see the adjective in 9 of 10 such places, and in 1 of
/// 20 others.
#[inline(never)]
fn adjective_first(
    words: &mut [Word],
    clause: &Clause,
    lexicon: &Lexicon<'_>,
) -> Result<Option<usize>, String> {
    let plain = |r: &Reading| r.is(Class::Adjective) && r.line.codes().any(|code| code == "pos-");
    let mut all = clause.words.iter().copied();
    let Some(link) = all.find(|&at| lemma_is(&words[at], &["sein", "werden", "kommen"])) else {
        return Ok(None);
    };
    let Some(at) = last_with(words, clause, link, |r| plain(r) || participle(r)) else {
        return Ok(None);
    };
    let readings = &words[at].readings;
    let verbs = || readings.iter().filter(|r| r.is(Class::Verb));
    let (Some(adjective), Some(verb)) = (
        readings.iter().find(|r| plain(r)),
        verbs().map(|r| r.line.weight).max(),
    ) else {
        return Ok(None);
    };
    let becomes = lemma_is(&words[link], &["werden"]);
    let zu = |r: &Reading| r.forms().iter().any(|form| form.zu);
    if becomes && verbs().any(infinitive) || verbs().any(zu) {
        return Ok(None);
    }
    let usual = if becomes {
        u64::from(adjective.line.weight) * 2 >= u64::from(verb) * 3
    } else {
        u64::from(adjective.line.weight) * 10 >= u64::from(verb) * 7
    };
    let is = lemma_is(&words[link], &["sein"]);
    let no_verb = lemma_is(&words[link], &["kommen"]) || is && !verbs().any(participle);
    let entry = if usual || no_verb {
        known(lexicon, adjective)?
    } else {
        return Ok(None);
    };
    if !entry.has_meaning {
        return Ok(None);
    }
    if is {
        // *Er ist hereingekommen* is what has happened.
        for reading in verbs().filter(|r| participle(r)) {
            if known(lexicon, reading)?.auxiliary == ["sein"] {
                return Ok(None);
            }
        }
    }
    words[at].readings.sort_by_key(|r| !plain(r));
    Ok(Some(at))
}

/// The participle beside its auxiliary: the verbs that fit both, and the rule it makes.
fn beside(
    words: &mut [Word],
    clause: &Clause,
    aux: usize,
    done: usize,
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Extra>, String> {
    if lemma_is(&words[aux], &["werden"]) {
        keep(&mut words[done].readings, participle);
        return Ok(vec![rule("passive", words, &[aux, done])?]);
    }
    let worden = clause
        .words
        .iter()
        .copied()
        .find(|&at| text_of(&words[at]) == "worden");
    if let Some(worden) = worden.filter(|&worden| worden != done) {
        keep(&mut words[done].readings, participle);
        return Ok(vec![
            rule("passive", words, &[done, worden])?,
            rule("perfect", words, &[aux, worden])?,
        ]);
    }
    let with = if lemma_is(&words[aux], &["sein"]) {
        "sein"
    } else {
        "haben"
    };
    if with == "haben"
        && words[done]
            .readings
            .iter()
            .filter(|r| participle(r))
            .count()
            == 1
    {
        // Only one verb it can be: nothing its entry says changes that.
        keep(&mut words[done].readings, participle);
        return Ok(vec![rule("perfect", words, &[aux, done])?]);
    }
    let mut fits: Vec<String> = Vec::new();
    let mut asked: Vec<String> = Vec::new();
    let dative = dative_object(words, clause);
    let mut around = Around::default();
    let accusative = around.object(words, clause);
    // How well each verb goes with what the clause has, and how usual the whole verb is.
    let mut ranks: Vec<(String, u8, u32)> = Vec::new();
    for reading in words[done].readings.iter().filter(|r| participle(r)) {
        let id = &reading.line.id;
        let entry = lexicon.entry(id)?.unwrap_or_default();
        let known = !entry.auxiliary.is_empty();
        if entry.auxiliary.iter().any(|a| a == with) || !known && with == "haben" {
            fits.push(id.clone());
            let rank = if around.asked(words, clause, &entry) {
                3
            } else if dative && asks_for(&entry, "dat") {
                2
            } else {
                u8::from(accusative && asks_for(&entry, "acc"))
            };
            ranks.push((id.clone(), rank, entry.weight));
            if asked_for(&entry, dative) {
                asked.push(id.clone());
            }
        }
    }
    if with == "sein" && fits.is_empty() {
        // *Die Tür ist geschlossen*: how it is, not what has happened.
        words[done]
            .readings
            .retain(|r| participle(r) || r.is(Class::Adjective));
        words[done].readings.sort_by_key(|r| r.is(Class::Adjective));
        return Ok(vec![rule("state-passive", words, &[aux, done])?]);
    }
    keep(&mut words[done].readings, participle);
    keep(&mut words[done].readings, |r| fits.contains(&r.line.id));
    keep(&mut words[done].readings, |r| asked.contains(&r.line.id));
    if with == "haben" {
        let best = ranks.iter().map(|(_, rank, _)| *rank).max().unwrap_or(0);
        let rank = |r: &Reading| ranks.iter().find(|(id, ..)| *id == r.line.id);
        keep(&mut words[done].readings, |r| {
            rank(r).is_some_and(|(_, own, _)| *own == best)
        });
        let usual = |r: &Reading| std::cmp::Reverse(rank(r).map_or(0, |(_, _, weight)| *weight));
        words[done].readings.sort_by_key(usual);
    }
    Ok(vec![rule("perfect", words, &[aux, done])?])
}

/// Perfect, passive, state, future, *zu* with infinitive and *je … desto*, each beside its verbs.
pub fn rules(
    words: &mut [Word],
    clauses: &[Clause],
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Extra>, String> {
    let mut out = Vec::new();
    for clause in clauses {
        let adjective = adjective_first(words, clause, lexicon)?;
        let auxiliary = clause
            .words
            .iter()
            .copied()
            .find(|&at| lemma_is(&words[at], &["haben", "sein", "werden"]));
        if let Some(aux) = auxiliary {
            let done = last_with(words, clause, aux, |r| {
                participle(r) && r.line.lemma() != "werden"
            })
            .or_else(|| last_with(words, clause, aux, participle));
            let present = words[aux]
                .readings
                .iter()
                .any(|r| r.line.codes().any(|c| c.starts_with('p')));
            // *Sie wurde verrückt* is no passive.
            if let Some(done) = done.filter(|_| done != adjective) {
                out.extend(beside(words, clause, aux, done, lexicon)?);
            } else if present
                && lemma_is(&words[aux], &["werden"])
                && let Some(then) = last_with(words, clause, aux, infinitive)
            {
                keep(&mut words[then].readings, infinitive);
                out.push(rule("future", words, &[aux, then])?);
            }
        }
        let modal = clause
            .words
            .iter()
            .copied()
            .find(|&at| lemma_is(&words[at], &MODALS));
        if let Some(modal) = modal
            && let Some(then) = last_with(words, clause, modal, infinitive)
        {
            keep(&mut words[then].readings, infinitive);
        }
        for pair in clause.words.windows(2) {
            let (zu, then) = (pair[0], pair[1]);
            if text_of(&words[zu]) == "zu" && words[then].readings.iter().any(infinitive) {
                keep(&mut words[then].readings, infinitive);
                // A separable verb has its *zu* inside: *umzufahren*.
                keep(&mut words[then].readings, |r| r.line.mark() != Some("sep"));
                keep(&mut words[zu].readings, |r| !r.is(Class::Preposition));
                words[zu].said = Some(links::ZU.into());
                out.push(rule(links::ZU, words, &[zu, then])?);
            }
        }
        let mut around = Around::default();
        for &at in &clause.words {
            if words[at].zu() {
                out.push(rule(links::ZU, words, &[at])?);
            }
            twins(words, clause, at, &mut around, lexicon)?;
        }
    }
    let mut je: Option<usize> = None;
    for at in 0..words.len() {
        let text = text_of(&words[at]);
        if text == "je" {
            je = Some(at);
        } else if matches!(text, "desto" | "umso")
            && let Some(start) = je.filter(|&start| words[start].sentence == words[at].sentence)
        {
            out.push(rule("je-desto", words, &[start, at])?);
            je = None;
        }
    }
    Ok(out)
}
