//! Which lines are chapters, and which column holds what. The package and the pack decide, not
//! the names of the columns.
use crate::{
    Result,
    matching::{Line, Matcher},
    table::{Row, Table},
    text::{fold, has_letters},
};
use std::collections::{BTreeMap, BTreeSet};

/// So many lines are enough to know the columns.
const SAMPLE: usize = 60;

/// What the caller fixes. Lines and columns count from 1.
#[derive(Clone, Debug, Default)]
pub struct HowToLayOut {
    pub word_column: Option<usize>,
    pub meaning_column: Option<usize>,
    pub form_columns: Option<Vec<usize>>,
    /// The line with the names of the columns; 0 if there is none.
    pub header_line: Option<usize>,
    pub chapter_lines: Vec<usize>,
    pub word_lines: Vec<usize>,
    /// For dates that are written without a year.
    pub year: Option<u16>,
}

#[derive(Debug)]
pub struct Placed {
    pub line: usize,
    pub text: Line,
    /// The first line of a table can be a heading that was not recognized.
    pub first: bool,
}

#[derive(Debug, Default)]
pub struct Chapter {
    pub title: Option<String>,
    pub date: Option<String>,
    pub lines: Vec<Placed>,
}

#[derive(Debug)]
pub struct Laid {
    pub title: Option<String>,
    pub chapters: Vec<Chapter>,
    pub assumed: Vec<String>,
}

pub fn lay_out(table: Table, matcher: &Matcher, how: &HowToLayOut) -> Result<Laid> {
    let mut assumed = table.assumed;
    let headings = headings(&table.rows, how);
    let words: Vec<&Row> = table
        .rows
        .iter()
        .filter(|row| !headings.contains(&row.line))
        .collect();
    let columns = columns(&words, matcher, how, &mut assumed)?;
    let header = match how.header_line {
        Some(0) => None,
        Some(line) => Some(line),
        None => header(&words, &columns, matcher),
    };
    if let Some(line) = header {
        assumed.push(format!("Line {line} has the names of the columns."));
    }
    let names = header.and_then(|line| words.iter().find(|row| row.line == line));
    let mut chapters = vec![Chapter::default()];
    let mut first = true;
    for row in &table.rows {
        if headings.contains(&row.line) {
            let title = row
                .whole
                .clone()
                .or_else(|| row.single().map(str::to_owned));
            let date = title.as_deref().and_then(|title| date(title, how.year));
            chapters.push(Chapter {
                title,
                date,
                lines: Vec::new(),
            });
        } else if names.is_none_or(|names| names.cells != row.cells) {
            let cell = |at: usize| row.cells.get(at).cloned().unwrap_or_default();
            let text = Line {
                word: cell(columns.word),
                meaning: columns.meaning.map(cell).unwrap_or_default(),
                forms: columns.forms.iter().map(|&at| cell(at)).collect(),
            };
            let line = Placed {
                line: row.line,
                text,
                first: first && header.is_none(),
            };
            chapters.last_mut().expect("a chapter").lines.push(line);
            first = false;
        }
    }
    // A heading with nothing under it at the top is the title of the list.
    let empty = |chapter: &Chapter| chapter.lines.is_empty();
    if chapters.first().is_some_and(empty) {
        chapters.remove(0);
    }
    let title = (chapters.len() > 1 && empty(&chapters[0])).then(|| chapters.remove(0).title);
    let named = chapters
        .iter()
        .filter_map(|chapter| chapter.title.as_deref());
    let named: Vec<_> = named.map(|title| format!("\"{title}\"")).collect();
    if named.is_empty() {
        assumed.push("The list has no chapters.".into());
    } else {
        assumed.push(format!("Chapters: {}.", named.join(", ")));
    }
    let undated = chapters
        .iter()
        .filter(|c| c.date.is_none() && c.title.as_deref().is_some_and(has_date));
    if undated.count() > 0 {
        assumed.push("A date without a year stays in the title. Give the year to use it.".into());
    }
    Ok(Laid {
        title: title.flatten(),
        chapters,
        assumed,
    })
}

/// `Chapter 3` or `3. Chapter`: a word and what counts.
fn numbered(text: &str) -> Option<(String, String)> {
    let mut words = text
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()));
    let (one, two) = (words.next()?, words.next()?);
    let digits = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
    let roman = |word: &str| !word.is_empty() && word.chars().all(|c| "IVX".contains(c));
    let letter = |word: &str| word.chars().count() == 1 && word.chars().all(char::is_uppercase);
    if digits(two) || roman(two) || letter(two) {
        Some((fold(one), two.to_owned()))
    } else {
        digits(one).then(|| (fold(two), one.to_owned()))
    }
}

fn headings(rows: &[Row], how: &HowToLayOut) -> BTreeSet<usize> {
    // Beside a separator, only a counted word can begin a heading: "3. word: meaning" is a line.
    let counted = |row: &Row| {
        let text = row.whole.as_deref().or_else(|| row.single())?;
        let starts_with_number = text.starts_with(|c: char| c.is_ascii_digit());
        (row.single().is_some() || !starts_with_number)
            .then(|| numbered(text))
            .flatten()
    };
    let mut series = BTreeMap::<String, BTreeSet<String>>::new();
    for (word, number) in rows.iter().filter_map(counted) {
        series.entry(word).or_default().insert(number);
    }
    let in_series = |row: &Row| counted(row).is_some_and(|(word, _)| series[&word].len() > 1);
    let begins = rows.iter().position(in_series);
    let mut found = BTreeSet::new();
    let mut before = None;
    for (at, row) in rows.iter().enumerate() {
        let after_gap = before.is_none_or(|line| line + 1 < row.line);
        before = Some(row.line);
        let alone = row.single().is_some() && after_gap;
        let heading = match begins {
            Some(first) => in_series(row) || at < first && alone,
            None => {
                alone || after_gap && counted(row).is_some_and(|(_, n)| n.parse::<u32>().is_ok())
            }
        };
        // A list of words without meanings has only single cells.
        let only_words = rows.iter().all(|row| row.single().is_some());
        if heading && !(only_words && begins.is_none()) {
            found.insert(row.line);
        }
    }
    found.extend(&how.chapter_lines);
    found.retain(|line| !how.word_lines.contains(line));
    found
}

#[derive(Debug)]
struct Columns {
    word: usize,
    meaning: Option<usize>,
    forms: Vec<usize>,
}

fn columns(
    rows: &[&Row],
    matcher: &Matcher,
    how: &HowToLayOut,
    assumed: &mut Vec<String>,
) -> Result<Columns> {
    let width = rows.iter().map(|row| row.cells.len()).max().unwrap_or(1);
    let asked = |column: Option<usize>| match column {
        Some(0) => Err("Columns count from 1.".to_owned()),
        Some(at) if at > width => Err(format!("The table has no column {at}.")),
        other => Ok(other.map(|at| at - 1)),
    };
    let (word, meaning) = (asked(how.word_column)?, asked(how.meaning_column)?);
    // 0 stands for no column with forms.
    let named = how.form_columns.iter().flatten().filter(|at| **at != 0);
    let named: Vec<usize> = named
        .filter_map(|at| asked(Some(*at)).transpose())
        .collect::<Result<_>>()?;
    if word.is_some() && word == meaning
        || [word, meaning]
            .iter()
            .flatten()
            .any(|at| named.contains(at))
    {
        return Err("One column cannot be two things.".into());
    }
    let free = |at: &usize| !named.contains(at);
    let sample: Vec<&&Row> = rows.iter().take(SAMPLE).collect();
    let cell = |row: &Row, at: usize| row.cells.get(at).cloned().unwrap_or_default();
    let filled = |at: usize| {
        sample
            .iter()
            .filter(|row| has_letters(&cell(row, at)))
            .count()
    };

    let mut best = (0, 0, None);
    for one in (0..width).filter(|at| free(at) && word.is_none_or(|word| word == *at)) {
        let others = (0..width).filter(|at| free(at) && *at != one);
        for other in others.filter(|at| meaning.is_none_or(|m| m == *at)) {
            let (mut fit, mut titles) = (0, 0);
            for row in &sample {
                let (together, title) =
                    matcher.belong_together(&cell(row, one), &cell(row, other))?;
                fit += usize::from(together);
                titles += usize::from(title);
            }
            // A column with plurals fits as well, but a dictionary has other titles.
            if (titles, fit) > (best.0, best.1) {
                best = (titles, fit, Some((one, other)));
            }
        }
    }
    let (word, meaning) = if let Some((one, other)) = best.2 {
        (one, Some(other))
    } else {
        let known = |at: usize| {
            sample
                .iter()
                .filter(|row| matcher.knows(&cell(row, at)))
                .count()
        };
        let word = word.unwrap_or_else(|| {
            let all = (0..width).filter(|at| free(at) && Some(*at) != meaning);
            all.rev().max_by_key(|at| known(*at)).unwrap_or(0)
        });
        let others = (0..width).rev().filter(|at| free(at) && *at != word);
        let others = others.filter(|at| filled(*at) > 0);
        (
            word,
            meaning.or_else(|| others.max_by_key(|at| filled(*at) - known(*at).min(filled(*at)))),
        )
    };
    // A column may be empty for many lines, so each is judged by the first lines that use it.
    let users = |at: usize| -> Vec<&&Row> {
        let rows = rows.iter().filter(|row| !cell(row, at).is_empty());
        rows.take(SAMPLE).collect()
    };
    let rest = (0..width).filter(|at| *at != word && Some(*at) != meaning);
    let rest = rest.filter(|at| !free(at) || !users(*at).is_empty());
    let (forms, unused): (Vec<usize>, Vec<usize>) = rest.partition(|at| {
        if how.form_columns.is_some() {
            return !free(at);
        }
        let users = users(*at);
        let about = users
            .iter()
            .filter(|row| matcher.is_about(&cell(row, *at), &cell(row, word)))
            .count();
        about * 10 >= users.len() * 6
    });
    if width > 1 {
        assumed.push(format!("Column {} has the words.", word + 1));
        if let Some(meaning) = meaning {
            assumed.push(format!("Column {} has the meanings.", meaning + 1));
        }
    }
    let mut say = |columns: &[usize], what: &str| {
        for at in columns {
            assumed.push(format!("Column {} {what}", at + 1));
        }
    };
    say(&forms, "has articles or forms of the words.");
    say(&unused, "is not used, such as examples or numbers.");
    Ok(Columns {
        word,
        meaning,
        forms,
    })
}

fn header(rows: &[&Row], columns: &Columns, matcher: &Matcher) -> Option<usize> {
    let row = rows.first()?;
    let cell = |row: &Row, at: usize| row.cells.get(at).cloned().unwrap_or_default();
    let (word, meaning) = (cell(row, columns.word), cell(row, columns.meaning?));
    if !has_letters(&word) || !has_letters(&meaning) {
        return None;
    }
    if row.cells.iter().any(|cell| matcher.names_language(cell)) {
        return Some(row.line);
    }
    // Without a pack nothing says what a language is called. Then a first line that the package
    // cannot read stands above lines that it can.
    let rest = &rows[1..rows.len().min(SAMPLE)];
    let known = rest
        .iter()
        .filter(|row| matcher.knows(&cell(row, columns.word)))
        .count();
    (matcher.pack.is_none()
        && !matcher.knows(&word)
        && rest.len() > 2
        && known * 10 >= rest.len() * 8)
        .then_some(row.line)
}

fn dates(text: &str) -> impl Iterator<Item = (Option<u16>, u8, u8)> + '_ {
    let words = text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'));
    words.filter_map(|word| {
        let word = word.trim_matches(['.', '-']);
        let parts: Vec<&str> = word.split(['.', '-']).collect();
        let small = |text: &str| text.parse::<u8>().ok();
        let (year, month, day) = match parts[..] {
            [y, m, d] if y.len() == 4 && word.contains('-') => {
                (y.parse().ok(), small(m)?, small(d)?)
            }
            [d, m] if word.contains('.') => (None, small(m)?, small(d)?),
            [d, m, y] if word.contains('.') => {
                let year = y.parse::<u16>().ok()?;
                (
                    Some(if y.len() == 2 { 2000 + year } else { year }),
                    small(m)?,
                    small(d)?,
                )
            }
            _ => return None,
        };
        let days = match month {
            2 => 29,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (1..=days).contains(&day).then_some((year, month, day))
    })
}

fn has_date(text: &str) -> bool {
    dates(text).next().is_some()
}

/// The first day in a heading: `11.01.2027` or `2027-01-11`.
fn date(text: &str, year: Option<u16>) -> Option<String> {
    let (own, month, day) = dates(text).next()?;
    Some(format!("{:04}-{month:02}-{day:02}", own.or(year)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_needs_a_year() {
        assert_eq!(date("Chapter 1 (from 11.01.)", None), None);
        assert_eq!(
            date("Chapter 1 (from 11.01.)", Some(2027)).unwrap(),
            "2027-01-11"
        );
        assert_eq!(date("2027-02-08: 3", None).unwrap(), "2027-02-08");
        assert_eq!(
            date("Chapter 1.4 and 45.13.", Some(2027)).unwrap(),
            "2027-04-01"
        );
    }
}
