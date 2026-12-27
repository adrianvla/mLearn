//! A sentence into clauses. A clause that another one interrupts is one clause again: in *Er fährt,
//! wenn es dunkel ist, den Baum um* the main clause is *Er fährt … den Baum um*. Quotation marks
//! divide nothing, and what stands in brackets is a clause of its own.
use crate::{
    analyses::{Class, NOM, Reading},
    read::Word,
    verbs::MODALS,
    words::{Kind, Token},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// Indices into the words, in order.
    pub words: Vec<usize>,
    pub sub: bool,
    pub question: bool,
    pub exclaimed: bool,
}

const SUBORDINATORS: [&str; 30] = [
    "dass", "weil", "ob", "wenn", "als", "obwohl", "obgleich", "damit", "bevor", "ehe", "nachdem",
    "während", "da", "falls", "sofern", "sodass", "seit", "seitdem", "bis", "indem", "sobald",
    "solange", "soweit", "wo", "warum", "weshalb", "wieso", "wie", "je", "wohin",
];
/// These also stand before a phrase without a verb: *als Kind*, *seit Montag*.
const BEFORE_PHRASES: [&str; 8] = ["als", "wie", "während", "da", "seit", "bis", "je", "wo"];
const RELATIVES: [&str; 13] = [
    "der", "die", "das", "dem", "den", "deren", "dessen", "denen", "welcher", "welche", "welches",
    "welchem", "welchen",
];
const QUESTION_WORDS: [&str; 3] = ["was", "wer", "wen"];
pub const COORDINATORS: [&str; 8] = [
    "und",
    "oder",
    "aber",
    "sondern",
    "denn",
    "doch",
    "beziehungsweise",
    "bzw.",
];
const INFINITIVE_CLAUSE: [&str; 4] = ["um", "ohne", "statt", "anstatt"];

/// The word in small letters, with ß as ss.
pub fn text_of(word: &Word) -> &str {
    &word.folded
}

/// Whether this word can only open a subordinate clause, or a phrase.
pub fn subordinator(text: &str) -> bool {
    SUBORDINATORS.contains(&text)
}

fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…')
}

fn finite(reading: &Reading) -> bool {
    reading.is(Class::Verb) && reading.finite()
}

/// Whether the word can well be the finite verb of a clause: not only in a rare reading, and not a
/// noun by its capital.
fn can_be_finite(word: &Word) -> bool {
    let weight = |pass: &dyn Fn(&Reading) -> bool| {
        let readings = word.readings.iter().filter(|r| pass(r));
        readings.map(|r| r.line.weight).max()
    };
    let top = weight(&|_| true).unwrap_or(0);
    !word.capital() && weight(&finite).is_some_and(|w| w.saturating_mul(10) >= top)
}

fn only_finite(word: &Word) -> bool {
    !word.readings.is_empty()
        && word.readings.iter().all(|r| r.is(Class::Verb))
        && word.readings.iter().any(finite)
}

fn conjunction(word: &Word) -> bool {
    word.readings.iter().any(|r| r.class() == "conjunction")
}

/// *Schon wieder du!*: a word that is a verb once in more than a thousand times is none.
fn hardly_verb(word: &Word) -> bool {
    let weight = |class: Class| {
        let readings = word.readings.iter().filter(|r| r.is(class));
        readings.map(|r| r.line.weight).max().unwrap_or(0)
    };
    weight(Class::Other) / 1000 > weight(Class::Verb)
}

/// Whether the word can well be a command at the start. *Ruhe!* and *Feuer!* are nouns, *Fest!* says how
/// something is, *Dank* and *Laut* are prepositions as well, and *Aber* only looks like a verb.
pub fn can_command(word: &Word) -> bool {
    let weight = |pass: &dyn Fn(&Reading) -> bool| {
        let readings = word.readings.iter().filter(|r| pass(r));
        readings.map(|r| r.line.weight).max().unwrap_or(0)
    };
    let command = |r: &Reading| r.is(Class::Verb) && r.forms().iter().any(|f| f.imperative);
    let verb = weight(&command);
    let noun_ending = word.folded.ends_with('e') || word.folded.ends_with("er");
    verb > 0
        && word.token.first
        && !hardly_verb(word)
        && !word.has(Class::Preposition)
        && !conjunction(word)
        && !(noun_ending && word.has(Class::Noun))
        && weight(&|r| r.is(Class::Adjective)) <= verb.saturating_mul(10)
}

/// *Halt das bitte fest!*, *Halt die Klappe.*: a command, where no other word can be the verb and what
/// follows is no part of a noun before it, as in *Lauf der Dinge*.
fn command(words: &[Word], clause: &Clause) -> Option<usize> {
    let [first, next, ..] = clause.words[..] else {
        return None;
    };
    let other = clause.words[1..].iter().any(|&at| {
        let word = &words[at];
        text_of(word) != "bitte" && !word.capital() && (can_be_finite(word) || only_finite(word))
    });
    let next = &words[next];
    let object = next.has(Class::Article) || next.has(Class::Pronoun) || text_of(next) == "mal";
    let of_noun = matches!(text_of(next), "der" | "des" | "eines" | "einer");
    let commands = !clause.question && !other && !of_noun && (clause.exclaimed || object);
    (commands && can_command(&words[first])).then_some(first)
}

/// The finite verb: the last one of a subordinate clause, else the first word that can only be a
/// verb. Where every candidate can also be something else, the first one: *Fang bitte an!*
pub fn finite_verb(words: &[Word], clause: &Clause) -> Option<usize> {
    let all: Vec<usize> = clause
        .words
        .iter()
        .copied()
        .filter(|&at| !words[at].capital() && words[at].readings.iter().any(finite))
        .filter(|&at| !hardly_verb(&words[at]))
        .collect();
    let likely = |at: &&usize| can_be_finite(&words[**at]);
    if clause.sub {
        let found = all.iter().rev().find(likely);
        return found.or(all.last()).copied();
    }
    if let Some(first) = command(words, clause) {
        return Some(first);
    }
    let first = *all.first()?;
    let starts = clause.words.first() == Some(&first) && clause.words.len() > 1;
    // *Halt das mal fest!*: a command or question can start with a verb that is rare in this form.
    let likely_verb = all
        .iter()
        .any(|&at| can_be_finite(&words[at]) || only_finite(&words[at]));
    let begins = starts && (clause.question || clause.exclaimed);
    if !likely_verb && (!begins || conjunction(&words[first])) {
        return None;
    }
    // *Bill kommt*: right before the finite verb, a capital at the start is a name.
    if starts
        && let Some(&second) = clause.words.get(1)
        && name_before(&words[first], &words[second])
    {
        return Some(second);
    }
    // *Weiß er das?*: a verb at the first place with its subject after it.
    let subject = |word: &Word| {
        let mut readings = word.readings.iter();
        readings.any(|r| r.is(Class::Pronoun) && r.forms().iter().any(|f| f.case & NOM != 0))
    };
    if starts
        && can_be_finite(&words[first])
        && clause
            .words
            .get(1)
            .is_some_and(|&next| subject(&words[next]))
    {
        return Some(first);
    }
    let sure = all.iter().copied().find(|&at| only_finite(&words[at]));
    let earlier = all.iter().find(likely).copied();
    match (sure, earlier) {
        // *Er weiß das zu schätzen*: what can be an infinitive leaves the place to an earlier verb.
        (Some(sure), Some(earlier))
            if earlier < sure
                && words[sure]
                    .readings
                    .iter()
                    .any(|r| r.forms().iter().any(|f| f.infinitive || f.participle)) =>
        {
            Some(earlier)
        }
        (Some(sure), _) => Some(sure),
        (None, earlier) => earlier.or(Some(first)),
    }
}

fn name_before(first: &Word, second: &Word) -> bool {
    let infinitive = |r: &Reading| r.forms().iter().any(|form| form.infinitive);
    let upper = first.token.text.starts_with(char::is_uppercase);
    upper
        && only_finite(first)
        && only_finite(second)
        && !first.readings.iter().any(infinitive)
        && !second.readings.iter().any(infinitive)
}

#[derive(Clone, Debug, Default)]
struct Segment {
    words: Vec<usize>,
    sentence: usize,
    after_comma: bool,
    question: bool,
    exclaimed: bool,
    /// In brackets: it says nothing about the clauses around it.
    inserted: bool,
    /// Between two dashes.
    dashed: bool,
    /// The second half of a subordinate clause: *weil er kam und ging*.
    inherits: bool,
}

impl Segment {
    /// A new one at the same level.
    fn beside(&self) -> Self {
        Self {
            sentence: self.sentence,
            inserted: self.inserted,
            dashed: self.dashed,
            ..Self::default()
        }
    }
}

fn has_verb(at: &[usize], words: &[Word]) -> bool {
    at.iter().any(|&at| can_be_finite(&words[at]))
}

/// The word that opens a subordinate clause. A relative needs a noun or pronoun right before it:
/// *Ja, das stimmt* has none.
#[inline(never)]
fn opener<'a>(segment: &Segment, before: Option<&Word>, words: &'a [Word]) -> Option<&'a str> {
    let first = text_of(&words[*segment.words.first()?]);
    if segment.inherits || SUBORDINATORS.contains(&first) {
        return Some(first);
    }
    if !segment.after_comma {
        return None;
    }
    if QUESTION_WORDS.contains(&first) {
        return Some(first);
    }
    let after_name = before.is_some_and(|word| {
        word.capital()
            || word.readings.is_empty()
            || [Class::Noun, Class::Pronoun, Class::Article]
                .iter()
                .any(|&class| word.head().iter().any(|r| r.is(class)))
    });
    let second = segment.words.get(1).map(|&at| text_of(&words[at]));
    let relative = after_name
        && (RELATIVES.contains(&first)
            || words[segment.words[0]].has(Class::Preposition)
                && second.is_some_and(|second| RELATIVES.contains(&second)));
    relative.then_some(first)
}

fn ends_in_verb(at: &[usize], words: &[Word]) -> bool {
    at.len() > 1
        && at.last().is_some_and(|&last| can_be_finite(&words[last]))
        && !waits_for_infinitive(at, words)
}

/// *Wo muss ich umsteigen?*: a modal verb in second place leaves its infinitive for the end, and no subordinate clause
/// has it there. In *dass wir kommen können* it is the last word itself.
fn waits_for_infinitive(at: &[usize], words: &[Word]) -> bool {
    let [_, middle @ .., last] = at else {
        return false;
    };
    let modal = |&at: &usize| {
        let mut readings = words[at].readings.iter().filter(|r| finite(r));
        readings.any(|r| r.line.lemma() == "werden" || MODALS.contains(&r.line.lemma()))
    };
    let mut forms = words[*last].readings.iter().flat_map(|r| r.forms());
    // *Wie lange muss ich warten?*
    middle.iter().take(2).any(modal) && !modal(last) && forms.any(|form| form.infinitive)
}

/// *um den Baum zu fällen*, and after a comma also without *um*.
#[inline(never)]
fn infinitive_clause(segment: &Segment, words: &[Word]) -> bool {
    let zu = segment
        .words
        .iter()
        .any(|&at| text_of(&words[at]) == "zu" || words[at].zu());
    let opened = segment
        .words
        .first()
        .is_some_and(|&first| INFINITIVE_CLAUSE.contains(&text_of(&words[first])));
    let infinitive = segment.words.last().is_some_and(|&last| {
        let mut forms = words[last].readings.iter().flat_map(|r| r.forms());
        forms.any(|f| f.infinitive)
    });
    zu && (opened || segment.after_comma && infinitive)
}

fn close(levels: &mut [Segment], done: &mut Vec<Segment>, next: Segment) {
    if let Some(current) = levels.last_mut() {
        let ended = std::mem::replace(current, next);
        if ended.words.is_empty() {
            current.after_comma |= ended.after_comma;
        } else {
            done.push(ended);
        }
    }
}

/// The text cut at commas, dashes, brackets and the ends of sentences.
fn segments(tokens: &[Token], words: &[Word]) -> Vec<Segment> {
    let mut levels = vec![Segment::default()];
    let mut done: Vec<Segment> = Vec::new();
    let mut sentences = 0;
    let mut next_word = 0;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Word => {
                let Some(level) = levels.last() else {
                    break;
                };
                if token.first && !level.words.is_empty() {
                    sentences += 1;
                    let next = Segment {
                        sentence: sentences,
                        ..level.beside()
                    };
                    close(&mut levels, &mut done, next);
                }
                while words.get(next_word).is_some_and(|w| w.token_at <= at) {
                    if let Some(level) = levels.last_mut() {
                        level.words.push(next_word);
                    }
                    next_word += 1;
                }
            }
            Kind::Number => {}
            Kind::Mark(c) => mark(tokens, at, c, &mut levels, &mut done, &mut sentences),
        }
    }
    done.extend(levels.into_iter().filter(|level| !level.words.is_empty()));
    done.sort_by_key(|segment| segment.words[0]);
    done
}

/// What a mark ends or opens. `levels` are the segments that are open, the innermost last.
#[inline(never)]
fn mark(
    tokens: &[Token],
    at: usize,
    c: char,
    levels: &mut Vec<Segment>,
    done: &mut Vec<Segment>,
    sentences: &mut usize,
) {
    let Some(level) = levels.last() else {
        return;
    };
    let token = &tokens[at];
    let (empty, dashed) = (level.words.is_empty(), level.dashed);
    let next = level.beside();
    let spaced = at
        .checked_sub(1)
        .is_some_and(|before| tokens[before].end < token.start);
    let double = at
        .checked_sub(1)
        .is_some_and(|b| tokens[b].kind == Kind::Mark('-') && tokens[b].end == token.start);
    let dash = matches!(c, '–' | '—') && spaced || c == '-' && double;
    let is_dash = |at: usize| matches!(tokens[at].kind, Kind::Mark('–' | '—'));
    let ends_before = |at: usize| matches!(tokens[at].kind, Kind::Mark(c) if ends_sentence(c));
    let second = || {
        (at + 1..tokens.len())
            .take_while(|&later| !ends_before(later) && !tokens[later].first)
            .any(is_dash)
    };
    if dash && !dashed && !double && second() {
        levels.push(Segment {
            inserted: true,
            dashed: true,
            ..next
        });
    } else if dash && dashed {
        done.extend(levels.pop().filter(|level| !level.words.is_empty()));
    } else if matches!(c, '(' | '[') {
        levels.push(Segment {
            inserted: true,
            ..next
        });
    } else if matches!(c, ')' | ']') {
        if levels.len() > 1 {
            done.extend(levels.pop().filter(|level| !level.words.is_empty()));
        }
    } else if ends_sentence(c) {
        let ended = if empty {
            done.last_mut()
        } else {
            levels.last_mut()
        };
        if let Some(ended) = ended {
            ended.question |= c == '?';
            ended.exclaimed |= c == '!';
        }
        *sentences += 1;
        let sentence = *sentences;
        close(levels, done, Segment { sentence, ..next });
    } else if matches!(c, ',' | ';' | ':') || dash {
        let after_comma = c == ',' || dash;
        close(
            levels,
            done,
            Segment {
                after_comma,
                ..next
            },
        );
    }
}

pub fn split(tokens: &[Token], words: &[Word]) -> Vec<Clause> {
    let mut clauses: Vec<Clause> = Vec::new();
    let mut sentence = None;
    // The main clause of this sentence, a subordinate clause without its verb so far, and whether a
    // clause has come between.
    let mut main: Option<usize> = None;
    let mut open: Option<usize> = None;
    let mut between = false;
    // Whether the main clause has a verb so far.
    let mut whole = false;
    let mut before: Option<&Word> = None;
    let cut = segments(tokens, words);
    let pieces = cut
        .into_iter()
        .flat_map(|segment| coordinated(segment, words));
    for segment in pieces {
        if sentence != Some(segment.sentence) && !segment.inserted {
            sentence = Some(segment.sentence);
            (main, open, between, whole, before) = (None, None, false, false, None);
        }
        let opener = opener(&segment, before, words);
        let verb = has_verb(&segment.words, words);
        let sub = opener.is_some() && ends_in_verb(&segment.words, words)
            || infinitive_clause(&segment, words);
        let clause = Clause {
            words: segment.words,
            sub,
            question: segment.question,
            exclaimed: segment.exclaimed,
        };
        if segment.inserted {
            clauses.push(clause);
            continue;
        }
        before = clause.words.last().map(|&last| &words[last]);
        if !sub {
            let ends = clause
                .words
                .last()
                .is_some_and(|&last| can_be_finite(&words[last]));
            let to = match (open, main) {
                (Some(open), _) if between && ends => Some(open),
                (_, Some(main)) if !verb || between && !whole => Some(main),
                _ => None,
            };
            if open == to || verb {
                open = None;
            }
            if let Some(to) = to {
                whole |= verb && main == Some(to);
                clauses[to].words.extend(&clause.words);
                clauses[to].question |= clause.question;
                clauses[to].exclaimed |= clause.exclaimed;
                continue;
            }
        }
        let unfinished =
            !sub && !verb && opener.is_some_and(|opener| !BEFORE_PHRASES.contains(&opener));
        between = sub;
        if unfinished {
            open = Some(clauses.len());
        } else if !sub {
            main = Some(clauses.len());
            whole = verb;
        }
        clauses.push(Clause {
            sub: sub || unfinished,
            ..clause
        });
    }
    clauses
}

/// *Er kam und sie ging*: two clauses, when both sides have a verb.
fn coordinated(segment: Segment, words: &[Word]) -> Vec<Segment> {
    // Looked for once: a long list of nouns with *und* would be gone through again at each of them.
    let verb = |&at: &usize| can_be_finite(&words[at]);
    let first = segment.words.iter().position(verb);
    let last = segment.words.iter().rposition(verb).unwrap_or(0);
    let cut = (1..last).find(|&cut| {
        let word = |at: usize| &words[segment.words[at]];
        let shared = word(cut - 1).has(Class::Preposition) && word(cut + 1).has(Class::Preposition);
        COORDINATORS.contains(&text_of(word(cut)))
            // *mit und ohne Leine*: two prepositions with one noun stay together.
            && !shared
            && (first.is_some_and(|first| first < cut)
                // *…, nach Rom zurück und setzte sich*: the first half ends the clause before it.
                || segment.after_comma && only_finite(word(cut + 1)))
    });
    let Some(cut) = cut else {
        return vec![segment];
    };
    let (before, after) = segment.words.split_at(cut);
    let first = Segment {
        words: before.to_vec(),
        question: false,
        exclaimed: false,
        ..segment.clone()
    };
    let opens = text_of(&words[before[0]]);
    let sub = ends_in_verb(before, words)
        && (segment.inherits
            || SUBORDINATORS.contains(&opens)
            || segment.after_comma && RELATIVES.contains(&opens));
    let rest = Segment {
        words: after.to_vec(),
        after_comma: false,
        inherits: sub,
        ..segment
    };
    let mut out = vec![first];
    out.extend(coordinated(rest, words));
    out
}
