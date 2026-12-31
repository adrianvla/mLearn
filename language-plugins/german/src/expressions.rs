//! Fixed expressions with gaps: *eine Entscheidung treffen*, *auf jemanden warten*, *sich freuen
//! auf*. An expression is named only if its words belong together as they do in the dictionary. The
//! single words are right anyway, and a line beside them that is false does harm.
use crate::{
    analyses::{ACC, Class, DAT, GEN, NOM, PLUR, Reading, SING},
    choose::{governs, holds_article},
    clauses::{Clause, finite_verb, text_of},
    lexicon::{Lexicon, Pattern, Piece, fold, work},
    links,
    read::{Extra, Word, places_of},
    verbs::object_cases,
};

const PREPOSITIONS: [&str; 16] = [
    "an", "auf", "aus", "bei", "durch", "für", "gegen", "in", "mit", "nach", "über", "um", "unter",
    "von", "vor", "zu",
];
/// Each with its subject, and the number of a command it goes with. *willste* ends in *du*.
const REFLEXIVE: [(&str, &[&str], u8); 6] = [
    ("mich", &["ich"], 0),
    ("mir", &["ich"], 0),
    ("dich", &["du", "e"], SING),
    ("dir", &["du", "e"], SING),
    ("uns", &["wir"], 0),
    ("euch", &["ihr"], PLUR),
];
/// Beside another verb these only help it: *Kannst du mir mal helfen?*
const HELPERS: [&str; 10] = [
    "haben", "sein", "werden", "können", "müssen", "sollen", "wollen", "dürfen", "mögen", "lassen",
];
/// With a preposition alone these nearly always just go somewhere: *Ich komme zu dir* is not *zu etwas
/// kommen*.
const GOING: [&str; 2] = ["kommen", "gehen"];
/// These stand for no person: *jemanden* is not *das*.
const THINGS: [&str; 7] = ["es", "das", "dies", "was", "alles", "nichts", "etwas"];
/// How many times a clause can have one verb: *Er hat Recht gehabt*. More are no sentence.
const MOST_VERBS: usize = 3;
/// How far after a gap an expression goes on: *an dem alten Haus vorbei*.
const GAP: usize = 7;

/// The basic forms that expressions are looked up by. A preposition goes with too much to be one: *mit
/// etwas haben*.
fn anchors(word: &Word) -> Vec<&str> {
    let mut lemmas: Vec<&str> = Vec::new();
    for reading in &word.readings {
        let lemma = reading.line.folded_lemma();
        // *an seiner Seite* has nothing of the verb in *an sein*.
        let possessive = reading.is(Class::Article) && lemma == "sein";
        if !reading.is(Class::Preposition) && !possessive && !lemmas.contains(&lemma) {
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
pub fn names(word: &Word) -> Vec<&str> {
    let text = text_of(word);
    let mut names: Vec<&str> = Vec::new();
    names.extend(preposition_in(text));
    if REFLEXIVE.iter().any(|(own, ..)| *own == text) {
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

/// A clause as the expressions see it. Places are positions in the clause.
struct View<'a> {
    words: &'a [Word],
    clause: &'a Clause,
    names: Vec<&'a [&'a str]>,
    finite: Option<usize>,
    /// The number of those who are told to do something: *Lass dich nicht so gehen*.
    told: u8,
    /// The cases each word can have as subject or object.
    cases: Vec<u8>,
}

impl<'a> View<'a> {
    fn new(words: &'a [Word], names: &'a [Vec<&'a str>], clause: &'a Clause) -> Self {
        let finite = finite_verb(words, clause);
        let finite = finite.and_then(|verb| clause.words.iter().position(|&at| at == verb));
        let first = finite.filter(|&place| place == 0 && !clause.sub);
        let told = first.map_or(0, |place| {
            let readings = words[clause.words[place]].readings.iter();
            let commands = readings.flat_map(|r| r.forms()).filter(|f| f.imperative);
            commands.fold(0, |all, form| all | form.number)
        });
        Self {
            words,
            clause,
            names: clause.words.iter().map(|&at| &names[at][..]).collect(),
            finite,
            told,
            cases: (0..clause.words.len())
                .map(|place| object_cases(words, clause, place))
                .collect(),
        }
    }

    fn len(&self) -> usize {
        self.clause.words.len()
    }

    fn word(&self, place: usize) -> &Word {
        &self.words[self.clause.words[place]]
    }

    /// The place after this one, with no comma between.
    fn next(&self, place: usize) -> Option<usize> {
        (place + 1 < self.len() && self.word(place).goes_on).then_some(place + 1)
    }

    /// Whether every word of the expression is somewhere in the clause. Most expressions end here.
    fn has_words(&self, pattern: &Pattern) -> bool {
        let there = |name: &str| self.names.iter().any(|names| names.contains(&name));
        pattern.pieces.iter().all(|piece| match piece {
            Piece::Word { text, lemma, .. } => there(lemma) || there(text),
            Piece::Reflexive => there("sich"),
            _ => true,
        })
    }

    /// *mich* with *ich*, *uns* with *wir*: *Lass uns gehen* and *Komm zu mir* have none.
    fn reflexive(&self, place: usize) -> bool {
        let text = text_of(self.word(place));
        if text == "sich" {
            return true;
        }
        let own = REFLEXIVE.iter().find(|(own, ..)| *own == text);
        own.is_some_and(|&(_, subjects, number)| {
            let mut texts = (0..self.len()).map(|place| text_of(self.word(place)));
            self.told & number != 0 || texts.any(|text| subjects.contains(&text))
        })
    }

    /// *sich auf die Bank setzen* is another verb than *auf etwas setzen*. A *sich* after a preposition is none of the verb.
    fn has_sich(&self) -> bool {
        (0..self.len()).any(|place| {
            let before = place.checked_sub(1).map(|before| self.word(before));
            self.reflexive(place) && !before.is_some_and(|word| word.has(Class::Preposition))
        })
    }

    /// Whether the word is this word of the expression. `free`: no preposition before it fixes its form.
    fn fits(&self, place: usize, piece: &Piece, free: bool) -> bool {
        let Piece::Word {
            text,
            lemma,
            class,
            inflects,
        } = piece
        else {
            return false;
        };
        let word = self.word(place);
        let exact = text_of(word) == text || text == "es" && self.is_es(place);
        let same = |class: Class| {
            let mut readings = word.readings.iter().filter(|r| r.is(class));
            readings.any(|r| r.line.folded_lemma() == lemma)
        };
        match class {
            Class::Noun => {
                // *Du hast recht* is written small, but *Ich habe recht viel Zeit* is something else.
                let small = || {
                    let next = self.next(place).map(|next| self.word(next));
                    free && next.is_none_or(|next| next.readings.iter().all(|r| r.is(Class::Verb)))
                };
                exact && (word.has(Class::Noun) || word.readings.is_empty() || small())
                    || free && same(Class::Noun)
            }
            Class::Verb => exact && word.has(Class::Verb),
            // *zum ersten Mal*; but *guten Morgen* is only said like this.
            _ if *inflects => exact || free && !text.ends_with("en") && same(*class),
            _ => {
                exact
                    && (word.readings.is_empty()
                        || !word.readings.iter().all(|r| r.is(Class::Noun)))
            }
        }
    }

    /// Whether the word is this preposition with something it governs: *auf ihn*, *darauf*.
    fn governing(&self, place: usize, preposition: &str, person: bool) -> bool {
        let word = self.word(place);
        let text = text_of(word);
        let inside = preposition_in(text) == Some(preposition);
        // *bis zum 15. Juni*: after *bis* it says how far, and no verb asks for it.
        let bis = |before: usize| self.word(before).goes_on && text_of(self.word(before)) == "bis";
        if place.checked_sub(1).is_some_and(bis) {
            return false;
        }
        if text == preposition && word.has(Class::Preposition) || inside && holds_article(text) {
            let filler = self.next(place).map(|next| text_of(self.word(next)));
            return filler != Some("sich") && governs(self.words, self.clause, place);
        }
        inside && !person && text.starts_with(['d', 'w'])
    }

    /// The words of one phrase of the expression, side by side from `start` on: *in den Griff*, *eine
    /// schwere Entscheidung*. Only an open place lets other words in.
    fn run(&self, pieces: &[Piece], start: usize) -> Option<Vec<usize>> {
        let free = !pieces.first().is_some_and(Piece::preposition);
        let mut used: Vec<usize> = Vec::new();
        let mut here = Some(start);
        let mut n = 0;
        while let Some(piece) = pieces.get(n) {
            let place = here?;
            let after = pieces.get(n + 1);
            match piece {
                Piece::Word { text, .. }
                    if piece.preposition()
                        && (after.is_none() && n == 0
                            || matches!(after, Some(Piece::Open { .. }))) =>
                {
                    let person = matches!(after, Some(Piece::Open { person: true, .. }));
                    if !self.governing(place, text, person) {
                        return None;
                    }
                    used.push(place);
                    n += 1;
                    let Some(then) = pieces.get(n + 1) else {
                        return Some(used);
                    };
                    let mut later = place + 1..self.len().min(place + GAP);
                    here = later.find(|&place| self.fits(place, then, free));
                }
                Piece::Word { class, .. } => {
                    if !self.fits(place, piece, free) {
                        // *eine schwere Entscheidung*
                        let inserted = *class == Class::Noun
                            && free
                            && place > start
                            && self.word(place).has(Class::Adjective);
                        if !inserted {
                            return None;
                        }
                        here = self.next(place);
                        continue;
                    }
                    used.push(place);
                    here = self.next(place);
                }
                Piece::Article { definite } => {
                    let word = self.word(place);
                    let the = word.readings.iter().any(|r| r.line.lemma() == "der");
                    if word.has(Class::Article) && (the || !definite) {
                        used.push(place);
                        here = self.next(place);
                    } else if *definite || !free {
                        return None;
                    }
                }
                Piece::Reflexive => {
                    if !self.reflexive(place) {
                        return None;
                    }
                    used.push(place);
                    here = self.next(place);
                }
                Piece::Possessive => {
                    let own = ["mein", "dein", "sein", "ihr", "unser", "euer"];
                    let mut readings = self.word(place).readings.iter();
                    if !readings.any(|r| r.is(Class::Article) && own.contains(&r.line.lemma())) {
                        return None;
                    }
                    used.push(place);
                    here = self.next(place);
                }
                Piece::Open { .. } | Piece::Words => {
                    if let Some(then) = after {
                        let mut later = place + 1..self.len().min(place + 2 * GAP);
                        here = later.find(|&place| self.fits(place, then, free));
                    }
                }
            }
            n += 1;
        }
        Some(used)
    }

    /// Whether the noun phrase at `place` is an object by itself: *Recht haben* is not *ein Recht
    /// haben*, and *einen Stich haben* is not *im Stich*.
    fn stands_free(&self, place: usize, bare: bool) -> bool {
        let mut place = place;
        let mut led = false;
        while let Some(before) = place.checked_sub(1).filter(|&p| self.word(p).goes_on) {
            let word = self.word(before);
            if word.has(Class::Preposition) || holds_article(text_of(word)) {
                return false;
            }
            // *acht Eier haben* is meant as it is said.
            if bare && word.readings.first().is_some_and(Reading::counts) {
                return false;
            }
            if led || !word.has(Class::Article) && !word.has(Class::Adjective) {
                break;
            }
            led = word.has(Class::Article);
            if led && bare && !word.readings.iter().any(|r| r.line.lemma() == "kein") {
                return false;
            }
            place = before;
        }
        true
    }

    /// *Sie hat einen Vogel, der sprechen kann*: a relative clause tells about a thing that somebody has.
    fn described(&self, place: usize) -> bool {
        let at = self.clause.words[place];
        let relative = |word: &Word| {
            let mut readings = word.readings.iter();
            readings.any(|r| r.is(Class::Pronoun) && r.line.mark() == Some("rel"))
        };
        let next = self.words.get(at + 1);
        !self.words[at].goes_on
            && next.is_some_and(|next| next.sentence == self.words[at].sentence && relative(next))
    }

    /// Whether something else in the clause fills an open place of the expression.
    fn filled(&self, case: u8, person: bool, used: &[usize]) -> bool {
        let others = || (0..self.len()).filter(|place| !used.contains(place));
        let several = others().filter(|&place| self.cases[place] != 0).count() > 1;
        others().any(|place| {
            let cases = self.cases[place];
            let sure =
                cases == case || case == ACC && several || case != ACC && cases & (NOM | ACC) == 0;
            cases & case != 0 && sure && !(person && THINGS.contains(&text_of(self.word(place))))
        })
    }

    /// Whether the verb at `place` only helps another verb, which is none of the expression.
    fn helps(&self, place: usize, used: &[usize]) -> bool {
        (0..self.len()).any(|other| {
            let forms = self.word(other).readings.first();
            let forms = forms.filter(|r| r.is(Class::Verb)).map(|r| r.forms());
            other != place
                && !used.contains(&other)
                && self.finite != Some(other)
                && forms.is_some_and(|forms| forms.iter().any(|f| f.infinitive || f.participle))
        })
    }

    /// The words of the expression around its verb at `verb`, each phrase whole, the phrases in any
    /// order.
    fn around(&self, phrases: &[&[Piece]], verb: usize, has: bool) -> Option<Vec<usize>> {
        let mut used = vec![verb];
        let open = |phrase: &&&[Piece]| matches!(phrase, [Piece::Open { .. }]);
        for phrase in phrases.iter().filter(|phrase| !open(phrase)) {
            let object = phrase.iter().any(Piece::noun) && !phrase[0].preposition();
            let bare = matches!(phrase[0], Piece::Word { .. });
            let found = (0..self.len()).find_map(|start| {
                let run = self.run(phrase, start)?;
                let apart = !run.iter().any(|place| used.contains(place));
                let a_thing = has
                    && matches!(phrase[0], Piece::Article { definite: false })
                    && self.described(run[run.len() - 1]);
                (apart && !a_thing && (!object || self.stands_free(run[0], bare))).then_some(run)
            });
            used.extend(found?);
        }
        for phrase in phrases.iter().filter(open) {
            if let [Piece::Open { case, person }] = phrase
                && !self.filled(*case, *person, &used)
            {
                return None;
            }
        }
        Some(used)
    }

    /// The places of the expression in the clause, if it is there.
    fn find(&self, pattern: &Pattern) -> Option<Vec<usize>> {
        let pieces = &pattern.pieces[..];
        let whole = || (0..self.len()).find_map(|start| self.run(pieces, start));
        let Some((at, text, lemma)) = pattern.verb() else {
            // *Äpfel und Birnen*: two plurals are usually just two things.
            if let [one, Piece::Word { text, .. }, other] = pieces
                && text == "und"
                && one.plural()
                && other.plural()
            {
                return None;
            }
            // *Na, altes Haus!* is a greeting, *mein altes Haus* is a house.
            return whole().filter(|used| {
                let before = used[0].checked_sub(1).filter(|&p| self.word(p).goes_on);
                let texts = used.iter().zip(pieces);
                !pattern.greeting
                    || before.is_none_or(|before| !self.word(before).has(Class::Article))
                        && texts.into_iter().all(|(&place, piece)| {
                            matches!(piece, Piece::Word { text, .. } if text_of(self.word(place)) == text)
                        })
            });
        };
        let is_verb = |place: usize| {
            let readings = &self.word(place).readings;
            !readings.first().is_some_and(|r| r.is(Class::Noun))
                && readings
                    .iter()
                    .any(|r| r.is(Class::Verb) && r.line.folded_lemma() == lemma)
        };
        if text != lemma {
            // *es gibt*, *gab es*; any other expression with a finite verb is said word for word.
            if let [Piece::Word { text: es, .. }, _] = pieces
                && es == "es"
                && text.ends_with('t')
            {
                return self.next_to_es(is_verb);
            }
            return whole();
        }
        if GOING.contains(&lemma)
            && let [first, Piece::Open { .. }, _] = pieces
            && first.preposition()
        {
            return None;
        }
        let helper = HELPERS.contains(&lemma);
        let small = pieces.iter().enumerate().all(|(n, piece)| {
            let content = [Class::Noun, Class::Verb];
            n == at
                || matches!(piece, Piece::Word { class, inflects, .. }
                    if !inflects && !content.contains(class))
        });
        if helper && small {
            // *Da ist er* is not *da sein*.
            return whole().filter(|_| !matches!(pieces, [first, _] if first.preposition()));
        }
        let only_verb = pieces.iter().enumerate().all(|(n, piece)| {
            n == at || piece.preposition() || matches!(piece, Piece::Open { .. })
        });
        if only_verb && self.has_sich() {
            return None;
        }
        let phrases = pattern.phrases(at);
        let mut verbs = (0..self.len()).rev().filter(|&place| is_verb(place));
        verbs.by_ref().take(MOST_VERBS).find_map(|verb| {
            let used = self.around(&phrases, verb, lemma == "haben")?;
            if helper && self.helps(verb, &used) {
                return None;
            }
            // *Ich hätte gern einen Kaffee* is a wish.
            let mut finite = self.word(verb).readings.iter().filter(|r| r.finite());
            let would = |code: &str| code.starts_with("tk");
            let wish = lemma == "haben"
                && self.finite == Some(verb)
                && finite.all(|r| r.line.codes().all(would))
                && used
                    .iter()
                    .any(|&place| text_of(self.word(place)) == "gern");
            (!wish).then_some(used)
        })
    }

    /// *es*, also as *'s* in *gibt's*.
    fn is_es(&self, place: usize) -> bool {
        self.word(place)
            .readings
            .iter()
            .any(|r| r.line.lemma() == "es")
    }

    fn next_to_es(&self, is_verb: impl Fn(usize) -> bool) -> Option<Vec<usize>> {
        let es = |place: usize| self.is_es(place);
        (1..self.len()).find_map(|place| {
            let pair = [place - 1, place];
            let there = is_verb(pair[0]) && es(pair[1]) || es(pair[0]) && is_verb(pair[1]);
            (there && self.word(pair[0]).goes_on).then(|| pair.to_vec())
        })
    }
}

/// An expression in a clause, with the places of its words.
struct Match {
    used: Vec<usize>,
    /// How many of its words stand in the text as they do in its name, and how few others the name has.
    exact: (usize, std::cmp::Reverse<usize>),
    extra: Extra,
}

/// `names`: what [`names`] says of each word.
pub fn find(
    words: &[Word],
    names: &[Vec<&str>],
    clauses: &[Clause],
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Extra>, String> {
    let mut out: Vec<Extra> = Vec::new();
    for clause in clauses.iter().filter(|clause| clause.words.len() > 1) {
        let mut found: Vec<Match> = Vec::new();
        let mut looked_up: Vec<&str> = Vec::new();
        let mut view: Option<View<'_>> = None;
        for &anchor in &clause.words {
            for lemma in anchors(&words[anchor]) {
                if looked_up.contains(&lemma) {
                    continue;
                }
                looked_up.push(lemma);
                let patterns = lexicon.patterns(lemma)?;
                lexicon.work(work::MATCH * (patterns.len() * clause.words.len() / 64))?;
                if patterns.is_empty() {
                    continue;
                }
                let view = view.get_or_insert_with(|| View::new(words, names, clause));
                for pattern in patterns.iter() {
                    if !pattern.several() || !view.has_words(pattern) {
                        continue;
                    }
                    lexicon.work(work::CANDIDATE * (1 + clause.words.len() / 16))?;
                    let Some(mut used) = view.find(pattern) else {
                        continue;
                    };
                    used.sort_unstable();
                    let places: Vec<usize> = used.iter().map(|&p| clause.words[p]).collect();
                    let mut hints = vec![links::expression_hint(&pattern.name, lemma)];
                    if pattern.can_be_literal() {
                        hints.push(links::doubt_hint(&pattern.name));
                    }
                    let extra = Extra {
                        item: links::expression_dot(&pattern.name)?,
                        hints,
                        places: places_of(words, &places),
                    };
                    let said = |word: &str| {
                        let word = fold(word);
                        used.iter().any(|&place| text_of(view.word(place)) == word)
                    };
                    let same = pattern.name.split(' ').filter(|word| said(word)).count();
                    let exact = (same, std::cmp::Reverse(pattern.pieces.len()));
                    found.push(Match { used, exact, extra });
                }
            }
        }
        // *sich an etwas erinnern* is there, and so *an etwas erinnern* is not. Of *über den Berg sein* and *über dem
        // Berg sein* it is the one that is said, and of *in Frage stellen* and *etwas in Frage stellen* the short one.
        let inside =
            |one: &Match, other: &Match| one.used.iter().all(|place| other.used.contains(place));
        let kept: Vec<bool> = found
            .iter()
            .enumerate()
            .map(|(n, one)| {
                !found.iter().enumerate().any(|(m, other)| {
                    let better = (other.used.len(), other.exact).cmp(&(one.used.len(), one.exact));
                    m != n && inside(one, other) && better.then(n.cmp(&m)).is_gt()
                })
            })
            .collect();
        let found = found.into_iter().zip(kept).filter(|(_, kept)| *kept);
        out.extend(found.map(|(one, _)| one.extra));
    }
    Ok(out)
}

/// The case an open place asks for, by its name in the dictionary.
pub fn open_case(gap: &str) -> u8 {
    match gap {
        "dat" => DAT,
        "gen" => GEN,
        "nom" => NOM,
        _ => ACC,
    }
}
