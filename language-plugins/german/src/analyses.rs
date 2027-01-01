//! What a written form can be: the dictionary lines of the form, with the fallbacks for a capital at
//! the start of a sentence, *ss* for *ß*, and *ae*, *oe*, *ue* for umlauts.
use crate::lexicon::{Lexicon, Line, blocks, fold, work};
use std::rc::Rc;

pub const NOM: u8 = 1;
pub const GEN: u8 = 2;
pub const DAT: u8 = 4;
pub const ACC: u8 = 8;
pub const ANY_CASE: u8 = 15;
pub const SING: u8 = 1;
pub const PLUR: u8 = 2;
pub const MASC: u8 = 1;
pub const FEM: u8 = 2;
pub const NEUT: u8 = 4;

/// Case and number together, a bit for each pair: *der Kellner* is nominative singular or genitive plural,
/// and never nominative plural.
pub fn cells(case: u8, number: u8) -> u8 {
    let of = |one: u8, cells: u8| if number & one != 0 { cells } else { 0 };
    of(SING, case) | of(PLUR, case << 4)
}

/// How the text differs from the spelling of the dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Exact,
    /// Upper or lower case differs in the first letter.
    Case,
    /// *ss* in the text, *ß* in the dictionary, or the other way.
    Sharp,
    /// *ae* in the text, *ä* in the dictionary.
    Umlaut,
}

/// One grammatical reading of one code. A missing feature allows everything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub case: u8,
    pub number: u8,
    pub gender: u8,
    pub person: u8,
    pub finite: bool,
    pub infinitive: bool,
    pub zu: bool,
    pub participle: bool,
    /// A separable verb written together, which only stands at the end of a clause: `pi3s+`.
    pub together: bool,
    /// Only a word with its prefix at the end of the clause: `pi3s-` of *strengt … an*.
    pub apart: bool,
    pub imperative: bool,
}

impl Form {
    pub fn cells(&self) -> u8 {
        cells(self.case, self.number)
    }

    /// What is left of the form in these cells.
    pub fn within(self, cells: u8) -> impl Iterator<Item = Self> {
        let own = self.cells() & cells;
        let halves = [(own & ANY_CASE, SING), (own >> 4, PLUR)].into_iter();
        halves
            .filter(|(case, _)| *case != 0)
            .map(move |(case, number)| Self {
                case,
                number,
                ..self
            })
    }
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub line: Rc<Line>,
    pub how: How,
}

impl Reading {
    pub fn forms(&self) -> &[Form] {
        self.line.forms()
    }

    /// *zwei*, *acht*, and not *zweite*: a number that never changes its form.
    pub fn counts(&self) -> bool {
        self.class().starts_with("num") && self.line.codes == "-"
    }

    pub fn class(&self) -> &str {
        self.line.class()
    }

    pub fn is(&self, class: Class) -> bool {
        self.line.kind == class
    }

    pub fn finite(&self) -> bool {
        self.forms().iter().any(|form| form.finite)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Noun,
    Verb,
    Adjective,
    Article,
    Pronoun,
    Preposition,
    /// Of a person or a place. It is no word to learn, so no reading of a word has this class.
    Name,
    Other,
}

/// The classes in the names of the dictionary, read by their start.
pub fn class_of(class: &str) -> Class {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| class.starts_with(prefix));
    if starts(&["noun"]) {
        Class::Noun
    } else if starts(&["name"]) {
        Class::Name
    } else if starts(&["verb", "aux"]) {
        Class::Verb
    } else if starts(&["adj"]) {
        Class::Adjective
    } else if starts(&["art", "det"]) {
        Class::Article
    } else if starts(&["pron"]) {
        Class::Pronoun
    } else if starts(&["prep", "adp", "postp"]) {
        Class::Preposition
    } else {
        Class::Other
    }
}

fn gender_of(mark: &str) -> u8 {
    match mark {
        "der" => MASC,
        "die" => FEM,
        "das" => NEUT,
        _ => 0,
    }
}

fn case_letter(c: char) -> u8 {
    match c {
        'n' => NOM,
        'g' => GEN,
        'd' => DAT,
        'a' => ACC,
        _ => 0,
    }
}

fn case_word(word: &str) -> u8 {
    match word {
        "nom" => NOM,
        "gen" => GEN,
        "dat" => DAT,
        "acc" | "akk" => ACC,
        _ => 0,
    }
}

/// `ns` .. `ap`: case and number.
fn case_number(code: &str) -> Option<(u8, u8)> {
    let mut chars = code.chars();
    let (case, number) = (chars.next()?, chars.next()?);
    let number = match number {
        's' => SING,
        'p' => PLUR,
        _ => return None,
    };
    let case = case_letter(case);
    (chars.next().is_none() && case != 0).then_some((case, number))
}

/// `pi3s`, `ti1p`, `pk3s`, `tk3s`, with `+` for a separable verb written together.
fn finite(code: &str) -> Option<Form> {
    let (code, together) = match code.strip_suffix('+') {
        Some(code) => (code, true),
        None => (code, false),
    };
    let b = code.as_bytes();
    let fits = b.len() == 4
        && matches!(b[0], b'p' | b't')
        && matches!(b[1], b'i' | b'k')
        && matches!(b[2], b'1'..=b'3')
        && matches!(b[3], b's' | b'p');
    fits.then(|| Form {
        finite: true,
        together,
        person: 1 << (b[2] - b'1'),
        number: if b[3] == b's' { SING } else { PLUR },
        ..Form::default()
    })
}

/// Person, gender and number before a hyphen, case after it: `3ms-dat`, `f-ns`, `p-ap`.
#[inline(never)]
fn pronoun(code: &str) -> Option<Form> {
    let (left, right) = code.split_once('-').unwrap_or(("", code));
    let mut form = Form::default();
    if let Some((case, number)) = case_number(right) {
        form.case = case;
        form.number = number;
    } else {
        form.case = right
            .split('.')
            .map(case_word)
            .fold(0, |all, one| all | one);
    }
    for c in left.chars() {
        match c {
            '1'..='3' => form.person = 1 << (c as u8 - b'1'),
            'm' => form.gender |= MASC,
            'f' => form.gender |= FEM,
            'n' => form.gender |= NEUT,
            's' => form.number |= SING,
            'p' if left.len() == 1 || form.gender != 0 || form.person != 0 => form.number |= PLUR,
            _ => {}
        }
    }
    (form.case != 0 || form.person != 0 || form.gender != 0).then_some(form)
}

fn complete(mut form: Form) -> Form {
    if form.case == 0 {
        form.case = ANY_CASE;
    }
    if form.number == 0 {
        form.number = SING | PLUR;
    }
    if form.gender == 0 {
        form.gender = MASC | FEM | NEUT;
    }
    if form.person == 0 {
        form.person = 4;
    }
    form
}

#[inline(never)]
fn verb(code: &str) -> Option<Form> {
    let (code, apart) = match code.strip_suffix('-') {
        Some(code) => (code, true),
        None => (code, false),
    };
    let form = match code {
        "inf" => Some(Form {
            infinitive: true,
            ..Form::default()
        }),
        "izu" => Some(Form {
            infinitive: true,
            zu: true,
            ..Form::default()
        }),
        "pp" => Some(Form {
            participle: true,
            ..Form::default()
        }),
        "imp-s" | "imp-p" => Some(Form {
            finite: true,
            imperative: true,
            person: 2,
            number: if code == "imp-s" { SING } else { PLUR },
            ..Form::default()
        }),
        other => finite(other),
    };
    form.map(|form| Form { apart, ..form })
}

pub fn forms(line: &Line) -> Vec<Form> {
    let class = line.kind;
    let gender = line.mark().map_or(0, gender_of);
    let mut out = Vec::new();
    for code in line.codes() {
        let form = match class {
            Class::Verb => verb(code),
            Class::Noun => case_number(code).map(|(case, number)| Form {
                case,
                number,
                gender: if number == PLUR { 0 } else { gender },
                person: 4,
                ..Form::default()
            }),
            Class::Article | Class::Pronoun => pronoun(code),
            _ => None,
        };
        out.extend(form.map(complete));
    }
    if out.is_empty() && matches!(class, Class::Noun) {
        out.push(complete(Form {
            gender,
            person: 4,
            ..Form::default()
        }));
    }
    out
}

/// Two forms can stand together: case, number and gender overlap.
pub fn agree(one: &Form, other: &Form) -> bool {
    let number = one.number & other.number;
    one.case & other.case != 0
        && number != 0
        && (number & SING == 0 || one.gender & other.gender != 0)
}

fn first_letter_apart(one: &str, other: &str) -> bool {
    let (mut one, mut other) = (one.chars(), other.chars());
    let small = |c: Option<char>| c.map(|c| c.to_lowercase().next().unwrap_or(c));
    small(one.next()) == small(other.next()) && one.as_str() == other.as_str()
}

/// The same letters, with ß as ss, where only the first may differ in upper or lower case, or all of
/// them.
fn near(one: &str, other: &str, any_case: bool, sharp: bool) -> bool {
    fn letters(text: &str, any_case: bool, sharp: bool) -> impl Iterator<Item = char> + '_ {
        text.chars().enumerate().flat_map(move |(at, c)| {
            let c = if at == 0 || any_case {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                c
            };
            let twice = sharp && c == 'ß';
            let c = if twice { 's' } else { c };
            std::iter::once(c).chain(twice.then_some('s'))
        })
    }
    letters(one, any_case, sharp).eq(letters(other, any_case, sharp))
}

/// Written in capitals only: *RUHE*, *SPD*.
pub fn shouted(text: &str) -> bool {
    !text.chars().any(char::is_lowercase) && text.chars().filter(|c| c.is_alphabetic()).count() > 1
}

/// *Strasse* for *Straße* is the same spelling; *Masse* and *Maße* are not, when both exist.
pub fn same(text: &str, spelling: &str) -> Option<How> {
    if text == spelling {
        return Some(How::Exact);
    }
    // *IM* is an abbreviation and not *Im*; only a text in capitals can be any of them.
    let any_case = shouted(text);
    let sharp = || text.contains('ß') || spelling.contains('ß');
    if first_letter_apart(text, spelling) || any_case && near(text, spelling, true, false) {
        Some(How::Case)
    } else if sharp() && near(text, spelling, any_case, true) {
        Some(How::Sharp)
    } else {
        None
    }
}

#[inline(never)]
pub fn umlauts(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut changed = false;
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        let umlaut = match (c, next) {
            ('a', Some('e')) => Some('ä'),
            ('o', Some('e')) => Some('ö'),
            ('u', Some('e')) => Some('ü'),
            ('A', Some('e')) => Some('Ä'),
            ('O', Some('e')) => Some('Ö'),
            ('U', Some('e')) => Some('Ü'),
            _ => None,
        };
        // *que*, *aue* and *eue* keep their *ue*.
        let blocked =
            matches!(out.chars().last(), Some('q' | 'Q' | 'a' | 'e' | 'A' | 'E')) && c == 'u';
        match umlaut {
            Some(umlaut) if !blocked => {
                out.push(umlaut);
                chars.next();
                changed = true;
            }
            _ => out.push(c),
        }
    }
    changed.then_some(out)
}

fn matching(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Reading>, String> {
    lexicon.work(work::FIND * blocks(text.len()))?;
    let lines = lexicon.lines(&fold(text))?;
    let mut readings: Vec<Reading> = Vec::new();
    for line in lines.iter() {
        if let Some(how) = same(text, &line.spelling) {
            readings.push(Reading {
                line: line.clone(),
                how,
            });
        }
    }
    // Where the spelling is there with *ß* or with *ss* as written, the other one is another word. But
    // *weiss* is only *weiß* written with *ss*, and so it is every word that *weiß* can be.
    let written = readings.iter().filter(|r| r.how != How::Sharp);
    if let Some(first) = written.max_by_key(|r| r.line.weight) {
        if !text.contains('ß') && first.line.lemma().contains('ß') {
            let sharp: Vec<Rc<Line>> = readings
                .iter()
                .filter(|r| r.how == How::Sharp)
                .map(|r| r.line.clone())
                .collect();
            let twice = |r: &Reading| sharp.iter().any(|line| line.id == r.line.id);
            readings.retain(|r| r.how == How::Sharp || !twice(r));
        } else {
            readings.retain(|r| r.how != How::Sharp);
        }
    }
    // The rules look at every form a word can be: *a* is two nouns with seven forms each.
    let forms: usize = readings.iter().map(|r| 1 + r.forms().len()).sum();
    // Each word it can be is also compared, chosen and written into the answer: *OP* is four of them.
    lexicon.work(work::FORM * forms + work::DOUBT * readings.len().saturating_sub(2))?;
    Ok(readings)
}

fn may_be_umlaut(pair: &[u8]) -> bool {
    pair[1] == b'e' && matches!(pair[0] | 0x20, b'a' | b'o' | b'u')
}

/// Every reading of `text`, the most usual first. Empty: no dictionary knows it.
pub fn find(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Reading>, String> {
    let mut readings = matching(lexicon, text)?;
    if readings.is_empty() && text.contains(' ') {
        readings = matching(lexicon, &text.replace(' ', ""))?;
    }
    if readings.is_empty()
        && text.as_bytes().windows(2).any(may_be_umlaut)
        && let Some(changed) = umlauts(text)
    {
        readings = matching(lexicon, &changed)?;
        for reading in &mut readings {
            reading.how = How::Umlaut;
        }
    }
    // The dictionary lists the most usual first. Only what it lists otherwise is put in order.
    if !readings.is_sorted_by_key(|reading| std::cmp::Reverse(reading.line.weight)) {
        readings.sort_by_key(|reading| std::cmp::Reverse(reading.line.weight));
    }
    Ok(readings)
}

/// A verb that lost its last *e*: *würd*, *hätt*. The others, such as *hab*, are in the dictionary.
/// Empty: there is none.
#[inline(never)]
pub fn find_shortened(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Reading>, String> {
    if !text.ends_with(['d', 't']) {
        return Ok(Vec::new());
    }
    let mut readings = matching(lexicon, &format!("{text}e"))?;
    readings.retain(|r| r.is(Class::Verb) && r.finite());
    Ok(readings)
}

/// For a word that no line fits as it is written: the same word with its full stop (*ca* for *ca.*), or
/// with other capitals or without the hyphen (*EMail*, *Web-Site*). Empty: there is none.
#[inline(never)]
pub fn find_loosely(lexicon: &Lexicon<'_>, text: &str) -> Result<Vec<Reading>, String> {
    let letters = text.chars().count();
    if letters <= 4 {
        let readings = matching(lexicon, &format!("{text}."))?;
        if !readings.is_empty() {
            return Ok(readings);
        }
    }
    let small = !text.chars().any(char::is_uppercase);
    let joined = text.contains('-').then(|| text.replace('-', ""));
    for spelled in std::iter::once(text).chain(joined.as_deref()) {
        lexicon.work(work::FIND * blocks(spelled.len()))?;
        let lines = lexicon.lines(&fold(spelled))?;
        // *Ono* is not *ONO*, and *mm* is not *MM*; but *pdf* is *PDF*.
        let fits = |line: &Line| {
            line.kind != Class::Verb
                && (small && letters > 2 || !shouted(&line.spelling))
                && near(spelled, &line.spelling, true, false)
        };
        let readings: Vec<Reading> = lines
            .iter()
            .filter(|line| fits(line))
            .map(|line| Reading {
                line: line.clone(),
                how: How::Case,
            })
            .collect();
        if !readings.is_empty() {
            return Ok(readings);
        }
    }
    Ok(Vec::new())
}

/// Keeps the readings that pass, unless none would: a rule never leaves a word with nothing.
pub fn keep(readings: &mut Vec<Reading>, pass: impl Fn(&Reading) -> bool) -> bool {
    let before = readings.len();
    if readings.iter().any(&pass) {
        readings.retain(pass);
    }
    readings.len() != before
}
