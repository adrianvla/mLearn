//! Times and dates. *halb acht* is half an hour before eight, which nobody can guess who knows both words. Every word of
//! it says the time in figures. A number in digits is no word, so the word after it says it: *16.45 Uhr*, *15. Juni*.
use crate::{
    lexicon::fold,
    read::Word,
    words::{Kind, Token},
};

const HOURS: [&str; 12] = [
    "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf",
    "zwölf",
];
/// *um Viertel acht* is a time, *im Viertel acht Häuser* is none.
const BEFORE_TIME: [&str; 8] = ["um", "gegen", "ab", "bis", "seit", "ist", "vor", "nach"];
/// *das Viertel ab zehn Uhr* is a part of a town.
const BEFORE_PLACE: [&str; 6] = ["das", "dem", "des", "im", "dieses", "diesem"];

fn text(token: Option<&Token>) -> String {
    let word = token.filter(|token| token.kind == Kind::Word);
    word.map_or_else(String::new, |token| fold(&token.text))
}

/// The full hour in minutes.
fn hour(token: Option<&Token>) -> Option<usize> {
    let token = token?;
    let hour = match token.kind {
        Kind::Word => 1 + HOURS.iter().position(|hour| *hour == fold(&token.text))?,
        Kind::Number => token.text.parse().ok()?,
        Kind::Mark(_) => return None,
    };
    (1..=12).contains(&hour).then_some(hour * 60)
}

/// The time that starts with the token `at`, in minutes, and how many tokens tell it.
fn time(tokens: &[Token], at: usize) -> Option<(usize, usize)> {
    let word = |n: usize| text(tokens.get(at + n));
    let hour = |n: usize| hour(tokens.get(at + n));
    // *im Viertel vor acht Jahren*
    let counted = |n: usize| {
        let next = tokens.get(at + n).filter(|next| next.kind == Kind::Word);
        next.is_some_and(|next| next.text != "Uhr" && next.text.starts_with(char::is_uppercase))
    };
    match word(0).as_str() {
        "halb" => Some((hour(1)? - 30, 2)),
        "dreiviertel" => Some((hour(1)? - 15, 2)),
        "drei" if word(1) == "viertel" => Some((hour(2)? - 15, 3)),
        "viertel" => {
            let before = text(at.checked_sub(1).and_then(|before| tokens.get(before)));
            if BEFORE_PLACE.contains(&before.as_str()) {
                return None;
            }
            let found = match word(1).as_str() {
                "vor" => (hour(2)? - 15, 3),
                "nach" | "ab" => (hour(2)? + 15, 3),
                _ => {
                    let asked = BEFORE_TIME.contains(&before.as_str());
                    (hour(1).filter(|_| asked)? - 45, 2)
                }
            };
            (!counted(found.1)).then_some(found)
        }
        minutes @ ("fünf" | "zehn") if word(2) == "halb" => {
            let half = hour(3)? - 30;
            let minutes = if minutes == "fünf" { 5 } else { 10 };
            match word(1).as_str() {
                "vor" => Some((half - minutes, 4)),
                "nach" | "ab" => Some((half + minutes, 4)),
                _ => None,
            }
        }
        _ => None,
    }
}

const MONTHS: [&str; 13] = [
    "januar",
    "jänner",
    "februar",
    "märz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
];

/// What the word after a number in digits says with it.
fn with_digits(number: &str, word: &Token) -> Option<String> {
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit()) && !text.is_empty();
    if word.text == "Uhr" {
        let (hour, minutes) = number.split_once(['.', ':']).unwrap_or((number, "00"));
        let fits = digits(hour) && hour.len() < 3 && digits(minutes) && minutes.len() == 2;
        return fits.then(|| format!("{hour}:{minutes}"));
    }
    let day = number.strip_suffix('.').filter(|day| digits(day))?;
    MONTHS
        .contains(&fold(&word.text).as_str())
        .then(|| format!("{day}. {}", word.text))
}

fn tell_digits(words: &mut [Word], tokens: &[Token]) {
    for at in 0..words.len() {
        if !words[at].after_number {
            continue;
        }
        let number = &tokens[words[at].token_at - 1].text;
        let Some(told) = with_digits(number, &words[at].token) else {
            continue;
        };
        // *bis zum 15. Juni*: no *zu einem* has a date after it.
        if let Some(before) = at.checked_sub(1).map(|before| &mut words[before])
            && before.number_next
            && before.folded == "zum"
        {
            before.said = Some("zu + dem".into());
        }
        words[at].said = Some(told);
    }
}

pub fn tell(words: &mut [Word], tokens: &[Token]) {
    tell_digits(words, tokens);
    let mut at = 0;
    while at < tokens.len() {
        let Some((minutes, length)) = time(tokens, at) else {
            at += 1;
            continue;
        };
        let hour = (minutes / 60 + 11) % 12 + 1;
        let told = format!("{hour}:{:02}", minutes % 60);
        let here = at..at + length;
        for word in words.iter_mut().filter(|w| here.contains(&w.token_at)) {
            word.said = Some(told.clone());
        }
        at += length;
    }
}
