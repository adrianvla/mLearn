//! Comparing texts by what Unicode says about them, and by nothing else.
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Compatibility forms resolved, with one apostrophe.
fn plain(text: &str) -> String {
    text.nfkc()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02bc}' => '\'',
            other => other,
        })
        .collect()
}

/// Letters without their case and compatibility forms, with single blanks and one apostrophe.
pub fn fold(text: &str) -> String {
    let folded = plain(text).to_uppercase().to_lowercase();
    let words: Vec<_> = folded.split_whitespace().collect();
    words.join(" ").nfc().collect()
}

/// The same letters apart from their case. Two texts that are equal only after [`fold`], which
/// can make one letter of two, are spelled differently.
pub fn same_spelling(a: &str, b: &str) -> bool {
    plain(a).to_lowercase() == plain(b).to_lowercase()
}

pub fn has_letters(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

/// Without the signs around it, such as a question mark at the end.
pub fn bare(text: &str) -> &str {
    text.trim_matches(|c: char| !c.is_alphanumeric() && !is_combining_mark(c))
}

/// One slip apart, or two in a long text. Equal texts are not near.
pub fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.nfc().collect(), b.nfc().collect());
    let shorter = a.len().min(b.len());
    let allowed = match shorter {
        0..=2 => return false,
        3..=9 => 1,
        _ => 2,
    };
    a.len().abs_diff(b.len()) <= allowed && (1..=allowed).contains(&slips(&a, &b))
}

/// The same word, perhaps with another ending: `coûte` and `coûter`.
pub fn kin(a: &str, b: &str) -> bool {
    let begins = |long: &str, short: &str| long.starts_with(short) && short.chars().count() >= 4;
    a == b || near(a, b) && (begins(a, b) || begins(b, a))
}

/// Letters added, left out, changed, or two neighbours swapped.
fn slips(a: &[char], b: &[char]) -> usize {
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let changed = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = changed.min(rows[i - 1][j] + 1).min(rows[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

pub fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}')
}

/// The combining form of a mark that stands alone, such as U+00A8.
fn lone_mark(c: char) -> Option<char> {
    let parts: Vec<char> = std::iter::once(c).nfkd().collect();
    match parts[..] {
        [' ', mark] if is_combining_mark(mark) => Some(mark),
        _ => None,
    }
}

/// A form written short: a dash stands for the word, a lone mark goes on one of its letters.
/// Returns every form it can mean, or `None` if the text is not written like this.
pub fn short_form(word: &str, text: &str) -> Option<Vec<String>> {
    let mut mark = None;
    let mut dash = false;
    let mut rest = text.trim();
    while let Some(c) = rest.chars().next() {
        if is_dash(c) && !dash {
            dash = true;
        } else if let Some(found) = lone_mark(c).filter(|_| mark.is_none()) {
            mark = Some(found);
        } else if !(c.is_whitespace() || is_combining_mark(c) && mark.is_none()) {
            break;
        } else if is_combining_mark(c) {
            mark = Some(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    if !(dash || mark.is_some()) || !rest.chars().all(char::is_alphabetic) {
        return None;
    }
    let Some(mark) = mark else {
        return Some(vec![format!("{word}{rest}")]);
    };
    let letters: Vec<char> = word.nfc().collect();
    let marked = (0..letters.len()).filter_map(|at| {
        let with: String = [letters[at], mark].iter().copied().nfc().collect();
        // Only where the two make one letter.
        (with.chars().count() == 1).then(|| {
            let before: String = letters[..at].iter().collect();
            let after: String = letters[at + 1..].iter().collect();
            format!("{before}{with}{after}{rest}")
        })
    });
    Some(marked.collect())
}

/// `1.` or `12)` in front of a text.
pub fn without_number(text: &str) -> &str {
    let text = text.trim();
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let rest = &text[digits..];
    match rest.strip_prefix(['.', ')']) {
        Some(rest) if (1..=4).contains(&digits) && rest.starts_with(char::is_whitespace) => {
            rest.trim()
        }
        _ => text,
    }
}

/// The text outside brackets, and what stands in each pair of them.
pub fn brackets(text: &str) -> (String, Vec<String>) {
    let (mut outside, mut inside, mut depth) = (String::new(), Vec::new(), 0);
    for c in text.chars() {
        match c {
            '(' | '[' => {
                if depth == 0 {
                    inside.push(String::new());
                    outside.push(' ');
                }
                depth += 1;
            }
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth > 0 => inside.last_mut().expect("an open bracket").push(c),
            _ => outside.push(c),
        }
    }
    (outside.trim().to_owned(), inside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_form_is_the_word_with_an_ending_and_a_mark() {
        let forms = |word, text| short_form(word, text).unwrap();
        assert_eq!(forms("Tisch", "-e"), ["Tische"]);
        assert_eq!(forms("Lastwagen", "-"), ["Lastwagen"]);
        for written in ["¨-er", "-¨er", "¨er", "\u{0308}-er"] {
            assert!(
                forms("Haus", written).contains(&"Häuser".into()),
                "{written}"
            );
        }
        assert_eq!(short_form("Haus", "Häuser"), None);
        assert_eq!(short_form("warten", "- + Akk."), None);
    }

    #[test]
    fn near_is_one_slip_and_never_the_same() {
        for (a, b) in [
            ("fromgae", "fromage"),
            ("cousin", "coussin"),
            ("dant", "dent"),
        ] {
            assert!(near(a, b), "{a} {b}");
        }
        assert!(!near("lac", "lac") && !near("le", "la") && !near("pilule", "comprimé"));
    }

    #[test]
    fn kin_differ_only_in_their_ending() {
        assert!(kin("coûte", "coûter") && kin("petite", "petit") && kin("mal", "mal"));
        assert!(!kin("chat", "char") && !kin("port", "sport") && !kin("une", "un"));
    }

    #[test]
    fn folding_follows_unicode() {
        assert_eq!(fold(" L’École "), "l'école");
        assert_eq!(fold("Straße"), fold("STRASSE"));
        assert!(same_spelling("straße", "Straße") && !same_spelling("Straße", "Strasse"));
    }
}
