//! Which forms of a word its sentence allows. The other modules say which word it is; its spelling can
//! still be several forms of that word. Here article, preposition, subject and the rules that were found
//! leave out the forms that cannot stand there. What nothing decides stays open, and the learner reads
//! that it is open.
use crate::{
    analyses::{ANY_CASE, Class, Form, GEN, NOM, PLUR, Reading, SING, cells},
    choose::{COPULAS, preposition},
    clauses::{COORDINATORS, Clause, finite_verb, text_of},
    lexicon::Lexicon,
    read::{Extra, Word},
    verbs::{MODALS, object_cases, only_dative},
};

const TELLS: u8 = 1;
const COMMANDS: u8 = 2;
const INFINITIVE: u8 = 4;
const PARTICIPLE: u8 = 8;

#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    /// Of any other word: case and number, as [`cells`] has them.
    cells: u8,
    /// Of a verb: who does it.
    person: u8,
    number: u8,
    /// Of a verb: whether it says something, commands, or stands beside another verb.
    verb: u8,
}

impl Default for Allowed {
    fn default() -> Self {
        Self {
            cells: cells(ANY_CASE, SING | PLUR),
            person: 7,
            number: SING | PLUR,
            verb: TELLS | COMMANDS | INFINITIVE | PARTICIPLE,
        }
    }
}

impl Allowed {
    pub fn plural(self) -> bool {
        self.cells & cells(ANY_CASE, SING) == 0
    }

    fn fits(self, class: Class, form: &Form) -> bool {
        if class != Class::Verb {
            return form.cells() & self.cells != 0;
        }
        let kind = match form {
            Form {
                imperative: true, ..
            } => COMMANDS,
            Form { finite: true, .. } => TELLS,
            Form {
                infinitive: true, ..
            } => INFINITIVE,
            _ => PARTICIPLE,
        };
        kind & self.verb != 0
            && (kind != TELLS || form.person & self.person != 0 && form.number & self.number != 0)
    }

    /// The codes of a reading that the sentence allows. None: it stands there in another way than this
    /// module knows, and then nothing is said about its form.
    pub fn codes(self, reading: &Reading) -> Vec<&str> {
        let codes: Vec<&str> = reading.line.codes().collect();
        if codes.len() != reading.forms().len() {
            return codes;
        }
        let all = codes.iter().copied().zip(reading.forms());
        let fits = all.filter(|(_, form)| self.fits(reading.line.kind, form));
        let codes: Vec<&str> = fits.map(|(code, _)| code).collect();
        // *ich freue*: where it is spelled like the present, nobody reads a Konjunktiv I.
        let present = |code: &str| {
            let who = code.strip_prefix("pk");
            who.is_some_and(|who| codes.iter().any(|one| one.strip_prefix("pi") == Some(who)))
        };
        codes
            .iter()
            .copied()
            .filter(|code| !present(code))
            .collect()
    }
}

/// A noun or a pronoun of a clause.
struct Part {
    at: usize,
    forms: Vec<Form>,
    governed: bool,
    /// After *als* or *wie* it is neither subject nor object.
    compared: bool,
}

impl Part {
    fn only_subject(&self) -> bool {
        self.forms.iter().all(|form| form.case == NOM)
    }

    /// The forms of the verb that it can be the subject of.
    fn subject_of<'a>(&'a self, verb: &'a [Form]) -> impl Iterator<Item = (&'a Form, &'a Form)> {
        let forms = self.forms.iter().filter(|form| form.case & NOM != 0);
        let forms = forms.filter(|_| !self.governed && !self.compared);
        forms.flat_map(move |own| {
            let agrees = |v: &&Form| v.person & own.person != 0 && v.number & own.number != 0;
            verb.iter().filter(agrees).map(move |v| (own, v))
        })
    }

    fn can_be_subject(&self, verb: &[Form]) -> bool {
        self.subject_of(verb).next().is_some()
    }
}

/// Whether the words before `place` that belong to it begin after *als* or *wie*.
fn compared(words: &[Word], clause: &Clause, place: usize) -> bool {
    let mut before = clause.words[..place].iter().enumerate().rev();
    let lead = before.find(|&(_, &at)| {
        let word = &words[at];
        !word.leads && !word.has(Class::Adjective)
    });
    lead.is_some_and(|(at, &word)| {
        matches!(text_of(&words[word]), "als" | "wie") && !(at == 0 && clause.sub)
    })
}

/// Whether the phrase of the noun at `place` stands right after another noun or a name: *die Tür der Kellner*.
fn after_noun(words: &[Word], clause: &Clause, place: usize) -> bool {
    let mut before = clause.words[..place].iter().rev().map(|&at| &words[at]);
    let lead = before.find(|word| !word.leads && !word.has(Class::Adjective));
    lead.is_some_and(|word| {
        let head = word.head();
        word.goes_on
            && (head.is_empty() || !word.names.is_empty() || head.iter().any(|r| r.is(Class::Noun)))
    })
}

/// *Er kocht am liebsten Fisch*: the *am* belongs to the superlative, as far as one can see.
fn after_superlative(words: &[Word], clause: &Clause, place: usize) -> bool {
    let Some([am, most]) = place.checked_sub(2).map(|from| &clause.words[from..place]) else {
        return false;
    };
    let mut readings = words[*most].readings.iter();
    text_of(&words[*am]) == "am"
        && readings.any(|r| r.line.codes().any(|code| code.starts_with("sup")))
}

/// *zwei frische Brötchen*: a number stands before the noun, alone or with what describes it.
fn counted(words: &[Word], clause: &Clause, place: usize) -> bool {
    let before = clause.words[..place].iter().rev().map(|&at| &words[at]);
    let mut before = before.take_while(|word| word.goes_on);
    let number = |word: &Word| word.readings.first().is_some_and(Reading::counts);
    let lead = before.find(|word| number(word) || !word.has(Class::Adjective));
    lead.is_some_and(|word| number(word) && !matches!(text_of(word), "eins" | "null"))
}

fn part(words: &[Word], clause: &Clause, place: usize) -> Option<Part> {
    let at = clause.words[place];
    let word = &words[at];
    let of = |class: Class| {
        let readings = word.head().iter().filter(move |r| r.is(class));
        readings.flat_map(|r| r.forms().iter().copied())
    };
    if let Some(phrase) = word.phrase {
        let apart = after_superlative(words, clause, place);
        let mut forms: Vec<Form> = if apart {
            of(Class::Noun).collect()
        } else {
            let fits = |form: Form| form.within(phrase.cells);
            of(Class::Noun).flat_map(fits).collect()
        };
        let governed = phrase.governed && !apart;
        let bare = !governed && (apart || phrase.article.is_none());
        let described = place > 0 && words[clause.words[place - 1]].has(Class::Adjective);
        // *der Preis frischer Milch*: without a word that shows it, a genitive cannot stand alone.
        if bare && !described && forms.iter().any(|form| form.case != GEN) {
            forms.retain(|form| form.case != GEN);
        }
        // *Der Kellner bringt*: a genitive plural follows the noun it belongs to.
        if !governed
            && phrase.article.is_some()
            && forms.iter().any(|form| form.case & NOM != 0)
            && !after_noun(words, clause, place)
        {
            forms.retain(|form| form.case != GEN);
        }
        // *zwei Brötchen*, but *acht Uhr*: a measure may have no plural here.
        if counted(words, clause, place) && forms.iter().any(|form| form.number & PLUR != 0) {
            forms.retain(|form| form.number & PLUR != 0);
            forms.iter_mut().for_each(|form| form.number = PLUR);
        }
        return Some(Part {
            at,
            forms,
            governed,
            compared: compared(words, clause, place),
        });
    }
    if !word.has(Class::Pronoun) && word.head().iter().any(|r| r.is(Class::Noun)) {
        // *in Französisch*: the dictionary lists only a nominative, which does not go with what is before it.
        return Some(Part {
            at,
            forms: Vec::new(),
            governed: true,
            compared: false,
        });
    }
    if !word.has(Class::Pronoun) || word.has(Class::Article) {
        return None;
    }
    let before = place
        .checked_sub(1)
        .map(|before| &words[clause.words[before]]);
    let before = before.filter(|word| word.has(Class::Preposition));
    let governed = before.is_some() && object_cases(words, clause, place) == 0;
    let asked = before
        .filter(|_| governed)
        .and_then(preposition)
        .unwrap_or(ANY_CASE);
    let forms = of(Class::Pronoun).filter(|form| form.case & asked != 0);
    Some(Part {
        at,
        forms: forms.collect(),
        governed,
        compared: compared(words, clause, place),
    })
}

fn in_rule(extras: &[Extra], names: &[&str], word: &Word) -> bool {
    extras.iter().any(|extra| {
        let name = extra.item.as_str().strip_prefix("de:rule/");
        name.is_some_and(|name| names.contains(&name))
            && word.places.iter().all(|place| extra.places.contains(place))
    })
}

/// A verb beside the finite one is an infinitive or a participle; the rule it belongs to says which.
fn beside(words: &[Word], at: usize, finite: Option<usize>, extras: &[Extra]) -> u8 {
    let word = &words[at];
    let modal = finite.is_some_and(|verb| {
        let mut readings = words[verb].readings.iter();
        readings.any(|r| MODALS.contains(&r.line.lemma()))
    });
    if in_rule(extras, &["perfect", "passive", "state-passive"], word) {
        PARTICIPLE
    } else if modal || in_rule(extras, &["future", "zu-infinitive"], word) {
        INFINITIVE
    } else {
        INFINITIVE | PARTICIPLE
    }
}

/// The forms of the finite verb that say something, without a Konjunktiv I that is spelled the same.
fn telling(word: &Word) -> Vec<Form> {
    let mut forms = Vec::new();
    for reading in word.readings.iter().filter(|r| r.is(Class::Verb)) {
        let codes = Allowed {
            verb: TELLS,
            ..Allowed::default()
        }
        .codes(reading);
        let all = reading.line.codes().zip(reading.forms());
        forms.extend(
            all.filter(|(code, _)| codes.contains(code))
                .map(|(_, form)| *form),
        );
    }
    forms
}

/// How sure it is that a name does what the verb of one person says.
#[derive(Clone, Copy, PartialEq)]
enum Named {
    No,
    Perhaps,
    Does,
}

/// *Mia hatte Angst*, *Dann zog Mia ihre Jacke an*: a name before everything else that could do it does it. In *Das Bild
/// malte Mia* it may, and in *Mia gefällt das Bild* the verb has a dative and nothing says who does it.
fn named(
    words: &[Word],
    clause: &Clause,
    verb: usize,
    parts: &[Part],
    lexicon: &Lexicon<'_>,
) -> Result<Named, String> {
    let one = telling(&words[verb])
        .iter()
        .any(|form| form.person == 4 && form.number & SING != 0);
    let noun = |word: &Word| word.head().iter().any(|r| r.is(Class::Noun));
    let does = |place: usize| {
        let word = &words[clause.words[place]];
        let near = |place: Option<usize>| place.and_then(|place| clause.words.get(place));
        let before = near(place.checked_sub(1)).map(|&at| &words[at]);
        let before = before.filter(|word| word.goes_on);
        let next = near(Some(place + 1)).map(|&at| &words[at]);
        // *mit Mia*, *meine Freundin Mia*, *Mias Jacke*, *Mia, kommt deine Mutter?*
        let free = before.is_none_or(|before| {
            !before.has(Class::Preposition)
                && !noun(before)
                && before.names.is_empty()
                && !matches!(text_of(before), "als" | "wie")
        });
        let owner = word.folded.ends_with('s') && next.is_some_and(noun);
        !word.names.is_empty() && free && !owner && (word.goes_on || next.is_none())
    };
    let Some(place) = (0..clause.words.len())
        .find(|&place| does(place))
        .filter(|_| one)
    else {
        return Ok(Named::No);
    };
    let name = clause.words[place];
    let mut others = parts.iter().filter(|p| !p.governed && !p.compared);
    let first = others.all(|part| part.at >= name);
    if first && !only_dative(&words[verb], lexicon)? {
        Ok(Named::Does)
    } else {
        Ok(Named::Perhaps)
    }
}

/// Says of every word which of its forms can stand in its clause.
pub fn narrow(
    words: &mut [Word],
    clauses: &[Clause],
    extras: &[Extra],
    lexicon: &Lexicon<'_>,
) -> Result<(), String> {
    for clause in clauses {
        let verb = finite_verb(words, clause);
        for &at in clause.words.iter().filter(|&&at| Some(at) != verb) {
            if words[at].has(Class::Verb) {
                words[at].allowed.verb = beside(words, at, verb, extras);
            }
        }
        let parts: Vec<Part> = (0..clause.words.len())
            .filter_map(|place| part(words, clause, place))
            .collect();
        for part in &parts {
            let own = part.forms.iter().fold(0, |all, form| all | form.cells());
            words[part.at].allowed.cells = own;
        }
        if let Some(verb) = verb {
            let named = named(words, clause, verb, &parts, lexicon)?;
            subject(words, clause, verb, &parts, named, extras);
        }
        for part in &parts {
            // *die Karten*: that the article is a plural decides how other languages say it.
            let cells = words[part.at].allowed.cells;
            if let Some(article) = words[part.at].phrase.and_then(|phrase| phrase.article) {
                words[article].allowed.cells = cells;
            }
        }
    }
    Ok(())
}

/// Whether somebody is told to do it: *Öffne die Tür.*
fn commands(words: &[Word], clause: &Clause, verb: usize, parts: &[Part], tells: &[Form]) -> bool {
    let mut forms = words[verb].readings.iter().flat_map(|r| r.forms());
    let after = clause.words.get(1);
    let subject = |part: &Part| {
        let beside = Some(&part.at) == after && words[part.at].has(Class::Pronoun);
        (part.only_subject() || beside && !clause.exclaimed) && part.can_be_subject(tells)
    };
    forms.any(|form| form.imperative)
        && clause.words[0] == verb
        && !clause.sub
        && !clause.question
        && !parts.iter().any(subject)
}

/// *Bitte nicht rauchen!*: an infinitive at the end tells everybody what to do. `opens`: no clause before it can
/// have the subject.
fn tells_everybody(words: &[Word], clause: &Clause, verb: usize, opens: bool) -> bool {
    let somebody = |word: &Word| {
        let mut readings = word.readings.iter();
        !word.names.is_empty()
            || word.has(Class::Pronoun)
            || word.has(Class::Article) && !word.leads
            || word.capital() && word.head().is_empty()
            || readings.any(|r| r.class().starts_with("num"))
    };
    let mut forms = words[verb].readings.iter().flat_map(|r| r.forms());
    opens
        && !clause.sub
        && clause.words.len() > 1
        && clause.words.last() == Some(&verb)
        // *Der Lehrer und der Schüler kommen*: two make a plural.
        && !clause.words.iter().any(|&at| COORDINATORS.contains(&text_of(&words[at])))
        && forms.any(|form| form.infinitive)
        && !clause.words.iter().any(|&at| somebody(&words[at]))
}

/// The verb and its subject agree, and nothing else in the clause is a subject.
fn subject(
    words: &mut [Word],
    clause: &Clause,
    verb: usize,
    parts: &[Part],
    named: Named,
    extras: &[Extra],
) {
    let tells = telling(&words[verb]);
    let start = words[verb].token.start;
    let dropped = extras.iter().any(|extra| extra.places == [(start, start)]);
    let told = !dropped && commands(words, clause, verb, parts, &tells);
    let all: Vec<&Part> = parts.iter().filter(|p| p.can_be_subject(&tells)).collect();
    let mut sure: Vec<&Part> = all.iter().copied().filter(|p| p.only_subject()).collect();
    // *Ich lerne Deutsch*: the dictionary lists only a nominative of some nouns, but *ich* is the subject.
    let pronoun = |part: &&Part| words[part.at].phrase.is_none();
    if sure.iter().any(pronoun) {
        sure.retain(pronoun);
    }
    let named = if told || dropped || !sure.is_empty() {
        Named::No
    } else {
        named
    };
    let subjects = if sure.is_empty() { &all } else { &sure };
    let opens = clause.words[0].checked_sub(1);
    let opens = opens.is_none_or(|before| words[before].sentence != words[verb].sentence);
    let everybody =
        !told && !dropped && all.is_empty() && tells_everybody(words, clause, verb, opens);
    let mut pairs = clause.words.windows(2);
    let after_zu = pairs.any(|pair| pair[1] == verb && text_of(&words[pair[0]]) == "zu");
    let allowed = &mut words[verb].allowed;
    allowed.verb = if told {
        COMMANDS
    } else if everybody || after_zu {
        INFINITIVE
    } else if dropped || named == Named::Does || !subjects.is_empty() || clause.sub {
        TELLS
    } else {
        TELLS | COMMANDS
    };
    // *Bitte mach das Licht aus*: *ich* and *du* are said, unless a clause before has them.
    if opens && !dropped && subjects.is_empty() {
        allowed.person = 4;
    }
    if dropped {
        (allowed.person, allowed.number) = (1, SING);
    } else if named == Named::Does {
        (allowed.person, allowed.number) = (4, SING);
    } else if !told && !subjects.is_empty() {
        let agreeing = subjects.iter().flat_map(|part| part.subject_of(&tells));
        let who = agreeing.fold((0, 0), |all, (_, v)| (all.0 | v.person, all.1 | v.number));
        (allowed.person, allowed.number) = who;
    }

    let copula = words[verb].readings.iter().any(|r| {
        let lemma = r.line.lemma();
        COPULAS.contains(&lemma) || lemma == "heißen"
    });
    let joined = clause.words[1..]
        .iter()
        .any(|&at| COORDINATORS.contains(&text_of(&words[at])));
    let found = told || dropped || named == Named::Does || !sure.is_empty();
    for part in parts.iter().filter(|part| !part.governed && !part.compared) {
        let is_subject = sure.iter().any(|one| one.at == part.at);
        let fits = part.can_be_subject(&tells);
        let other = found && !is_subject || !fits && !joined && !tells.is_empty();
        let agreeing = part.subject_of(&tells);
        let numbers = agreeing.fold(0, |all, (own, v)| all | own.number & v.number);
        let allowed = &mut words[part.at].allowed;
        if other && !copula {
            allowed.cells &= !cells(NOM, SING | PLUR);
        } else if fits && !joined && !copula {
            allowed.cells &= !cells(NOM, !numbers);
        }
    }
    // *Dass er lügt, ärgert sie*, *Jeder weiß das*: the subject can also be a clause, a word that is
    // listed as an article only, or a name that no dictionary has.
    let hidden = named == Named::Perhaps
        || clause.words[0] == verb && !clause.question
        || clause.words.iter().any(|&at| {
            let word = &words[at];
            word.has(Class::Article) && !word.leads || word.capital() && word.head().is_empty()
        });
    if let [only] = all[..]
        && !found
        && !hidden
        && !joined
    {
        let numbers = only.subject_of(&tells);
        let numbers = numbers.fold(0, |all, (own, v)| all | own.number & v.number);
        words[only.at].allowed.cells = cells(NOM, numbers);
    }
}
