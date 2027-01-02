//! What packages share to read somebody else's notes.

/// The separate things a meaning says, without what stands in brackets and without leading words
/// such as articles, which the package names.
#[must_use]
pub fn pieces(meaning: &str, idle: &[&str]) -> Vec<String> {
    let mut depth = 0usize;
    let outside = meaning.chars().map(|letter| match letter {
        '(' | '[' | '（' | '［' => {
            depth += 1;
            ' '
        }
        ')' | ']' | '）' | '］' => {
            depth = depth.saturating_sub(1);
            ' '
        }
        _ if depth > 0 => ' ',
        letter => letter,
    });
    let outside: String = outside.collect();
    let parts = outside.split([',', ';', '/', '\n', '、', '；', '，', '・']);
    let parts = parts.map(|part| {
        let part = part.to_lowercase();
        let part = part.trim_end_matches(['.', '!', '。']);
        let words = part.split_whitespace();
        let words = words.skip_while(|word| idle.contains(word));
        words.collect::<Vec<_>>().join(" ")
    });
    parts.filter(|part| !part.is_empty()).collect()
}

/// Whether anything a note says can be in a text, which may also be a whole record of a dictionary as
/// it is stored. Hardly any has it, and this costs much less than taking the text apart.
#[must_use]
pub fn can_fit(note: &[String], text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    // These can be written in another way there.
    let is_special = |word: &str| !word.is_ascii() || word.contains(['"', '\\']);
    let has = |word: &str| is_special(word) || text.contains(word);
    note.iter().any(|piece| piece.split_whitespace().all(has))
}

/// Whether one of the things a note says is one of the things the dictionary says.
#[must_use]
pub fn fits(note: &[String], glosses: &[String], idle: &[&str]) -> bool {
    let glosses = glosses.iter().filter(|gloss| can_fit(note, gloss));
    let mut pieces = glosses.flat_map(|gloss| pieces(gloss, idle));
    pieces.any(|piece| note.contains(&piece))
}

/// The words that lead a meaning in this language and say nothing.
#[must_use]
pub fn idle(language: &str) -> &'static [&'static str] {
    match language {
        "en" => &["to", "a", "an", "the", "be"],
        "fr" => &["l'", "le", "la", "les", "un", "une", "des", "se"],
        _ => &[],
    }
}

/// With an article that is written together with its word apart from it: *l'école*.
#[must_use]
pub fn apart(text: &str) -> String {
    let words = text.replace('’', "'");
    let words = words.split_inclusive(char::is_whitespace);
    let each =
        words.map(
            |word| match word.strip_prefix("l'").or_else(|| word.strip_prefix("L'")) {
                Some(rest) => ["l' ", rest].concat(),
                None => word.to_owned(),
            },
        );
    each.collect()
}

/// Which letters a text has: those of Latin, and any other. A meaning in others says nothing about one in
/// these.
fn letters(text: &str) -> (bool, bool) {
    let mut letters = text.chars().filter(|letter| letter.is_alphabetic());
    let is_latin = |letter: char| letter <= '\u{24f}';
    (
        text.chars()
            .any(|letter| letter.is_alphabetic() && is_latin(letter)),
        letters.any(|letter| !is_latin(letter)),
    )
}

/// Whether two meanings are written with the same kind of letters, so that one can fit the other.
#[must_use]
pub fn is_comparable(one: &str, other: &str) -> bool {
    let (one, other) = (letters(one), letters(other));
    one.0 && other.0 || one.1 && other.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meaning_fits_by_whole_pieces_and_never_by_a_part_of_one() {
        let idle = ["to", "a", "the"];
        let note = |text: &str| pieces(text, &idle);
        assert_eq!(note("(polite) To go; the End / x."), ["go", "end", "x"]);
        assert_eq!(note("はし\nbridge"), ["はし", "bridge"]);
        assert!(note(" (only this) ").is_empty());
        let glosses = ["to be hot (weather)".to_owned(), "a cap".to_owned()];
        assert!(fits(&note("cap, hat"), &glosses, &idle));
        assert!(fits(&note("be hot"), &glosses, &idle));
        assert!(!fits(&note("capital"), &glosses, &idle));
        assert!(!fits(&note("weather"), &glosses, &idle));
        assert!(!fits(&[], &glosses, &idle));
        assert!(fits(&note("Japan"), &["Japan; Nippon".to_owned()], &idle));
        let record = r#"{"glosses":["the \"Real\" End"]}"#;
        assert!(can_fit(&note("the end"), record) && can_fit(&note("\"real\""), record));
        assert!(!can_fit(&note("the start"), record));
        assert!(!can_fit(
            &note("what nobody wrote about it"),
            r#"{"glosses":["with"]}"#
        ));
    }
}
