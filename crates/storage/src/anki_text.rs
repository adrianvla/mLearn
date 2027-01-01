//! Anki field markup: what a field says, how it sounds and the files it names.
use mlearn_core::{Cell, CellFile, Markup};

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

/// Where the reading that begins here ends. HTML lets its closing tag be left out.
fn skip_reading(lower: &str, from: usize) -> usize {
    let ends = ["</rt", "</rp", "<rt", "<rp", "<rb", "</ruby"];
    let ends = ends.iter().filter_map(|end| lower[from..].find(end));
    let Some(end) = ends.min().map(|end| from + end) else {
        return lower.len();
    };
    if lower[end..].starts_with("</r") && !lower[end..].starts_with("</ruby") {
        lower[end..]
            .find('>')
            .map_or(lower.len(), |close| end + close + 1)
    } else {
        end
    }
}

/// What Anki makes of a field that a card shows with one of its furigana filters: `海岸[かいがん]`
/// says how the signs before the bracket sound, back to a space.
#[must_use]
pub fn furigana(field: &str) -> String {
    let field = field.replace("&nbsp;", " ");
    let mut out = String::with_capacity(field.len());
    let mut rest = field.as_str();
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|close| open + close) else {
            break;
        };
        let (before, reading) = (&rest[..open], &rest[open + 1..close]);
        let start = before.rfind([' ', '>']).map_or(0, |at| at + 1);
        let base = &before[start..];
        if base.is_empty() || reading.is_empty() || reading.starts_with("sound:") {
            out.push_str(&rest[..=close]);
        } else {
            out.push_str(before[..start].strip_suffix(' ').unwrap_or(&before[..start]));
            out.push_str(&format!("<ruby>{base}<rt>{reading}</rt></ruby>"));
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// How a field with readings above its signs sounds: each reading in the place of its signs.
#[must_use]
pub fn sounded(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let (mut from, mut has_any) = (0, false);
    while let Some(start) = lower[from..].find("<ruby").map(|start| from + start) {
        let end = lower[start..].find("</ruby").map_or(lower.len(), |end| start + end);
        out.push_str(&html[from..start]);
        let mut at = start;
        while let Some(open) = lower[at..end].find("<rt").map(|open| at + open) {
            let begin = lower[open..end].find('>').map_or(end, |close| open + close + 1);
            let close = lower[begin..end].find(['<']).map_or(end, |close| begin + close);
            has_any |= !html[begin..close].trim().is_empty();
            out.push_str(&html[begin..close]);
            at = close;
        }
        from = lower[end..].find('>').map_or(lower.len(), |close| end + close + 1);
    }
    out.push_str(&html[from..]);
    has_any.then(|| plain(&out))
}

/// Visible text of a field: tags, scripts, comments, readings above other signs and `[sound:...]`
/// removed, entities decoded, line breaks kept and other whitespace collapsed.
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
                "rt" | "rp" if !rest.starts_with("</") => skip_reading(&lower, index + close),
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

/// A field as a cell.
#[must_use]
pub fn cell(html: &str) -> Cell {
    Cell {
        text: plain(html),
        sounded: sounded(html),
        files: files(html),
        filled: !html.trim().is_empty(),
    }
}

/// What a field holds beside text, line breaks, readings, sounds and pictures. Every other tag counts,
/// and so does everything that Anki itself makes something else of.
#[must_use]
pub fn markup(html: &str) -> Markup {
    const MADE: [&str; 7] = ["{{c", "[latex]", "[$", "[anki:", r"\(", r"\[", "<!"];
    if MADE.iter().any(|mark| html.contains(mark)) {
        return Markup::Beyond;
    }
    let tags = html.split('<').skip(1).map(|rest| {
        let Some((tag, _)) = rest.split_once('>') else {
            return Markup::Beyond;
        };
        let tag = tag.trim_end_matches('/').trim().to_ascii_lowercase();
        match tag.strip_prefix('/').unwrap_or(&tag) {
            "br" | "div" | "p" | "ruby" | "rb" | "rt" | "rp" => Markup::None,
            "b" | "strong" | "i" | "em" | "u" => Markup::Emphasis,
            name if name.starts_with("img ") && name.contains("src=") => Markup::None,
            _ => Markup::Beyond,
        }
    });
    tags.max().unwrap_or_default()
}

/// The files a field refers to, in document order, without duplicates.
#[must_use]
pub fn files(html: &str) -> Vec<CellFile> {
    type Found<'a> = (usize, &'a str, fn(String) -> CellFile);
    let mut found: Vec<Found> = Vec::new();
    let mut from = 0;
    while let Some(start) = html[from..].find("[sound:") {
        let begin = from + start + 7;
        let Some(end) = html[begin..].find(']') else { break };
        found.push((from + start, &html[begin..begin + end], CellFile::Sound));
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
            found.push((tag_start, &value[..end.unwrap_or(value.len())], CellFile::Picture));
        }
        from = tag_end;
    }
    found.sort_by_key(|(position, _, _)| *position);
    let mut files: Vec<CellFile> = Vec::new();
    for (_, name, file) in found {
        let name = name.trim();
        if !name.is_empty() && !files.iter().any(|known| known.name() == name) {
            files.push(file(name.to_owned()));
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_media_follow_anki_markup() {
        let field = "<div>gehen&nbsp;<b>(to go)</b></div><script>x()</script>[sound:gehen.mp3]<img src=\"walk.jpg\">";
        assert_eq!(plain(field), "gehen (to go)");
        assert_eq!(files(field), [CellFile::Sound("gehen.mp3".into()), CellFile::Picture("walk.jpg".into())]);
        assert_eq!(plain("a<br>b &#x41;&lt;"), "a\nb A<");
        assert_eq!(files("<img src='a.png'>[sound:b.wav]<img src=a.png>"), [CellFile::Picture("a.png".into()), CellFile::Sound("b.wav".into())]);
    }

    #[test]
    fn whatever_is_more_than_text_sounds_and_pictures_is_named_so() {
        let clear = [
            "gehen", "gehen<br>lief<br/>ging", "<div>a</div><p>b</p>", "<ruby>海<rp>(</rp><rt>かい</rt><rp>)</rp></ruby>",
            "海[かい]", "[sound:a.mp3]<img src=\"a.png\" width=20>", "a &lt; b&nbsp;c", "1 > 0", "[x]", "",
        ];
        for field in clear {
            assert_eq!(markup(field), Markup::None, "{field}");
        }
        for field in ["<b>gehen</b>", "ich <I>gehe</I><br>", "<u>a</u><strong>b</strong><em>c</em>"] {
            assert_eq!(markup(field), Markup::Emphasis, "{field}");
        }
        let unclear = [
            "橋<svg viewBox='0 0 9 9'><path d='M0 0'/></svg>", "<b style=\"color:red\">gehen</b>", "<b>a</b><span>b</span>", "<div style=\"color:red\">a</div>", "<span class=up>a</span>",
            "{{c1::gehen}}", "[latex]x[/latex]", "[$]x[/$]", r"\(x\)", "<!-- a -->", "<script>x()</script>", "a < b", "<img alt=x>",
        ];
        for field in unclear {
            assert_eq!(markup(field), Markup::Beyond, "{field}");
        }
    }

    #[test]
    fn a_reading_above_a_word_is_no_part_of_it_and_says_how_it_sounds() {
        let both = |html: &str| (plain(html), sounded(html));
        let told = |word: &str, sound: &str| (word.to_owned(), Some(sound.to_owned()));
        assert_eq!(both(&furigana("海岸[かいがん]")), told("海岸", "かいがん"));
        assert_eq!(both(&furigana("お 茶[ちゃ]を 飲[の]む")), told("お茶を飲む", "おちゃをのむ"));
        assert_eq!(both("<ruby>海<rt>かい</rt>岸<rt>がん</rt></ruby>"), told("海岸", "かいがん"));
        assert_eq!(both("<ruby>海岸<rp>(</rp><rt>かいがん</rt><rp>)</rp></ruby>です"), told("海岸です", "かいがんです"));
        assert_eq!(both("<ruby>海<rt>かい<rb>岸<rt>がん</ruby>"), told("海岸", "かいがん"));
        assert_eq!(both(&furigana("海[sound:a.mp3] [x]")), ("海 [x]".to_owned(), None));
        assert_eq!(both("a[1]"), ("a[1]".to_owned(), None));
    }
}
