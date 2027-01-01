//! What is in a text: each word with its places and the words it can be, the likeliest first, and
//! the rules and fixed expressions it uses.
use crate::{
    analyses::{self, Class, Reading},
    choose,
    clauses::{self, Clause},
    clock,
    compounds::{self, Part},
    expressions, forms,
    lexicon::{Lexicon, Line, TOO_MUCH, Vocabulary, fold, work},
    links, proper, verbs,
    words::{self, Kind, Token},
};
use mlearn_core::{
    history::Dot,
    package::{Found, FoundItem, ReadPage, ReadRequest},
};
use std::rc::Rc;

const MAX_PIECES: usize = 16;
/// Ordinary prose of this size passes, so a caller can cut a text by it. A text that needs more work than
/// prose does can still be refused.
pub const MAX_BYTES: usize = 3200;
/// Prose of the longest size has about 600.
const MAX_WORDS: usize = 850;
/// How many words after *Haupt-* its last part can come: *Haupt-, Neben- und Gliedsatz*.
const CUT_BEFORE_HEAD: usize = 8;

/// A word of the text and what it can be. Rules narrow `readings`; they never add one.
#[derive(Clone, Debug)]
pub struct Word {
    pub token_at: usize,
    pub token: Token,
    pub readings: Vec<Reading>,
    pub places: Vec<(usize, usize)>,
    /// The names of people and places that it can be; in the end at most one, which is likelier than the
    /// readings.
    pub names: Vec<Rc<Line>>,
    /// After a title: *Frau Klein*.
    pub titled: bool,
    /// A compound in no dictionary: its parts.
    pub parts: Vec<Part>,
    /// Joined into another word, such as the prefix of a verb in two pieces.
    pub hidden: bool,
    pub clean: Option<String>,
    pub sentence: usize,
    /// The text goes on after the word without a comma or the end of a sentence.
    pub goes_on: bool,
    /// A number in digits comes next.
    pub number_next: bool,
    /// A number in digits comes right before.
    pub after_number: bool,
    /// The text of the word in small letters, with ß as ss.
    pub folded: String,
    pub shouted: bool,
    /// Its first letter is a capital.
    upper: bool,
    /// The noun of a phrase: what its article and preposition say.
    pub phrase: Option<InPhrase>,
    /// The article of a noun.
    pub leads: bool,
    pub allowed: forms::Allowed,
    /// What it says together with others, in figures or in German: *7:30*, *kein … mehr*.
    pub said: Option<String>,
}

/// What the words before a noun say about it.
#[derive(Clone, Copy, Debug)]
pub struct InPhrase {
    /// Case and number, as [`analyses::cells`] has them.
    pub cells: u8,
    /// After a preposition.
    pub governed: bool,
    /// The word with its article, also a preposition that has one in it: *im*.
    pub article: Option<usize>,
}

impl Word {
    fn new(token_at: usize, token: Token, sentence: usize) -> Self {
        Self {
            places: vec![(token.start, token.end)],
            clean: token.broken.then(|| token.text.clone()),
            token_at,
            token,
            readings: Vec::new(),
            names: Vec::new(),
            titled: false,
            parts: Vec::new(),
            hidden: false,
            sentence,
            goes_on: true,
            number_next: false,
            after_number: false,
            folded: String::new(),
            shouted: false,
            upper: false,
            phrase: None,
            leads: false,
            allowed: forms::Allowed::default(),
            said: None,
        }
    }

    /// What the rules ask of the text of the word again and again.
    fn with_letters(mut self) -> Self {
        self.folded = fold(&self.token.text);
        self.shouted = analyses::shouted(&self.token.text);
        let mut letters = self.token.text.chars();
        self.upper = letters
            .find(|c| c.is_alphabetic())
            .is_some_and(char::is_uppercase);
        self
    }

    /// A capital that marks a noun or a name.
    pub fn capital(&self) -> bool {
        self.upper && !self.token.free && !self.shouted
    }

    pub fn zu(&self) -> bool {
        self.readings.iter().any(|r| r.forms().iter().any(|f| f.zu))
    }

    pub fn has(&self, class: Class) -> bool {
        self.readings.iter().any(|reading| reading.is(class))
    }

    /// The readings of the word, or of the last part of a compound in no dictionary.
    pub fn head(&self) -> &[Reading] {
        match self.parts.last() {
            Some(part) if self.readings.is_empty() => &part.readings,
            _ => &self.readings,
        }
    }
}

/// A rule or a fixed expression found in the text, next to the words.
#[derive(Clone, Debug)]
pub struct Extra {
    pub item: Dot,
    pub hints: Vec<String>,
    pub places: Vec<(usize, usize)>,
}

/// The places of these words, in order.
pub fn places_of(words: &[Word], at: &[usize]) -> Vec<(usize, usize)> {
    let mut places: Vec<_> = at.iter().flat_map(|&at| words[at].places.clone()).collect();
    places.sort_unstable();
    places.dedup();
    places
}

pub fn read(request: &ReadRequest, lexicon: &Lexicon<'_>) -> Result<ReadPage, String> {
    let bytes: usize = request.content.iter().map(|piece| piece.v.len()).sum();
    if request.content.len() > MAX_PIECES || bytes > MAX_BYTES {
        return Err(TOO_MUCH.into());
    }
    if request.content.iter().any(|piece| piece.ch != links::TEXT) {
        return Err("German is read from text".into());
    }
    let mut words = 0;
    let mut pieces = Vec::with_capacity(request.content.len());
    for piece in &request.content {
        let tokens = words::split(&piece.v);
        words += tokens.len();
        if words > MAX_WORDS {
            return Err(TOO_MUCH.into());
        }
        lexicon.work(work::TOKEN * tokens.len())?;
        pieces.push(read_piece(&piece.v, &tokens, lexicon)?);
    }
    // Expressions come last, when every word of the call is known: most of them have one that is not there.
    let mut there = Vocabulary::default();
    let names: Vec<Vec<Vec<&str>>> = pieces
        .iter()
        .map(|piece| piece.words.iter().map(expressions::names).collect())
        .collect();
    let every = names.iter().flatten().flatten();
    every.for_each(|name| there.add(name));
    lexicon.expect(there);
    let found = pieces.iter().zip(&names).map(|(piece, names)| {
        let mut extras = piece.extras.clone();
        let expressions = expressions::find(&piece.words, names, &piece.clauses, lexicon)?;
        extras.extend(expressions);
        build(&piece.words, &piece.names, extras)
    });
    Ok(ReadPage {
        found: found.collect::<Result<_, String>>()?,
    })
}

/// A piece of the text before its expressions are looked for.
struct Piece {
    words: Vec<Word>,
    clauses: Vec<Clause>,
    names: Vec<proper::Whole>,
    extras: Vec<Extra>,
}

fn read_piece(text: &str, tokens: &[Token], lexicon: &Lexicon<'_>) -> Result<Piece, String> {
    let mut words: Vec<Word> = Vec::new();
    let mut names: Vec<proper::Whole> = Vec::new();
    let mut sentence = 0;
    let mut ended = false;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Word => {
                if (ended || token.first) && !words.is_empty() {
                    sentence += 1;
                }
                ended = false;
                let found = look_up(text, at, token, sentence, lexicon)?;
                let start = words.len();
                words.extend(found.into_iter().map(Word::with_letters));
                let before = at.checked_sub(1).map(|at| tokens[at].kind);
                words[start].after_number = before == Some(Kind::Number);
                let next = tokens.get(at + 1).map(|token| token.kind);
                if let Some(word) = words.last_mut() {
                    word.number_next = next == Some(Kind::Number);
                    word.goes_on = match next {
                        Some(Kind::Mark(c)) => {
                            matches!(c, '"' | '„' | '“' | '»' | '«' | '`' | '\'')
                        }
                        next => next.is_some(),
                    };
                }
            }
            Kind::Mark('.' | '!' | '?' | '…') => ended = true,
            _ => {}
        }
    }
    complete_cut_words(&mut words, lexicon)?;
    for at in 1..words.len() {
        names.extend(proper::whole(&mut words, at, lexicon)?);
    }
    proper::introduced(&mut words);
    for word in &mut words {
        // *Betatest* is no form of *betun*: a verb with a capital can still be a compound.
        let finite_only =
            |r: &Reading| r.is(Class::Verb) && !r.forms().iter().any(|form| form.infinitive);
        let no_word =
            word.readings.is_empty() || word.capital() && word.readings.iter().all(finite_only);
        // *Börsenaufsicht* is the name of an office, and still a word with parts to learn.
        let named = word.hidden || word.readings.is_empty() && word.names.iter().any(proper::known);
        if no_word && !named && !word.token.abbreviation && !word.token.cut {
            word.parts = compounds::parts(lexicon, text, &word.token)?;
            if !word.parts.is_empty() {
                word.readings.clear();
                word.names.clear();
            }
        }
    }
    choose::prepare(&mut words);
    let mut clauses = clauses::split(tokens, &words);
    verbs::join(&mut words, &mut clauses, lexicon)?;
    let mut extras = choose::choose(&mut words, &clauses, lexicon)?;
    extras.extend(verbs::rules(&mut words, &clauses, lexicon)?);
    choose::rare_twins(&mut words);
    proper::choose(&mut words, &clauses);
    forms::narrow(&mut words, &clauses, &extras, lexicon)?;
    clock::tell(&mut words, tokens);
    Ok(Piece {
        words,
        clauses,
        names,
        extras,
    })
}

fn apostrophe_len(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(1, char::len_utf8)
}

#[inline(never)]
fn look_up(
    text: &str,
    at: usize,
    token: &Token,
    sentence: usize,
    lexicon: &Lexicon<'_>,
) -> Result<Vec<Word>, String> {
    let mut word = Word::new(at, token.clone(), sentence);
    word.readings = analyses::find(lexicon, &token.text)?;
    word.names = proper::find(lexicon, &token.text)?;
    if word.readings.is_empty() && !word.names.is_empty() {
        return Ok(vec![word]);
    }
    if word.readings.is_empty() && token.abbreviation {
        // *ca.* may stand in the dictionary as *ca*; a single letter would be another word.
        let bare = token.text.trim_end_matches('.');
        if bare.chars().count() > 1 {
            word.readings = analyses::find(lexicon, bare)?;
        }
        return Ok(vec![word]);
    }
    if let Some(two) = contracted(text, &word, lexicon)? {
        return Ok(two);
    }
    if word.readings.iter().any(|r| r.class() != "contraction") {
        return Ok(vec![word]);
    }
    if !token.text.contains('\'') {
        if word.readings.is_empty() {
            if let Some(two) = with_du(text, &word, lexicon)? {
                return Ok(two);
            }
            word.readings = analyses::find_shortened(lexicon, &token.text)?;
        }
        if word.readings.is_empty() {
            word.readings = analyses::find_loosely(lexicon, &token.text)?;
        }
        return Ok(vec![word]);
    }
    glued(text, word, lexicon)
}

/// The two words of `word`, cut at a byte of its own text. In the text around it an apostrophe may be
/// longer.
fn cut_in_two(text: &str, word: &Word, at: usize, readings: [Vec<Reading>; 2]) -> Vec<Word> {
    let token = &word.token;
    let (left, right) = token.text.split_at(at);
    let mut places = text[token.start..token.end].char_indices();
    let middle = places.nth(left.chars().count());
    let middle = middle.map_or(token.end, |(at, _)| token.start + at);
    let first = Token {
        end: middle,
        text: left.into(),
        ..token.clone()
    };
    let second = Token {
        start: middle,
        text: right.into(),
        first: false,
        free: false,
        ..token.clone()
    };
    let tokens = [first, second].into_iter().zip(readings);
    tokens
        .map(|(token, readings)| Word {
            readings,
            ..Word::new(word.token_at, token, word.sentence)
        })
        .collect()
}

/// *willste* is *willst* and *du*, *so'n* is *so* and *ein*, where the dictionary says so. *am* stays one
/// word: a preposition with its article is read as one.
#[inline(never)]
fn contracted(text: &str, word: &Word, lexicon: &Lexicon<'_>) -> Result<Option<Vec<Word>>, String> {
    let Some(short) = word.readings.iter().find(|r| r.class() == "contraction") else {
        return Ok(None);
    };
    let usual = word
        .readings
        .iter()
        .all(|r| r.line.weight <= short.line.weight);
    let token = &word.token;
    if !usual || choose::holds_article(&token.text) || token.broken {
        return Ok(None);
    }
    lexicon.work(work::GLUED)?;
    let entry = lexicon.entry(&short.line.id)?.unwrap_or_default();
    let mut readings = [Vec::new(), Vec::new()];
    let mut cut = 0;
    for way in &entry.contracts {
        let [first, second] = &way[..] else {
            continue;
        };
        for (readings, one) in readings.iter_mut().zip([first, second]) {
            let known = |r: &Reading| r.line.id == one.id;
            if !readings.iter().any(known) {
                let line = Line::new(&one.id, &one.text, one.codes.clone(), short.line.weight);
                readings.push(Reading {
                    line: line.into(),
                    how: short.how,
                });
            }
        }
        // The second word is the end of the text, or what the first word leaves of it.
        let shared = token.text.char_indices().zip(first.text.chars());
        let end = token.text.strip_suffix(second.text.as_str()).map_or_else(
            || {
                let same = shared.take_while(|&((_, a), b)| a.to_lowercase().eq(b.to_lowercase()));
                same.last().map_or(0, |((at, c), _)| at + c.len_utf8())
            },
            str::len,
        );
        cut = cut.max(end);
    }
    // *hab's* is *hab* and *'s*, wherever the dictionary puts the apostrophe.
    if token.text[..cut].ends_with('\'') {
        cut -= 1;
    }
    if cut == 0 || cut == token.text.len() {
        return Ok(None);
    }
    if readings[0].iter().any(|r| r.is(Class::Preposition)) {
        return Ok(None);
    }
    Ok(Some(cut_in_two(text, word, cut, readings)))
}

/// *meinste* is *meinst* and *du*, also when no dictionary has it.
#[inline(never)]
fn with_du(text: &str, word: &Word, lexicon: &Lexicon<'_>) -> Result<Option<Vec<Word>>, String> {
    let Some(verb) = word
        .token
        .text
        .strip_suffix('e')
        .filter(|verb| verb.ends_with("st"))
    else {
        return Ok(None);
    };
    let mut readings = analyses::find(lexicon, verb)?;
    let you = |f: &analyses::Form| f.finite && f.person == 2 && f.number == analyses::SING;
    readings.retain(|r| r.is(Class::Verb) && r.forms().iter().any(you));
    if readings.is_empty() || word.token.broken {
        return Ok(None);
    }
    let mut du = analyses::find(lexicon, "du")?;
    du.retain(|r| r.is(Class::Pronoun) && r.line.spelling == "du" && r.line.lemma() == "du");
    Ok(Some(cut_in_two(text, word, verb.len(), [readings, du])))
}

/// Before an apostrophe a verb may lack its last *e*: *würd's*.
fn find_spoken(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Reading>, String> {
    let readings = analyses::find(lexicon, text)?;
    if readings.is_empty() {
        return analyses::find_shortened(lexicon, text);
    }
    Ok(readings)
}

/// One word, or two where a short word is glued on with an apostrophe: *gibt's* is *geben* and *es*,
/// also when the dictionary lists it as a contraction.
#[inline(never)]
fn glued(text: &str, mut word: Word, lexicon: &Lexicon<'_>) -> Result<Vec<Word>, String> {
    let token = word.token.clone();
    let (at, sentence) = (word.token_at, word.sentence);
    let clean = token.text.as_str();
    if word.readings.is_empty()
        && let Some(rest) = clean.strip_prefix('\'').filter(|rest| !rest.is_empty())
    {
        let readings = analyses::find(lexicon, rest)?;
        if !readings.is_empty() || !rest.contains('\'') {
            word.token.start += apostrophe_len(text, token.start);
            word.token.text = rest.into();
            word.places = vec![(word.token.start, word.token.end)];
            word.readings = readings;
            return Ok(vec![word]);
        }
    }
    if word.readings.is_empty()
        && let Some(rest) = clean.strip_suffix('\'')
    {
        let readings = find_spoken(lexicon, rest)?;
        word.token.end = text[..token.end]
            .char_indices()
            .next_back()
            .map_or(token.end, |(at, _)| at);
        word.token.text = rest.into();
        word.places = vec![(word.token.start, word.token.end)];
        word.readings = readings;
        return Ok(vec![word]);
    }
    let source = &text[token.start..token.end];
    let glued = source
        .char_indices()
        .skip(1)
        .find(|&(_, c)| matches!(c, '\'' | '’' | 'ʼ'));
    let clean_glued = clean.char_indices().skip(1).find(|&(_, c)| c == '\'');
    let (Some((cut, _)), Some((clean_cut, _))) = (glued, clean_glued) else {
        return Ok(vec![word]);
    };
    let (left, right) = clean.split_at(clean_cut);
    let mut first = Word::new(
        at,
        Token {
            end: token.start + cut,
            text: left.into(),
            ..token.clone()
        },
        sentence,
    );
    first.readings = find_spoken(lexicon, left)?;
    let second_token = Token {
        start: token.start + cut,
        text: right.into(),
        first: false,
        free: false,
        ..token.clone()
    };
    let mut second = Word::new(at, second_token, sentence);
    second.readings = analyses::find(lexicon, right)?;
    if second.readings.is_empty() && right == "'s" {
        second.readings = analyses::find(lexicon, "es")?;
    }
    let missing = [&first, &second].map(|piece| piece.readings.is_empty());
    if missing == [true, true] || !word.readings.is_empty() && missing.contains(&true) {
        return Ok(vec![word]);
    }
    Ok(vec![first, second])
}

/// *Haupt-* in *Haupt- und Nebensatz* is *Hauptsatz*: the first part with the last part of the
/// compound that follows.
fn complete_cut_words(words: &mut [Word], lexicon: &Lexicon<'_>) -> Result<(), String> {
    for at in 0..words.len() {
        if words[at].token.cut {
            complete_cut_word(words, at, lexicon)?;
        }
    }
    Ok(())
}

#[inline(never)]
fn complete_cut_word(words: &mut [Word], at: usize, lexicon: &Lexicon<'_>) -> Result<(), String> {
    let later = words[at + 1..].iter().take(CUT_BEFORE_HEAD).find(|word| {
        !word.token.cut
            && !matches!(
                word.token.text.as_str(),
                "und" | "oder" | "bis" | "sowie" | "bzw." | "noch"
            )
    });
    let stem = words[at].token.text.trim_end_matches('-').to_owned();
    let head = match later {
        Some(later) => compounds::head(lexicon, &later.token.text)?,
        None => None,
    };
    if let Some(head) = head {
        let whole = format!("{stem}{}", head.to_lowercase());
        let readings = analyses::find(lexicon, &whole)?;
        if !readings.is_empty() {
            words[at].readings = readings;
            words[at].clean = Some(whole);
            return Ok(());
        }
    }
    let mut readings = analyses::find(lexicon, &stem)?;
    if stem.starts_with(char::is_uppercase) {
        // *Sprach-* is no form of *sprechen*.
        readings.retain(|reading| !reading.is(Class::Verb));
    }
    if !readings.is_empty() {
        let word = &mut words[at];
        word.parts = vec![Part {
            from: word.token.start,
            to: word.token.start + stem.len(),
            readings,
        }];
    }
    Ok(())
}

fn content(reading: &Reading) -> bool {
    matches!(
        reading.line.kind,
        Class::Noun | Class::Verb | Class::Adjective
    ) || reading.class().starts_with("adv")
}

/// The items of a word: one for each word it can be, the likeliest first. `allowed`: what the sentence
/// says about its form. It says nothing about a part that only stands before another: *Kaffee* in
/// *Kaffeetasse*. `said`: what the word says together with others, and then its own form says nothing more.
fn items(
    readings: &[Reading],
    allowed: Option<forms::Allowed>,
    said: Option<&str>,
) -> Result<Vec<FoundItem>, String> {
    let mut ids: Vec<(&str, Vec<&Reading>)> = Vec::new();
    for reading in readings {
        match ids.iter_mut().find(|(id, _)| *id == reading.line.id) {
            Some((_, same)) => same.push(reading),
            None => ids.push((&reading.line.id, vec![reading])),
        }
    }
    ids.into_iter()
        .map(|(id, same)| {
            let names = same[0].line.names()?;
            let plural = allowed.is_some_and(forms::Allowed::plural);
            let told = |r: &&&Reading| {
                content(r) || r.is(Class::Pronoun) || plural && r.class() == "article"
            };
            let mut codes: Vec<&str> = Vec::new();
            if let Some(allowed) = allowed {
                let said = same.iter().filter(told);
                codes.extend(said.flat_map(|r| allowed.codes(r)));
                codes.dedup();
            }
            let hints = if let Some(said) = said {
                vec![links::said_hint(id, said)]
            } else if !codes.is_empty() {
                vec![links::seen_hint(id, &codes.join(" "))]
            } else {
                Vec::new()
            };
            Ok(FoundItem {
                item: names.item.clone(),
                dots: names.dots.clone(),
                hints,
            })
        })
        .collect()
}

fn place(at: (usize, usize)) -> Result<(u32, u32), String> {
    let number = |n: usize| u32::try_from(n).map_err(|error| error.to_string());
    Ok((number(at.0)?, number(at.1)?))
}

pub fn named(line: &Line) -> Result<FoundItem, String> {
    let names = line.names()?;
    Ok(FoundItem {
        item: names.item.clone(),
        dots: names.dots.clone(),
        hints: Vec::new(),
    })
}

fn build(
    words: &[Word],
    names: &[proper::Whole],
    extras: Vec<Extra>,
) -> Result<Vec<Found>, String> {
    let mut out: Vec<Found> = Vec::with_capacity(words.len() + names.len() + extras.len());
    for word in words.iter().filter(|word| !word.hidden) {
        let places = word
            .places
            .iter()
            .map(|&at| place(at))
            .collect::<Result<Vec<_>, _>>()?;
        if !word.readings.is_empty() || !word.names.is_empty() {
            let name = word.names.iter().map(|line| named(line));
            let mut can_be = name.collect::<Result<Vec<_>, _>>()?;
            let said = word.said.as_deref();
            can_be.extend(items(&word.readings, Some(word.allowed), said)?);
            out.push(Found {
                items: can_be,
                places,
                of: Vec::new(),
                clean: word.clean.clone(),
                content: word.readings.iter().any(content),
                presentation: None,
            });
            continue;
        }
        let mut of = Vec::with_capacity(word.parts.len());
        for (n, part) in word.parts.iter().enumerate() {
            let last = n + 1 == word.parts.len() && !word.token.cut;
            of.push(u32::try_from(out.len()).map_err(|error| error.to_string())?);
            out.push(Found {
                items: items(&part.readings, last.then_some(word.allowed), None)?,
                places: vec![place((part.from, part.to))?],
                of: Vec::new(),
                clean: None,
                content: part.readings.iter().any(content),
                presentation: None,
            });
        }
        // A word in no dictionary claims no word and no meaning; only the parts of a compound are
        // known.
        out.push(Found {
            items: Vec::new(),
            places,
            of,
            clean: word.clean.clone(),
            content: false,
            presentation: None,
        });
    }
    for name in names {
        out.push(Found {
            items: vec![named(&name.line)?],
            places: vec![place(name.place)?],
            of: Vec::new(),
            clean: None,
            content: false,
            presentation: None,
        });
    }
    for extra in extras {
        // What is only possible stands after the words, which are sure, and is not worth showing by itself.
        let sure = !extra.hints.iter().any(|hint| links::is_doubt(hint));
        out.push(Found {
            items: vec![FoundItem {
                dots: vec![extra.item.clone()],
                item: extra.item,
                hints: extra.hints,
            }],
            places: extra
                .places
                .into_iter()
                .map(place)
                .collect::<Result<_, _>>()?,
            of: Vec::new(),
            clean: None,
            content: sure,
            presentation: None,
        });
    }
    Ok(out)
}
