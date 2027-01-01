//! What a typed text may be a slip of: one sign added, left out, changed, or swapped with the next.
use crate::ResourceKeyPage;

/// Few keys at once: most of a page is jumped over.
const PAGE: usize = 4;
/// A longer search ends, so that a call keeps reads for everything else.
const READS: usize = 700;
/// A shorter text is one slip away from half the dictionary.
const LEAST: usize = 3;
const MOST: usize = 40;
const LAST: char = '\u{10ffff}';

/// How far the typed text is from the start of a name, one row for each sign of the name. Names come
/// in order, so the rows of what two of them share are kept.
struct Rows<'a> {
    typed: &'a [char],
    name: Vec<char>,
    rows: Vec<Vec<usize>>,
}

impl Rows<'_> {
    fn next(&self, sign: char) -> Vec<usize> {
        let at = self.name.len();
        let above = &self.rows[at];
        let mut row = vec![at + 1];
        for (j, typed) in self.typed.iter().enumerate() {
            let changed = above[j] + usize::from(*typed != sign);
            let mut cost = changed.min(above[j + 1] + 1).min(row[j] + 1);
            if at > 0 && j > 0 && self.typed[j - 1] == sign && *typed == self.name[at - 1] {
                cost = cost.min(self.rows[at - 1][j - 1] + 1);
            }
            row.push(cost);
        }
        row
    }

    /// Whether the name is one slip away. No name that begins like the other answer is, and none
    /// between this one and it.
    fn read(&mut self, name: &[char]) -> Result<bool, String> {
        let shared = self.name.iter().zip(name).take_while(|(a, b)| a == b);
        let shared = shared.count();
        self.name.truncate(shared);
        self.rows.truncate(shared + 1);
        for sign in &name[shared..] {
            let row = self.next(*sign);
            // The next sign can still make it a swap.
            let may_swap = self.rows.last().is_some_and(|above| above.contains(&0));
            let is_far = !may_swap && row.iter().all(|cost| *cost > 1);
            self.name.push(*sign);
            self.rows.push(row);
            if is_far {
                return Err(self.rest());
            }
        }
        Ok(self.rows.last().and_then(|row| row.last()) == Some(&1))
    }

    /// Where to go on after a name whose last sign was one slip too many. The slip is used up
    /// there, so only the signs that the text goes on with can follow.
    fn rest(&self) -> String {
        let at = self.name.len() - 1;
        let above = &self.rows[at];
        let goes_on = self.typed.iter().zip(above).filter(|(_, cost)| **cost <= 1);
        let swapped = (1..self.typed.len()).filter(|&j| {
            self.typed[j] == self.name[at - 1] && self.rows[at - 1][j - 1] == 0
        });
        let signs = goes_on.map(|(sign, _)| *sign);
        let signs = signs.chain(swapped.map(|j| self.typed[j - 1]));
        let next = signs.filter(|sign| *sign > self.name[at]).min();
        let mut start: String = self.name[..at].iter().collect();
        // Everything that begins with the sign before the next one is passed over.
        start.extend(next.and_then(|next| char::from_u32(u32::from(next) - 1)));
        start.push(LAST);
        start
    }
}

/// The names after `prefix` in an index that are one slip away from the text, in their order. The
/// first sign is never the slip: a word is recognized by its beginning. `keys` is
/// [`crate::resource_keys`] of that index.
///
/// # Errors
/// Also if the search ended early with nothing: that does not say that nothing is close.
pub fn slips(
    prefix: &str,
    text: &str,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<Vec<String>, String> {
    let typed: Vec<char> = text.chars().collect();
    if !(LEAST..=MOST).contains(&typed.len()) {
        return Ok(Vec::new());
    }
    let head = format!("{prefix}{}", typed[0]);
    let mut rows = Rows {
        typed: &typed,
        name: Vec::new(),
        rows: vec![(0..=typed.len()).collect()],
    };
    let mut found = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..READS {
        let page = keys(&head, after.as_deref(), PAGE)?;
        for key in &page.keys {
            if after.as_ref().is_some_and(|after| key <= after) {
                continue;
            }
            let name = key.strip_prefix(prefix).ok_or("Not a key of this index")?;
            let signs: Vec<char> = name.chars().collect();
            after = Some(match rows.read(&signs) {
                Ok(is_slip) => {
                    if is_slip {
                        found.push(name.to_owned());
                    }
                    key.clone()
                }
                Err(rest) => format!("{prefix}{rest}"),
            });
        }
        if page.next.is_none() {
            return Ok(found);
        }
    }
    if found.is_empty() {
        return Err("Too many words begin like this text".into());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn near(text: &str, words: &[&str]) -> (Vec<String>, usize) {
        let mut all: Vec<_> = words.iter().map(|word| format!("form/{word}")).collect();
        all.sort();
        let reads = Cell::new(0);
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            reads.set(reads.get() + 1);
            assert!(after.is_none_or(|after| after.starts_with(prefix)));
            let left = all.iter().filter(|key| {
                key.starts_with(prefix) && after.is_none_or(|after| key.as_str() > after)
            });
            let keys: Vec<_> = left.take(limit + 1).cloned().collect();
            let next = (keys.len() > limit).then(|| keys[limit - 1].clone());
            let keys = keys.into_iter().take(limit).collect();
            Ok(ResourceKeyPage { keys, next })
        };
        (slips("form/", text, &keys).unwrap(), reads.get())
    }

    #[test]
    fn one_slip_is_found_and_two_are_not() {
        let words = [
            "premise", "premises", "promise", "precise", "receive", "relieve", "remise", "だるい",
        ];
        for (typed, meant) in [
            ("premse", vec!["premise"]),
            ("premisse", vec!["premise", "premises"]),
            ("premize", vec!["premise"]),
            ("recieve", vec!["receive", "relieve"]),
            ("だるぇい", vec!["だるい"]),
            ("premise", vec!["precise", "premises", "promise"]),
            ("prmse", vec![]),
            ("xremise", vec![]),
            ("pr", vec![]),
        ] {
            assert_eq!(near(typed, &words).0, meant, "{typed}");
        }
    }

    /// The jumps leave out nothing that comparing every word would find.
    #[test]
    fn every_word_that_is_one_slip_away_is_found() {
        let signs = ['a', 'b', 'c', 'é', '学'];
        let word = |mut number: usize, length: usize| -> String {
            let each = (0..length).map(|_| {
                let sign = signs[number % signs.len()];
                number /= signs.len();
                sign
            });
            each.collect()
        };
        let all: Vec<_> = (0..625).flat_map(|n| (3..6).map(move |length| (n * 7, length))).collect();
        let words: std::collections::BTreeSet<_> = all.iter().map(|&(n, l)| word(n, l)).collect();
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        for at in 0..200 {
            let text = word(at * 13, 4);
            let typed: Vec<char> = text.chars().collect();
            let is_near = |other: &&str| {
                let other: Vec<char> = other.chars().collect();
                let same = typed.iter().zip(&other).take_while(|(a, b)| a == b).count();
                let (a, b) = (&typed[same..], &other[same..]);
                same > 0
                    && a != b
                    && (a.get(1..) == b.get(1..)
                        || a.get(1..) == Some(b)
                        || Some(a) == b.get(1..)
                        || a.len() > 1 && b.len() > 1 && [a[1], a[0]] == b[..2] && a[2..] == b[2..])
            };
            let plain: Vec<_> = words.iter().copied().filter(is_near).collect();
            assert_eq!(near(&text, &words).0, plain, "{text}");
        }
    }

    #[test]
    fn words_that_only_begin_alike_are_jumped_over() {
        let mut words: Vec<_> = (0..5_000).map(|at| format!("pxx{at:04}")).collect();
        words.push("pzone".into());
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        let (found, reads) = near("pzoen", &words);
        assert_eq!(found, ["pzone"]);
        assert!(reads < 10, "{reads} reads");
    }
}
