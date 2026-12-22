use super::*;
use xml::{Node, Piece};
/// Appends source text as rendered HTML reads it: outside `pre`, a run of XML whitespace
/// (hard wraps, indentation) is one space, and none opens a block or follows a line break.
pub(super) fn push_text(text: &mut String, value: &str, preserve: bool) {
    if preserve {
        text.push_str(value);
        return;
    }
    for character in value.chars() {
        if matches!(character, ' ' | '\t' | '\n' | '\r') {
            if !text.is_empty() && !text.ends_with([' ', '\n']) {
                text.push(' ');
            }
        } else {
            text.push(character);
        }
    }
}
pub(super) fn inline(
    node: &Node,
    text: &mut String,
    readings: &mut Vec<Reading>,
    anchors: &mut Vec<(String, usize)>,
    limits: Limits,
    preserve: bool,
) -> Result<(), Error> {
    if !matches!(
        node.name.as_str(),
        "head" | "script" | "style" | "rt" | "rp"
    ) && let Some(id) = node.attrs.get("id")
    {
        anchors.push((id.clone(), text.len()));
    }
    match node.name.as_str() {
        "head" | "script" | "style" | "rt" | "rp" => return Ok(()),
        "rtc" | "table" | "math" | "audio" | "video" | "iframe" | "object" => {
            return Err(Error::Unsupported("complex XHTML content"));
        }
        "br" => {
            text.push('\n');
            return check(text.len(), limits.block_bytes, "canonical block bytes");
        }
        "ruby" => {
            if !node.elements().any(|n| n.name == "rt")
                || node.descendants("ruby").count() != 1
                || node
                    .descendants("*")
                    .any(|n| matches!(n.name.as_str(), "rtc" | "img" | "svg"))
            {
                return Err(Error::Unsupported("complex ruby grouping"));
            }
            // Each base run is annotated by the `rt` that follows it, so per-character
            // ruby (`一<rt>いつ</rt>瞬<rt>しゆん</rt>`) keeps one reading per base.
            let mut start = ByteOffset(text.len());
            for piece in &node.children {
                match piece {
                    Piece::Text(value) => push_text(text, value, preserve),
                    Piece::Element(child) if child.name == "rt" => {
                        let annotation = child.text();
                        check(annotation.len(), limits.block_bytes, "ruby bytes")?;
                        if text.len() == start.0 {
                            return Err(invalid("ruby reading without base text"));
                        }
                        readings.push(Reading {
                            start,
                            end: ByteOffset(text.len()),
                            text: annotation,
                        });
                        start = ByteOffset(text.len());
                    }
                    Piece::Element(child) => {
                        inline(child, text, readings, anchors, limits, preserve)?
                    }
                }
            }
        }
        _ => {
            for piece in &node.children {
                match piece {
                    Piece::Text(value) => push_text(text, value, preserve),
                    Piece::Element(child) => {
                        inline(child, text, readings, anchors, limits, preserve)?
                    }
                }
                check(text.len(), limits.block_bytes, "canonical block bytes")?;
            }
        }
    }
    check(text.len(), limits.block_bytes, "canonical block bytes")
}
