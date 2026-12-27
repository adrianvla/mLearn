//! What the front of an Anki card showed: the template filled in, or the finished front that a
//! running Anki sends. Which link a review tested depends on it.
use crate::anki_text::{media, plain};
use mlearn_core::history::Shown;

const LINES: usize = 16;
const LINE_CHARS: usize = 512;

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

/// The lines and sounds of a finished front.
pub fn shown(html: &str) -> Vec<Shown> {
    let text = |value: &str| Shown {
        ch: "text".into(),
        v: value.chars().take(LINE_CHARS).collect(),
        span: None,
        writing: None,
    };
    let sound = |value: &str| Shown {
        ch: "sound".into(),
        ..text(value)
    };
    let mut bare = String::with_capacity(html.len());
    let mut sounds: Vec<Shown> = media(html)
        .iter()
        .filter(|name| html.contains(&format!("[sound:{name}]")))
        .map(|name| sound(name))
        .collect();
    let mut rest = html;
    // A running Anki replaces each sound by a play button.
    while let Some(start) = rest.find("[anki:play:") {
        bare.push_str(&rest[..start]);
        let Some(end) = rest[start..].find(']') else {
            break;
        };
        sounds.push(sound(&rest[start + 1..start + end]));
        rest = &rest[start + end + 1..];
    }
    bare.push_str(rest);
    let lines = plain(&bare);
    let mut all: Vec<_> = lines.lines().map(text).chain(sounds).collect();
    all.truncate(LINES);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(template: &str) -> Option<Vec<(String, String)>> {
        let fields = [("Word", "<b>river</b>"), ("Sound", "[sound:river.mp3]"), ("Empty", " ")];
        let fields = fields.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let html = render(template, &fields)?;
        Some(shown(&html).into_iter().map(|shown| (shown.ch, shown.v)).collect())
    }

    #[test]
    fn a_front_shows_what_its_template_asks_for() {
        let text = |value: &str| ("text".to_owned(), value.to_owned());
        let sound = ("sound".to_owned(), "river.mp3".to_owned());
        assert_eq!(front("{{Word}}"), Some(vec![text("river")]));
        assert_eq!(front("{{ Sound }}"), Some(vec![sound.clone()]));
        assert_eq!(front("{{furigana:Word}}<br>{{Sound}}"), Some(vec![text("river"), sound.clone()]));
        assert_eq!(front("{{#Empty}}{{Word}}{{/Empty}}{{^Empty}}{{Sound}}{{/Empty}}"), Some(vec![sound]));
        assert_eq!(front("{{hint:Word}}{{type:Word}}"), Some(vec![]));
        assert_eq!(front("{{cloze:Word}}"), None);
        assert_eq!(front("{{#Word}}open"), None);
    }

    #[test]
    fn a_finished_front_of_a_running_anki_is_read_the_same_way() {
        let html = "<style>.card { color: red }</style><div>river</div>[anki:play:q:0]";
        let read: Vec<_> = shown(html).into_iter().map(|shown| (shown.ch, shown.v)).collect();
        assert_eq!(
            read,
            [("text".to_owned(), "river".to_owned()), ("sound".to_owned(), "anki:play:q:0".to_owned())]
        );
    }
}
