//! Pictures of a book whose letters are drawn by whoever shows them.
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

/// Whether every attribute of an element can be read, and whether one of them names a language.
fn names_language(element: &BytesStart) -> Option<bool> {
    let mut is_named = false;
    for attribute in element.attributes() {
        is_named |= matches!(attribute.ok()?.key.as_ref(), "lang" | "xml:lang");
    }
    Some(is_named)
}

/// The same SVG in a writing, a checked language tag, if its root names no language. Nothing for one
/// that names its own, is broken or is not in UTF-8: that is shown as the book has it.
#[must_use]
pub fn svg_in_writing(bytes: &[u8], tag: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mark = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut reader = Reader::from_str(&text[mark..]);
    // How many elements are open, and where the name of the root ends.
    let (mut open, mut root) = (0_usize, None);
    loop {
        let start = mark + usize::try_from(reader.buffer_position()).ok()?;
        let event = reader.read_event().ok()?;
        match &event {
            Event::Start(element) | Event::Empty(element) => {
                let is_named = names_language(element)?;
                if open == 0 {
                    let is_picture = element.local_name().as_ref() == "svg";
                    if root.is_some() || is_named || !is_picture {
                        return None;
                    }
                    root = Some(start + 1 + element.name().as_ref().len());
                }
                open += usize::from(matches!(event, Event::Start(_)));
            }
            Event::End(_) => open = open.checked_sub(1)?,
            Event::Decl(declaration) => {
                if let Some(encoding) = declaration.encoding()
                    && !encoding.ok()?.eq_ignore_ascii_case("utf-8")
                {
                    return None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let (before, after) = text.split_at_checked(root.filter(|_| open == 0)?)?;
    Some(format!("{before} xml:lang=\"{tag}\"{after}").into_bytes())
}
