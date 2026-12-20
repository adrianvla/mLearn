//! Anki field markup: plain text for v3 fields and the media files a field names.

fn entity(name: &str) -> Option<char> {
    match name {
        "nbsp" => Some(' '),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

fn skip_block(lower: &str, from: usize, tag: &str) -> usize {
    lower[from..]
        .find(&format!("</{tag}"))
        .and_then(|end| lower[from + end..].find('>').map(|close| from + end + close + 1))
        .unwrap_or(lower.len())
}

/// Visible text of a field: tags, scripts, comments and `[sound:...]` removed, entities decoded,
/// line breaks kept and other whitespace collapsed.
pub fn plain(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut index = 0;
    while index < html.len() {
        let rest = &html[index..];
        if rest.starts_with("<!--") {
            index += rest.find("-->").map_or(rest.len(), |end| end + 3);
        } else if rest.starts_with('<') {
            let close = rest.find('>').map_or(rest.len(), |end| end + 1);
            let tag = lower[index + 1..index + close]
                .trim_start_matches('/')
                .split(|c: char| !c.is_ascii_alphanumeric())
                .next()
                .unwrap_or_default()
                .to_owned();
            index = match tag.as_str() {
                "script" | "style" | "svg" => skip_block(&lower, index, &tag),
                _ => index + close,
            };
            if matches!(tag.as_str(), "br" | "div" | "p" | "li") {
                out.push('\n');
            }
        } else if rest.starts_with("[sound:") {
            index += rest.find(']').map_or(rest.len(), |end| end + 1);
        } else if rest.starts_with('&')
            && let Some(end) = rest[..rest.len().min(12)].find(';')
            && let Some(decoded) = entity(&rest[1..end])
        {
            out.push(decoded);
            index += end + 1;
        } else {
            let next = rest.chars().next().unwrap_or_default();
            out.push(next);
            index += next.len_utf8();
        }
    }
    out.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Media file names a field refers to, in document order, without duplicates.
pub fn media(html: &str) -> Vec<String> {
    let mut found: Vec<(usize, &str)> = Vec::new();
    let mut from = 0;
    while let Some(start) = html[from..].find("[sound:") {
        let begin = from + start + 7;
        let Some(end) = html[begin..].find(']') else { break };
        found.push((from + start, &html[begin..begin + end]));
        from = begin + end;
    }
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(start) = lower[from..].find("<img") {
        let tag_start = from + start;
        let tag_end = lower[tag_start..].find('>').map_or(lower.len(), |end| tag_start + end);
        if let Some(src) = lower[tag_start..tag_end].find("src=") {
            let value = &html[tag_start + src + 4..tag_end];
            let quoted = value.starts_with(['"', '\'']);
            let value = value.trim_start_matches(['"', '\'']);
            let end = if quoted {
                value.find(['"', '\''])
            } else {
                value.find(|c: char| c.is_whitespace() || c == '/')
            };
            found.push((tag_start, &value[..end.unwrap_or(value.len())]));
        }
        from = tag_end;
    }
    found.sort_by_key(|(position, _)| *position);
    let mut names: Vec<String> = Vec::new();
    for (_, name) in found {
        let name = name.trim();
        if !name.is_empty() && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_media_follow_anki_markup() {
        let field = "<div>gehen&nbsp;<b>(to go)</b></div><script>x()</script>[sound:gehen.mp3]<img src=\"walk.jpg\">";
        assert_eq!(plain(field), "gehen (to go)");
        assert_eq!(media(field), vec!["gehen.mp3", "walk.jpg"]);
        assert_eq!(plain("a<br>b &#x41;&lt;"), "a\nb A<");
        assert_eq!(media("<img src='a.png'>[sound:b.wav]<img src=a.png>"), vec!["a.png", "b.wav"]);
    }
}
