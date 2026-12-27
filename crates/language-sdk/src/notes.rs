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

/// Whether one of the things a note says is one of the things the dictionary says.
#[must_use]
pub fn fits(note: &[String], glosses: &[String], idle: &[&str]) -> bool {
    let mut glosses = glosses.iter().flat_map(|gloss| pieces(gloss, idle));
    glosses.any(|gloss| note.contains(&gloss))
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
    }
}
