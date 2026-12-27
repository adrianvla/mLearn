//! From an untrusted file to rows of cells. A refusal is one plain sentence.
use crate::{Result, text::is_dash, xlsx};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

pub const MAX_FILE: u64 = 8 * 1024 * 1024;
pub const MAX_ROWS: usize = 5000;
pub const MAX_COLUMNS: usize = 32;
pub const MAX_CELL: usize = 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Counted from 1, as the file does.
    pub line: usize,
    pub cells: Vec<String>,
    /// The whole line of a list that was pasted. In a table a line has only its cells.
    pub whole: Option<String>,
}

impl Row {
    /// The text of a row that has only one filled cell, or of a pasted line.
    pub fn single(&self) -> Option<&str> {
        let mut filled = self.cells.iter().filter(|cell| !cell.is_empty());
        let first = filled.next()?;
        filled.next().is_none().then_some(first)
    }
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(String::is_empty)
    }
}

#[derive(Debug)]
pub struct Table {
    pub rows: Vec<Row>,
    pub assumed: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct HowToRead {
    pub encoding: Option<String>,
    pub separator: Option<String>,
    pub sheet: Option<String>,
}

pub fn table(bytes: &[u8], how: &HowToRead) -> Result<Table> {
    if bytes.len() as u64 > MAX_FILE {
        return Err("The file is larger than 8 MB.".into());
    }
    let mut table = if bytes.starts_with(b"PK") {
        xlsx::table(bytes, how.sheet.as_deref())?
    } else if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err(
            "This is an old or locked Excel file. Save it as .xlsx or CSV without a password."
                .into(),
        );
    } else {
        text_table(bytes, how)?
    };
    table.rows.retain(|row| !row.is_empty());
    check(&table.rows)?;
    Ok(table)
}

fn check(rows: &[Row]) -> Result<()> {
    if rows.is_empty() {
        return Err("The file has no lines with text.".into());
    }
    if rows.len() > MAX_ROWS {
        return Err(format!("The list has more than {MAX_ROWS} lines."));
    }
    for row in rows {
        if row.cells.len() > MAX_COLUMNS {
            return Err(format!(
                "Line {} has more than {MAX_COLUMNS} columns.",
                row.line
            ));
        }
        if row.cells.iter().any(|cell| cell.chars().count() > MAX_CELL) {
            return Err(format!(
                "Line {} has a cell with more than {MAX_CELL} characters.",
                row.line
            ));
        }
    }
    Ok(())
}

/// No line breaks or other control characters, and no blanks around it.
pub fn clean(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{feff}' | '\u{200b}' | '\u{00ad}'))
        .collect();
    plain.trim().to_owned()
}

fn decode(bytes: &[u8], name: Option<&str>) -> Result<(String, &'static Encoding, bool)> {
    let zeros = |odd: usize| {
        bytes
            .iter()
            .skip(odd)
            .step_by(2)
            .filter(|b| **b == 0)
            .count()
    };
    let (encoding, told) = if let Some(name) = name {
        let found = Encoding::for_label(name.as_bytes());
        (
            found.ok_or_else(|| format!("There is no encoding with the name {name}."))?,
            true,
        )
    } else if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        (encoding, true)
    } else if zeros(1) * 4 > bytes.len() {
        (UTF_16LE, false)
    } else if zeros(0) * 4 > bytes.len() {
        (UTF_16BE, false)
    } else if std::str::from_utf8(bytes).is_ok() {
        (UTF_8, true)
    } else {
        (WINDOWS_1252, false)
    };
    let (text, encoding, broken) = encoding.decode(bytes);
    if broken || text.contains('\0') {
        return Err(format!("The file is not a text in {}.", encoding.name()));
    }
    Ok((text.into_owned(), encoding, told))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Separator {
    /// Cells as a spreadsheet writes them, with quotes.
    Table(u8),
    /// The first place in a line.
    Sign(char),
    /// A dash with blanks around it.
    Dash,
}

const SEPARATORS: [(Separator, &str); 7] = [
    (Separator::Table(b'\t'), "tab"),
    (Separator::Table(b';'), ";"),
    (Separator::Sign('|'), "|"),
    (Separator::Sign('='), "="),
    (Separator::Sign(':'), ":"),
    (Separator::Dash, "-"),
    (Separator::Table(b','), ","),
];

impl Separator {
    /// Where it stands in a line: before it and after it.
    fn split(self, line: &str, usual_dash: char) -> Option<(&str, &str)> {
        match self {
            Self::Table(sign) => line.split_once(char::from(sign)),
            // A colon separates only before a blank or at the end: not in 10:30.
            Self::Sign(':') => line
                .match_indices(':')
                .find(|(at, _)| {
                    line[at + 1..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
                })
                .map(|(at, _)| (&line[..at], &line[at + 1..])),
            Self::Sign(sign) => line.split_once(sign),
            Self::Dash => {
                let places = || {
                    line.char_indices().filter(|(at, c)| {
                        let after = line[at + c.len_utf8()..].chars().next();
                        // In "word, - - meaning" the first dash belongs to the word.
                        let rest = line[at + c.len_utf8()..].trim_start();
                        let again = rest.strip_prefix(is_dash);
                        is_dash(*c)
                            && !again.is_some_and(|rest| rest.starts_with(char::is_whitespace))
                            && line[..*at].ends_with(char::is_whitespace)
                            && after.is_none_or(char::is_whitespace)
                    })
                };
                let usual = places().find(|(_, c)| *c == usual_dash);
                let (at, c) = usual.or_else(|| places().next())?;
                Some((&line[..at], &line[at + c.len_utf8()..]))
            }
        }
    }
}

fn text_table(bytes: &[u8], how: &HowToRead) -> Result<Table> {
    let (text, encoding, told) = decode(bytes, how.encoding.as_deref())?;
    let mut assumed = Vec::new();
    if !told {
        assumed.push(format!("The text is written in {}.", encoding.name()));
    }
    let lines: Vec<&str> = text.lines().collect();
    let filled: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let count = |sign: char| {
        let is_it = |line: &&&str| {
            line.contains(&format!(" {sign} ")) || line.ends_with(&format!(" {sign}"))
        };
        filled.iter().filter(is_it).count()
    };
    let usual_dash = ['–', '—', '-']
        .into_iter()
        .rev()
        .max_by_key(|c| count(*c))
        .unwrap_or('-');
    let separator = match how.separator.as_deref() {
        Some("none") => None,
        Some(name) => {
            let known = SEPARATORS.iter().find(|(_, known)| *known == name);
            let known = known.ok_or("A separator is one of: tab ; | = : - , none")?;
            Some(known.0)
        }
        None => {
            let hits = |one: Separator| {
                filled
                    .iter()
                    .filter(|l| one.split(l, usual_dash).is_some())
                    .count()
            };
            let best = SEPARATORS.iter().rev().max_by_key(|(one, _)| hits(*one));
            let best = best.filter(|(one, _)| hits(*one) * 2 > filled.len());
            assumed.push(match best {
                Some((_, name)) => format!("The columns are separated by \"{name}\"."),
                None => "Every line is one word, without a meaning beside it.".into(),
            });
            best.map(|(one, _)| *one)
        }
    };
    let rows = match separator {
        Some(Separator::Table(sign)) => cells(&text, sign)?,
        other => lines
            .iter()
            .enumerate()
            .map(|(at, line)| {
                let split = other.and_then(|one| one.split(line, usual_dash));
                let cells = match split {
                    Some((before, after)) => vec![clean(before), clean(after)],
                    None => vec![clean(line)],
                };
                Row {
                    line: at + 1,
                    cells,
                    whole: Some(clean(line)),
                }
            })
            .collect(),
    };
    Ok(Table { rows, assumed })
}

fn cells(text: &str, sign: u8) -> Result<Vec<Row>> {
    // The reader counts lines one too low after a line end of two characters.
    let text = text.replace("\r\n", "\n");
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(sign)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| "The table cannot be read as text with columns.")?;
        let line = record.position().map_or(0, |at| at.line() as usize);
        rows.push(Row {
            line,
            cells: record.iter().map(clean).collect(),
            whole: None,
        });
        if rows.len() > MAX_ROWS * 4 {
            return Err(format!("The list has more than {MAX_ROWS} lines."));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Table {
        table(bytes, &HowToRead::default()).unwrap()
    }
    fn first(bytes: &[u8]) -> Vec<String> {
        read(bytes).rows[0].cells.clone()
    }

    #[test]
    fn encodings_and_separators_are_found() {
        assert_eq!(first(b"T\xfcr;la porte\r\n"), ["Tür", "la porte"]);
        let wide: Vec<u8> = "Tür\tla porte\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(first(&wide), ["Tür", "la porte"]);
        assert_eq!(
            first("Ei, -er : l'œuf\nTür, -en: la porte".as_bytes()),
            ["Ei, -er", "l'œuf"]
        );
        assert_eq!(first(b"\"a; b\";c\nd;e"), ["a; b", "c"]);
        let lines = read(b"a;b\r\nc;d\r\n;\r\ne;f\r\n").rows;
        assert_eq!(
            lines.iter().map(|row| row.line).collect::<Vec<_>>(),
            [1, 2, 4]
        );
        // One line with another dash, and a dash that belongs to the word.
        let dashes = read("Wagen, – – la voiture\nTür - la porte\nEi – l'œuf".as_bytes());
        assert_eq!(dashes.rows[0].cells, ["Wagen, –", "la voiture"]);
        assert_eq!(dashes.rows[1].cells, ["Tür", "la porte"]);
    }

    #[test]
    fn a_table_that_is_too_large_is_refused_in_one_sentence() {
        let refused = |bytes: &[u8]| table(bytes, &HowToRead::default()).unwrap_err();
        assert_eq!(
            refused(&vec![b'a'; MAX_FILE as usize + 1]),
            "The file is larger than 8 MB."
        );
        assert_eq!(
            refused("a;b\n".repeat(MAX_ROWS + 1).as_bytes()),
            "The list has more than 5000 lines."
        );
        assert_eq!(
            refused(";a".repeat(40).as_bytes()),
            "Line 1 has more than 32 columns."
        );
        let long = format!("a;{}", "b".repeat(MAX_CELL + 1));
        assert_eq!(
            refused(long.as_bytes()),
            "Line 1 has a cell with more than 1000 characters."
        );
        assert_eq!(refused(b" \n\n"), "The file has no lines with text.");
    }
}
