//! What the front of an Anki card showed: the template filled in. Which link a review tested depends on it.
use crate::anki_text::{cell, files, furigana, plain, sounded};
use mlearn_core::{Cell, CellFile, history::Shown};

const LINES: usize = 16;
const LINE_CHARS: usize = 512;

/// The fields a front template names, in the order it shows them.
#[must_use]
pub fn names(template: &str) -> Vec<&str> {
    let tags = template.split("{{").skip(1);
    let tags = tags.filter_map(|rest| Some(rest.split_once("}}")?.0.trim()));
    let shown = tags.filter(|tag| !tag.starts_with(['#', '^', '/', '!']));
    let shown = shown.filter(|tag| !tag.starts_with("type:") && !tag.starts_with("hint:"));
    shown
        .map(|tag| tag.rsplit(':').next().unwrap_or(tag).trim())
        .collect()
}

/// Whether a front shows a field with a furigana filter. Then a bracket in it says how the signs before
/// it sound.
#[must_use]
pub fn is_annotated<'a>(mut fronts: impl Iterator<Item = &'a String>, name: &str) -> bool {
    fronts.any(|front| {
        let mut tags = front.split("{{").skip(1);
        tags.any(|rest| {
            let tag = rest.split_once("}}").map_or("", |(tag, _)| tag);
            let mut parts = tag.rsplit(':').map(str::trim);
            parts.next() == Some(name)
                && parts.any(|filter| matches!(filter, "furigana" | "kanji" | "kana"))
        })
    })
}

/// The values of a note's fields, each with its sounds above it where a front shows it so.
#[must_use]
pub fn values<'a>(
    fronts: impl Iterator<Item = &'a String> + Clone,
    names: &[String],
    values: &[String],
) -> Vec<String> {
    let values = values.iter().enumerate();
    let values = values.map(|(at, value)| match names.get(at) {
        Some(name) if value.contains('[') && is_annotated(fronts.clone(), name) => furigana(value),
        _ => value.clone(),
    });
    values.collect()
}

/// The same values as cells.
#[must_use]
pub fn cells<'a>(
    fronts: impl Iterator<Item = &'a String> + Clone,
    names: &[String],
    raw: &[String],
) -> Vec<Cell> {
    let values = values(fronts, names, raw);
    values.iter().map(|value| cell(value)).collect()
}

/// A front with its fields filled in.
struct Front {
    html: String,
    /// The fields behind a hint. Nobody knows whether somebody opened it.
    hints: Vec<String>,
}

/// Fills a front template in. Nothing for a template this cannot follow, such as a gap text.
fn render(template: &str, fields: &[(String, String)]) -> Option<Front> {
    let value = |name: &str| {
        let field = fields.iter().find(|(field, _)| field == name);
        field.map(|(_, value)| value.as_str())
    };
    let (mut out, mut hints) = (String::new(), Vec::new());
    // Sections that are open, and whether each is shown.
    let mut sections: Vec<(String, bool)> = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let shown = sections.iter().all(|(_, shown)| *shown);
        if shown {
            out.push_str(&rest[..start]);
        }
        let end = start + rest[start..].find("}}")?;
        let tag = rest[start + 2..end].trim();
        rest = &rest[end + 2..];
        let filled = |name: &str| value(name).is_some_and(|value| !value.trim().is_empty());
        if let Some(name) = tag.strip_prefix('#') {
            sections.push((name.trim().into(), filled(name.trim())));
        } else if let Some(name) = tag.strip_prefix('^') {
            sections.push((name.trim().into(), !filled(name.trim())));
        } else if let Some(name) = tag.strip_prefix('/') {
            let (open, _) = sections.pop()?;
            if open != name.trim() {
                return None;
            }
        } else if shown && !tag.starts_with('!') {
            let mut parts: Vec<_> = tag.split(':').map(str::trim).collect();
            let name = parts.pop()?;
            if parts.contains(&"cloze") {
                return None;
            }
            let value = value(name).unwrap_or_default();
            // A box to type into and a hint show nothing of the field.
            if parts.contains(&"hint") {
                if !value.trim().is_empty() {
                    hints.push(name.to_owned());
                }
            } else if parts.contains(&"kanji") {
                out.push_str(&plain(value));
            } else if parts.contains(&"kana") {
                out.push_str(&sounded(value).unwrap_or_else(|| value.to_owned()));
            } else if !parts.contains(&"type") {
                out.push_str(value);
            }
        }
    }
    if !sections.is_empty() {
        return None;
    }
    out.push_str(rest);
    Some(Front { html: out, hints })
}

/// What a front shows of a note. What its template writes on every card is no part of the note.
#[must_use]
pub fn of_note(template: &str, fields: &[(String, String)]) -> Option<Vec<Shown>> {
    let front = render(template, fields)?.shown();
    let empty: Vec<_> = fields
        .iter()
        .map(|(name, _)| (name.clone(), String::new()))
        .collect();
    let always = render(template, &empty).map(|bare| bare.shown());
    let always = always.unwrap_or_default();
    Some(
        front
            .into_iter()
            .filter(|one| !always.contains(one))
            .collect(),
    )
}

impl Front {
    /// Its lines, with the readings above them, its sounds and its hints.
    fn shown(&self) -> Vec<Shown> {
        let html = &self.html;
        let shown = |ch: &str, value: &str| Shown {
            ch: ch.into(),
            v: value.chars().take(LINE_CHARS).collect(),
            span: None,
            writing: None,
        };
        let sounds = files(html).into_iter().filter_map(|file| match file {
            CellFile::Sound(name) => Some(shown("sound", &name)),
            CellFile::Picture(_) => None,
        });
        let sounds: Vec<_> = sounds.collect();
        let lines = plain(html);
        let mut readings = sounded(html).unwrap_or_default();
        if readings == lines {
            readings.clear();
        }
        // A hint decides what is known about the help, so a long text does not push it out.
        let hints = self.hints.iter().map(|name| shown("hint", name));
        let lines = lines.lines().chain(readings.lines());
        let lines = lines.map(|line| shown("text", line));
        hints.chain(lines).chain(sounds).take(LINES).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(template: &str) -> Option<Vec<(String, String)>> {
        let fields = [
            ("Word", "<b>river</b>"),
            ("Sound", "[sound:river.mp3]"),
            ("Empty", " "),
        ];
        let fields = fields.map(|(name, value)| (name.to_owned(), value.to_owned()));
        Some(
            render(template, &fields)?
                .shown()
                .into_iter()
                .map(|shown| (shown.ch, shown.v))
                .collect(),
        )
    }

    #[test]
    fn a_front_shows_what_its_template_asks_for() {
        let text = |value: &str| ("text".to_owned(), value.to_owned());
        let sound = ("sound".to_owned(), "river.mp3".to_owned());
        assert_eq!(front("{{Word}}"), Some(vec![text("river")]));
        assert_eq!(front("{{ Sound }}"), Some(vec![sound.clone()]));
        assert_eq!(
            front("{{furigana:Word}}<br>{{Sound}}"),
            Some(vec![text("river"), sound.clone()])
        );
        assert_eq!(
            front("{{#Empty}}{{Word}}{{/Empty}}{{^Empty}}{{Sound}}{{/Empty}}"),
            Some(vec![sound])
        );
        assert_eq!(front("{{type:Word}}{{hint:Empty}}"), Some(vec![]));
        let hint = ("hint".to_owned(), "Word".to_owned());
        assert_eq!(front("{{hint:Word}}"), Some(vec![hint]));
        assert_eq!(front("{{cloze:Word}}"), None);
        assert_eq!(front("{{#Word}}open"), None);
    }

    #[test]
    fn a_reading_above_the_word_is_shown_where_the_filter_shows_it() {
        let lines = |template: &str| {
            let (names, template) = ([String::from("Word")], template.to_owned());
            let values = values([&template].into_iter(), &names, &["海岸[かいがん]".into()]);
            let fields = names.into_iter().zip(values).collect::<Vec<_>>();
            let shown = of_note(&template, &fields).unwrap().into_iter();
            shown.map(|one| one.v).collect::<Vec<_>>()
        };
        assert_eq!(lines("{{furigana:Word}}"), ["海岸", "かいがん"]);
        assert_eq!(lines("{{kanji:Word}}"), ["海岸"]);
        assert_eq!(lines("{{kana:Word}}"), ["かいがん"]);
        assert_eq!(lines("{{Word}}"), ["海岸[かいがん]"]);
    }

    #[test]
    fn what_every_card_of_a_type_says_is_no_part_of_the_note() {
        let fields = [("Word".to_owned(), "river".to_owned())];
        let front = of_note("What is this?<br>{{Word}}", &fields).unwrap();
        let lines: Vec<_> = front.iter().map(|shown| shown.v.as_str()).collect();
        assert_eq!(lines, ["river"]);
        assert_eq!(
            names("{{#Word}}{{furigana:Word}}{{/Word}} {{type:Back}}{{ Sound }}"),
            ["Word", "Sound"]
        );
    }
}
