//! The first sheet of an .xlsx file. Nothing in it is run, followed or expanded.
use crate::{
    Result,
    table::{MAX_CELL, MAX_COLUMNS, MAX_ROWS, Row, Table, clean},
};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesRef, BytesStart, Event},
};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};
use zip::ZipArchive;

const MAX_PARTS: usize = 500;
/// All parts that are read, together.
const MAX_UNPACKED: u64 = 32 * 1024 * 1024;
/// How many times its packed size a part may have.
const MAX_RATIO: u64 = 150;

const DAMAGED: &str = "The Excel file is damaged and cannot be read.";

fn damaged<E>(_: E) -> String {
    DAMAGED.into()
}

struct Parts<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    unpacked: u64,
}

impl Parts<'_> {
    /// The limits hold for what really comes out, not for what the file says about itself.
    fn read(&mut self, name: &str) -> Result<Option<String>> {
        let part = match self.archive.by_name(name) {
            Ok(part) => part,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(error) => return Err(damaged(error)),
        };
        let ratio = part.compressed_size().max(1024) * MAX_RATIO;
        let left = (MAX_UNPACKED - self.unpacked).min(ratio);
        let mut bytes = Vec::new();
        part.take(left + 1)
            .read_to_end(&mut bytes)
            .map_err(damaged)?;
        if bytes.len() as u64 > left {
            return Err("The Excel file unpacks to far more than a word list needs.".into());
        }
        self.unpacked += bytes.len() as u64;
        String::from_utf8(bytes).map(Some).map_err(damaged)
    }
}

fn attribute(tag: &BytesStart, name: &str) -> Result<Option<String>> {
    for one in tag.attributes() {
        let one = one.map_err(damaged)?;
        if one.key.as_ref() == name {
            let value = one
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(damaged)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn next<'a>(reader: &mut Reader<&'a [u8]>) -> Result<Event<'a>> {
    match reader.read_event().map_err(damaged)? {
        Event::DocType(_) => {
            Err("The Excel file defines its own XML entities, which is not allowed.".into())
        }
        event => Ok(event),
    }
}

fn sign(reference: &BytesRef) -> Result<char> {
    if let Some(sign) = reference.resolve_char_ref().map_err(damaged)? {
        return Ok(sign);
    }
    match reference.xml10_content().as_ref() {
        "amp" => Ok('&'),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        _ => Err(DAMAGED.into()),
    }
}

/// Name and part of each sheet, in the order of the file.
fn sheets(parts: &mut Parts) -> Result<Vec<(String, String)>> {
    let mut targets = BTreeMap::new();
    let links = parts.read("xl/_rels/workbook.xml.rels")?.ok_or(DAMAGED)?;
    let mut reader = Reader::from_str(&links);
    loop {
        match next(&mut reader)? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship" =>
            {
                // A link that leads out of the file is never followed.
                let outside = attribute(&tag, "TargetMode")?.is_some_and(|mode| mode == "External");
                if let (Some(id), Some(target), false) =
                    (attribute(&tag, "Id")?, attribute(&tag, "Target")?, outside)
                {
                    let inside = target
                        .strip_prefix('/')
                        .map_or_else(|| format!("xl/{target}"), str::to_owned);
                    targets.insert(id, inside);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let book = parts.read("xl/workbook.xml")?.ok_or(DAMAGED)?;
    let mut reader = Reader::from_str(&book);
    let mut sheets = Vec::new();
    loop {
        match next(&mut reader)? {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "sheet" => {
                let id = attribute(&tag, "r:id")?.ok_or(DAMAGED)?;
                let name = attribute(&tag, "name")?.unwrap_or_default();
                if let Some(target) = targets.get(&id) {
                    sheets.push((name, target.clone()));
                }
            }
            Event::Eof => return Ok(sheets),
            _ => {}
        }
    }
}

/// Every shared text. The reading help above letters (`rPh`) is not part of it.
fn shared(xml: &str) -> Result<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let (mut all, mut text, mut open, mut help) = (Vec::new(), String::new(), false, false);
    loop {
        match next(&mut reader)? {
            Event::Start(tag) => match tag.local_name().as_ref() {
                "si" => text.clear(),
                "t" => open = !help,
                "rPh" => help = true,
                _ => {}
            },
            Event::End(tag) => match tag.local_name().as_ref() {
                "si" => all.push(std::mem::take(&mut text)),
                "t" => open = false,
                "rPh" => help = false,
                _ => {}
            },
            Event::Empty(tag) if tag.local_name().as_ref() == "si" => all.push(String::new()),
            Event::Text(part) if open => text.push_str(&part.xml10_content()),
            Event::CData(part) if open => text.push_str(&part.xml10_content()),
            Event::GeneralRef(reference) if open => text.push(sign(&reference)?),
            Event::Eof => return Ok(all),
            _ => {}
        }
    }
}

/// `C12` is column 2 (from 0) and row 12.
fn place(name: &str) -> Option<(usize, usize)> {
    let letters = name.bytes().take_while(u8::is_ascii_uppercase).count();
    if !(1..=3).contains(&letters) {
        return None;
    }
    let column = name[..letters]
        .bytes()
        .fold(0, |sum, b| sum * 26 + usize::from(b - b'A') + 1);
    Some((column - 1, name[letters..].parse().ok()?))
}

#[derive(Default)]
struct Cell {
    column: usize,
    kind: String,
    value: String,
    formula: bool,
}

pub fn table(bytes: &[u8], wanted: Option<&str>) -> Result<Table> {
    let archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
    if archive.len() > MAX_PARTS {
        return Err("The Excel file has too many parts.".into());
    }
    let mut parts = Parts {
        archive,
        unpacked: 0,
    };
    let sheets = sheets(&mut parts)?;
    let mut assumed = Vec::new();
    let (name, part) = match wanted {
        Some(name) => sheets
            .iter()
            .find(|(one, _)| one == name)
            .ok_or_else(|| format!("The Excel file has no sheet with the name {name}."))?,
        None => sheets.first().ok_or("The Excel file has no sheet.")?,
    };
    if wanted.is_none() && sheets.len() > 1 {
        assumed.push(format!(
            "Only the first of {} sheets is read: {name}.",
            sheets.len()
        ));
    }
    let texts = match parts.read("xl/sharedStrings.xml")? {
        Some(xml) => shared(&xml)?,
        None => Vec::new(),
    };
    let xml = parts.read(part)?.ok_or(DAMAGED)?;
    let (rows, formulas) = rows(&xml, &texts)?;
    if formulas > 0 {
        assumed.push(format!("{formulas} cells with a formula are left out."));
    }
    Ok(Table { rows, assumed })
}

fn rows(xml: &str, texts: &[String]) -> Result<(Vec<Row>, usize)> {
    let mut reader = Reader::from_str(xml);
    let (mut rows, mut formulas) = (Vec::<Row>::new(), 0);
    let (mut line, mut cell, mut open) = (0, Cell::default(), false);
    loop {
        match next(&mut reader)? {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "row" => {
                line = match attribute(&tag, "r")? {
                    Some(number) => number.parse().map_err(damaged)?,
                    None => line + 1,
                };
                if rows.len() >= MAX_ROWS * 4 {
                    return Err(format!("The list has more than {MAX_ROWS} lines."));
                }
                rows.push(Row {
                    line,
                    cells: Vec::new(),
                    whole: None,
                });
            }
            Event::Start(tag) => match tag.local_name().as_ref() {
                "c" => {
                    let after = rows.last().ok_or(DAMAGED)?.cells.len();
                    let column = match attribute(&tag, "r")? {
                        Some(name) => place(&name).ok_or(DAMAGED)?.0,
                        None => after,
                    };
                    let kind = attribute(&tag, "t")?.unwrap_or_default();
                    cell = Cell {
                        column,
                        kind,
                        ..Cell::default()
                    };
                }
                "v" | "t" => open = true,
                "f" => cell.formula = true,
                _ => {}
            },
            Event::Empty(tag) if tag.local_name().as_ref() == "f" => cell.formula = true,
            Event::End(tag) => match tag.local_name().as_ref() {
                "v" | "t" => open = false,
                "c" => {
                    let row = rows.last_mut().ok_or(DAMAGED)?;
                    let cell = std::mem::take(&mut cell);
                    if cell.formula {
                        formulas += 1;
                        continue;
                    }
                    let value = if cell.kind == "s" {
                        let at: usize = cell.value.trim().parse().map_err(damaged)?;
                        texts.get(at).ok_or(DAMAGED)?.clone()
                    } else {
                        cell.value
                    };
                    let value = clean(&value);
                    if value.is_empty() {
                        continue;
                    }
                    if cell.column >= MAX_COLUMNS {
                        return Err(format!(
                            "Line {} has more than {MAX_COLUMNS} columns.",
                            row.line
                        ));
                    }
                    if row.cells.len() <= cell.column {
                        row.cells.resize(cell.column + 1, String::new());
                    }
                    row.cells[cell.column] = value;
                }
                _ => {}
            },
            Event::Text(part) if open => cell.value.push_str(&part.xml10_content()),
            Event::CData(part) if open => cell.value.push_str(&part.xml10_content()),
            Event::GeneralRef(reference) if open => cell.value.push(sign(&reference)?),
            Event::Eof => return Ok((rows, formulas)),
            _ => {}
        }
        if cell.value.len() > MAX_CELL * 8 {
            return Err(format!(
                "Line {line} has a cell with more than {MAX_CELL} characters."
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    const LINKS: &str =
        r#"<Relationships><Relationship Id="r1" Target="worksheets/sheet1.xml"/></Relationships>"#;
    const BOOK: &str =
        r#"<workbook xmlns:r="r"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#;

    fn file(sheet: &str) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in [
            ("xl/_rels/workbook.xml.rels", LINKS),
            ("xl/workbook.xml", BOOK),
            ("xl/worksheets/sheet1.xml", sheet),
        ] {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(text.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn cells_keep_their_place_and_a_formula_is_left_out() {
        let sheet = r#"<worksheet><sheetData><row r="3"><c r="B3" t="inlineStr"><is><t>Ei &amp; Tür</t></is></c>
            <c r="C3"><f>1+1</f><v>2</v></c></row></sheetData></worksheet>"#;
        let table = table(&file(sheet), None).unwrap();
        assert_eq!(
            (table.rows[0].line, &table.rows[0].cells[..]),
            (3, &["".into(), "Ei & Tür".into()][..])
        );
        assert_eq!(table.assumed, ["1 cells with a formula are left out."]);
    }

    #[test]
    fn a_damaged_file_a_bomb_and_own_entities_are_refused() {
        let good = file("<worksheet><sheetData/></worksheet>");
        assert_eq!(table(&good[..good.len() / 2], None).unwrap_err(), DAMAGED);
        let bomb = format!("<worksheet>{}</worksheet>", " ".repeat(20_000_000));
        let refused = table(&file(&bomb), None).unwrap_err();
        assert_eq!(
            refused,
            "The Excel file unpacks to far more than a word list needs."
        );
        let own = r#"<!DOCTYPE a [<!ENTITY b "c">]><worksheet><sheetData/></worksheet>"#;
        assert!(table(&file(own), None).unwrap_err().contains("entities"));
        let unknown = r#"<worksheet><sheetData><row r="1"><c r="A1" t="str"><v>&b;</v></c></row></sheetData></worksheet>"#;
        assert_eq!(table(&file(unknown), None).unwrap_err(), DAMAGED);
    }
}
