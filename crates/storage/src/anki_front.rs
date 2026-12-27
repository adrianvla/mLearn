//! What the front of an Anki card showed: the template filled in. Which link a review tested depends on it.
use crate::anki_text::{media, plain};
use mlearn_core::history::Shown;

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

/// Fills a front template in. Nothing for a template this cannot follow, such as a gap text.
pub fn render(template: &str, fields: &[(String, String)]) -> Option<String> {
    let value = |name: &str| {
        let field = fields.iter().find(|(field, _)| field == name);
        field.map(|(_, value)| value.as_str())
    };
    let mut out = String::new();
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
            // A box to type into and a hint show nothing of the field.
            if !parts.contains(&"type") && !parts.contains(&"hint") {
                out.push_str(value(name).unwrap_or_default());
            }
        }
    }
    if !sections.is_empty() {
        return None;
    }
    out.push_str(rest);
    Some(out)
}

/// What a front shows of a note. What its template writes on every card is no part of the note.
#[must_use]
pub fn of_note(template: &str, fields: &[(String, String)]) -> Option<Vec<Shown>> {
    let front = shown(&render(template, fields)?);
    let empty: Vec<_> = fields
        .iter()
        .map(|(name, _)| (name.clone(), String::new()))
        .collect();
    let always = render(template, &empty).map(|bare| shown(&bare));
    let always = always.unwrap_or_default();
    Some(
        front
            .into_iter()
            .filter(|one| !always.contains(one))
            .collect(),
    )
}

/// The lines and sounds of a finished front.
pub fn shown(html: &str) -> Vec<Shown> {
    let text = |value: &str| Shown {
        ch: "text".into(),
        v: value.chars().take(LINE_CHARS).collect(),
        span: None,
    };
    let sound = |value: &str| Shown {
        ch: "sound".into(),
        ..text(value)
    };
    let sounds: Vec<Shown> = media(html)
        .iter()
        .filter(|name| html.contains(&format!("[sound:{name}]")))
        .map(|name| sound(name))
        .collect();
    let lines = plain(html);
    let mut all: Vec<_> = lines.lines().map(text).chain(sounds).collect();
    all.truncate(LINES);
    all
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
        let html = render(template, &fields)?;
        Some(
            shown(&html)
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
        assert_eq!(front("{{hint:Word}}{{type:Word}}"), Some(vec![]));
        assert_eq!(front("{{cloze:Word}}"), None);
        assert_eq!(front("{{#Word}}open"), None);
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
