//! Text into words, numbers and marks, each with its exact place in UTF-8 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Word,
    Number,
    Mark(char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    /// The word as it is looked up: a hyphen at the end of a line and soft hyphens taken out.
    pub text: String,
    pub kind: Kind,
    /// The first word of a sentence.
    pub first: bool,
    /// A capital says nothing here: at the start of a sentence, a line, a quotation or a bracket.
    pub free: bool,
    /// The first part of a compound whose last part comes later: *Haupt-* in *Haupt- und Nebensatz*.
    pub cut: bool,
    /// Written across the end of a line.
    pub broken: bool,
    pub abbreviation: bool,
}

/// Shortened words that end in a full stop which ends no sentence. Single letters are added.
const ABBREVIATIONS: [&str; 31] = [
    "usw", "bzw", "ca", "vgl", "evtl", "ggf", "inkl", "bspw", "dr", "prof", "nr", "str", "etc",
    "sog", "zb", "dh", "ua", "uvm", "mio", "mrd", "tel", "jh", "jhd", "hr", "fr", "abs", "bd",
    "st", "geb", "gest", "std",
];

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ')
}

/// Marks after which a new title, remark or speech can start.
fn opens(c: char) -> bool {
    matches!(
        c,
        '"' | '„'
            | '“'
            | '”'
            | '»'
            | '«'
            | '‚'
            | '‘'
            | '`'
            | '('
            | '['
            | '–'
            | '—'
            | '-'
            | '*'
            | '•'
    )
}

const SOFT_HYPHEN: char = '\u{ad}';

/// The words that may stand between a cut part and its compound.
const CUT_BEFORE: [&str; 6] = ["und", "oder", "bis", "sowie", "bzw.", "noch"];

pub fn split(text: &str) -> Vec<Token> {
    let mut chars: Vec<(usize, char)> = Vec::with_capacity(text.len());
    chars.extend(text.char_indices());
    let at = |i: usize| chars.get(i).map(|&(_, c)| c);
    let place = |i: usize| chars.get(i).map_or(text.len(), |&(byte, _)| byte);
    let mut tokens: Vec<Token> = Vec::new();
    let mut first = true;
    let mut free = false;
    let mut lines = 0;
    let mut i = 0;
    loop {
        while let Some(c) = at(i).filter(|c| c.is_whitespace()) {
            lines += usize::from(c == '\n');
            i += 1;
        }
        let Some(c) = at(i) else {
            break;
        };
        let starts_word = c.is_alphabetic()
            || is_apostrophe(c)
                && at(i + 1).is_some_and(char::is_alphabetic)
                && (i == 0 || at(i - 1).is_some_and(|p| !p.is_alphanumeric()));
        if starts_word {
            // A line that goes on in a small letter goes on with the sentence. A capital may start a
            // sentence or be a noun, unless the line before it ended with a mark or a blank line.
            if lines > 0 && !c.is_lowercase() {
                let marked = matches!(tokens.last().map(|t| t.kind), Some(Kind::Mark(_)));
                first |= lines > 1 || marked;
                free = true;
            }
            lines = 0;
            let (mut token, next) = word(text, &chars, i, first);
            token.free = first || free;
            first = false;
            free = false;
            tokens.push(token);
            i = next;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while at(j).is_some_and(|c| c.is_ascii_digit())
                || at(j).is_some_and(|c| matches!(c, '.' | ',' | ':'))
                    && at(j + 1).is_some_and(|c| c.is_ascii_digit())
            {
                j += 1;
            }
            // A full stop after a number with more of the sentence on the same line: an ordinal.
            if at(j) == Some('.')
                && at(j + 1) == Some(' ')
                && at(j + 2).is_some_and(char::is_alphanumeric)
            {
                j += 1;
            }
            tokens.push(Token {
                start: place(i),
                end: place(j),
                text: text[place(i)..place(j)].into(),
                kind: Kind::Number,
                first: false,
                free: false,
                cut: false,
                broken: false,
                abbreviation: false,
            });
            first = false;
            free = false;
            lines = 0;
            i = j;
            continue;
        }
        tokens.push(Token {
            start: place(i),
            end: place(i + 1),
            text: c.into(),
            kind: Kind::Mark(c),
            first: false,
            free: false,
            cut: false,
            broken: false,
            abbreviation: false,
        });
        if matches!(c, '.' | '!' | '?' | ':' | '…' | ';') {
            first = true;
        }
        free = opens(c);
        i += 1;
    }
    join_initials(text, tokens)
}

/// The signs that cut a word at the end of a line.
fn breaks(c: char) -> bool {
    matches!(c, '-' | '‐' | '¬' | SOFT_HYPHEN)
}

/// Where a cut word goes on, in lower case at the start of the next line.
fn next_line(rest: &[(usize, char)]) -> Option<usize> {
    let blanks = |c: char| c.is_whitespace() && c != '\n';
    let end = rest.iter().position(|&(_, c)| !blanks(c))?;
    let start = end + 1 + rest[end + 1..].iter().position(|&(_, c)| !blanks(c))?;
    (rest[end].1 == '\n' && rest[start].1.is_lowercase()).then_some(start)
}

/// One word from `i`, and where the text goes on.
#[inline(never)]
fn word(text: &str, chars: &[(usize, char)], i: usize, first: bool) -> (Token, usize) {
    let at = |i: usize| chars.get(i).map(|&(_, c)| c);
    let place = |i: usize| chars.get(i).map_or(text.len(), |&(byte, _)| byte);
    let mut clean = String::new();
    let mut broken = false;
    let mut j = i;
    if at(j).is_some_and(is_apostrophe) {
        clean.push('\'');
        j += 1;
    }
    loop {
        if at(j).is_some_and(breaks)
            && let Some(next) = next_line(&chars[j + 1..])
        {
            broken = true;
            j += 1 + next;
            continue;
        }
        match at(j) {
            Some(c) if c.is_alphabetic() => {
                let from = j;
                while at(j).is_some_and(char::is_alphabetic) {
                    j += 1;
                }
                clean.push_str(&text[place(from)..place(j)]);
                continue;
            }
            Some(SOFT_HYPHEN) => {}
            Some(c) if is_apostrophe(c) => {
                // Inside a word (*hab's*) or at its end (*hab'*), never a closing quote after a space.
                clean.push('\'');
                if !at(j + 1).is_some_and(char::is_alphabetic) {
                    j += 1;
                    break;
                }
            }
            Some('-') if at(j + 1).is_some_and(char::is_alphanumeric) => clean.push('-'),
            _ => break,
        }
        j += 1;
    }
    let mut token = Token {
        start: place(i),
        end: place(j),
        text: clean,
        kind: Kind::Word,
        first,
        free: first,
        cut: false,
        broken,
        abbreviation: false,
    };
    if at(j) == Some('-') && is_cut(text, place(j + 1)) {
        token.cut = true;
        token.end = place(j + 1);
        return (token, j + 1);
    }
    if at(j) == Some('.') && !token.text.contains('\'') && is_short(&token.text) {
        token.abbreviation = true;
        token.text.push('.');
        token.end = place(j + 1);
        return (token, j + 1);
    }
    (token, j)
}

/// A single letter or a known abbreviation, before its full stop.
fn is_short(text: &str) -> bool {
    let bare: String = text.chars().filter(|c| c.is_alphabetic()).collect();
    bare.chars().count() == 1 || ABBREVIATIONS.contains(&bare.to_lowercase().as_str())
}

/// After *Haupt-*: a word that joins two parts, or a comma.
fn is_cut(text: &str, after: usize) -> bool {
    let rest = text[after..].trim_start();
    rest.starts_with(',')
        || CUT_BEFORE.iter().any(|word| {
            rest.strip_prefix(word)
                .is_some_and(|tail| tail.starts_with(char::is_whitespace))
        })
}

/// *z. B.*, *d. h.*, *u. a.*: single letters with full stops, one space apart, are one word.
fn join_initials(text: &str, tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let Some(last) = out.last_mut() {
            let initial = |t: &Token| {
                t.abbreviation && t.text.chars().filter(|c| c.is_alphabetic()).count() == 1
            };
            if initial(last) && initial(&token) && &text[last.end..token.start] == " " {
                last.end = token.end;
                last.text = format!("{} {}", last.text, token.text);
                continue;
            }
        }
        out.push(token);
    }
    out
}
