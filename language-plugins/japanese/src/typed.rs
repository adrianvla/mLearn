//! What somebody typed: the words it is a form of, or those it may be a slip of.
use super::{found_entries, hiragana, links, notes::entries};
use crate::Token;
use mlearn_core::{
    history::Dot,
    package::{FoundItem, TypedPage, TypedRequest, MAX_CLOSE},
};
use mlearn_language_sdk::{serde_json::Value, slips::slips, ResourceKeyPage};
use std::rc::Rc;

/// So many words are compared to find the most usual among them. Reading their entries is what a
/// call mostly costs: しょうか is one sign away from more than a hundred.
const COMPARED: usize = 24;

fn katakana(text: &str) -> String {
    let other = |sign: char| match sign {
        '\u{3041}'..='\u{3096}' => char::from_u32(u32::from(sign) + 0x60).unwrap_or(sign),
        _ => sign,
    };
    text.chars().map(other).collect()
}

/// Katakana with every long vowel as a line: ケエキ is ケーキ, and コオヒイ is コーヒー.
fn with_lines(katakana: &str) -> String {
    const VOWELS: [(&str, &str); 5] = [
        ("アカサタナハマヤラワガザダバパャァ", "ア"),
        ("イキシチニヒミリギジヂビピィ", "イ"),
        ("ウクスツヌフムユルグズヅブプュゥヴ", "ウ"),
        ("エケセテネヘメレゲゼデベペェ", "エイ"),
        ("オコソトノホモヨロヲゴゾドボポョォ", "オウ"),
    ];
    let mut out = String::with_capacity(katakana.len());
    let mut long = "";
    for sign in katakana.chars() {
        if long.contains(sign) {
            out.push('ー');
            long = "";
            continue;
        }
        let row = VOWELS.iter().find(|(row, _)| row.contains(sign));
        long = row.map_or("", |(_, long)| long);
        out.push(sign);
    }
    out
}

/// How often an entry is met. Nothing is known about many of them.
fn often(
    item: &Dot,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<f64, String> {
    let number = item.as_str().trim_start_matches("jmdict:");
    let entry = lookup(&format!("entry/{number}"))?;
    let often = entry.and_then(|entry| entry["perMillion"].as_f64());
    Ok(often.unwrap_or(0.0))
}

/// One word and its endings, such as 食べ and た. A word with a particle after it is two.
fn is_one_word(text: &str, tokens: &[Token]) -> bool {
    let is_ending = |token: &Token| match token.pos.as_slice() {
        [class, ..] if class == "助動詞" => true,
        [class, kind, ..] => class == "助詞" && kind == "接続助詞",
        _ => false,
    };
    // The analyzer explains what it does not know with the grammar of old texts: けえき as 来る.
    let is_old = |token: &Token| token.pos.iter().any(|part| part.starts_with("文語"));
    let Some((first, rest)) = tokens.split_first() else {
        return false;
    };
    first.start == 0
        && tokens.last().is_some_and(|last| last.end == text.len())
        && first.pos.first().is_some_and(|class| class == "動詞" || class == "形容詞")
        && rest.iter().all(is_ending)
        && !tokens.iter().any(is_old)
}

fn exact(
    text: &str,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<FoundItem>, String> {
    let mut found: Vec<FoundItem> = Vec::new();
    let mut add = |id: &str, form: &str, reading: &str, has_form: bool| {
        let item = Dot::parse(id).map_err(|error| error.to_string())?;
        if found.iter().any(|found| found.item == item) {
            return Ok::<_, String>(());
        }
        let spelled = (!has_form).then(|| links::spelled_hint(&item, form));
        found.push(FoundItem {
            hints: spelled.into_iter().collect(),
            dots: vec![links::form_dot(form)?, links::sound_dot(reading)?],
            item,
        });
        Ok(())
    };
    for entry in entries(text, lookup)? {
        add(&entry.id, text, &entry.reading, true)?;
    }
    let tokens = analyze(text)?;
    if is_one_word(text, &tokens) {
        for entry in found_entries(&tokens[0], lookup)? {
            add(&entry.id, &tokens[0].lemma, &entry.reading, entry.has_form)?;
        }
    }
    // はし is seven words. The one that is met most was meant most likely.
    let mut order = Vec::with_capacity(found.len());
    for (at, found) in found.into_iter().enumerate() {
        let often = if at < COMPARED { often(&found.item, lookup)? } else { 0.0 };
        order.push((often, found));
    }
    order.sort_by(|one, other| other.0.total_cmp(&one.0));
    Ok(order.into_iter().map(|(_, found)| found).collect())
}

pub(super) fn typed(
    request: &TypedRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
    keys: &impl Fn(&str, Option<&str>, usize) -> Result<ResourceKeyPage, String>,
) -> Result<TypedPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let text = request.text.trim();
    let exact = exact(text, analyze, lookup)?;
    if !exact.is_empty() {
        return Ok(TypedPage { exact, close: Vec::new() });
    }
    // らーめん is ラーメン: the same sounds in the other kana are closer than any slip.
    let kana = [hiragana(text), katakana(text), with_lines(&katakana(text))];
    let kana: Vec<_> = kana.into_iter().filter(|other| other != text).collect();
    let mut has_kana = false;
    for other in &kana {
        has_kana |= !entries(other, lookup)?.is_empty();
    }
    let names = if has_kana { kana } else { slips("form/", text, keys)? };
    let mut close: Vec<(f64, Dot)> = Vec::new();
    'names: for name in names {
        for entry in entries(&name, lookup)? {
            if close.len() == COMPARED {
                break 'names;
            }
            let item = Dot::parse(&entry.id).map_err(|error| error.to_string())?;
            if close.iter().any(|(_, known)| *known == item) {
                continue;
            }
            close.push((often(&item, lookup)?, item));
        }
    }
    close.sort_by(|one, other| other.0.total_cmp(&one.0));
    Ok(TypedPage {
        exact,
        close: close.into_iter().map(|(_, item)| item).take(MAX_CLOSE).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn token(surface: &str, start: usize, lemma: &str, pos: [&str; 5]) -> Token {
        Token {
            start,
            end: start + surface.len(),
            surface: surface.into(),
            display_text: None,
            lemma: lemma.into(),
            normalized: lemma.into(),
            reading: String::new(),
            pos: pos.map(String::from).into(),
            oov: false,
        }
    }

    fn typed_as(text: &str, tokens: &[Token]) -> (Vec<String>, Vec<String>) {
        let words = |id: &str, reading: &str| {
            Some(Rc::new(json!([{"id": id, "reading": reading, "classes": ["動詞", "名詞"]}])))
        };
        let lookup = |key: &str| {
            Ok(match key {
                "form/食べる" => words("jmdict:1", "たべる"),
                "form/来る" => words("jmdict:2", "くる"),
                "form/ケーキ" => words("jmdict:3", "ケーキ"),
                "form/だるい" => words("jmdict:4", "だるい"),
                "form/はし" => Some(Rc::new(json!([
                    {"id": "jmdict:5", "reading": "はし", "classes": ["名詞"]},
                    {"id": "jmdict:6", "reading": "はし", "classes": ["名詞"]}]))),
                "entry/6" => Some(Rc::new(json!({"perMillion": 87.1}))),
                _ => None,
            })
        };
        let keys = |prefix: &str, after: Option<&str>, _: usize| {
            let all = ["form/だるい", "form/だるま"].into_iter();
            let left = all.filter(|key| key.starts_with(prefix) && after.is_none_or(|after| *key > after));
            Ok(ResourceKeyPage { keys: left.map(String::from).collect(), next: None })
        };
        let request = TypedRequest { text: text.into() };
        let page = typed(&request, &mut |_: &str| Ok(tokens.to_vec()), &lookup, &keys).unwrap();
        page.check().unwrap();
        let exact = page.exact.iter().map(|found| found.item.to_string());
        (exact.collect(), page.close.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn a_word_with_its_endings_is_one_and_a_guess_of_the_analyzer_is_none() {
        const VERB: [&str; 5] = ["動詞", "一般", "*", "*", "下一段-バ行"];
        let ate = [
            token("食べ", 0, "食べる", VERB),
            token("た", 6, "た", ["助動詞", "*", "*", "*", "助動詞-タ"]),
        ];
        assert_eq!(typed_as("食べた", &ate).0, ["jmdict:1"]);
        let object = [ate[0].clone(), token("を", 6, "を", ["助詞", "格助詞", "*", "*", "*"])];
        assert_eq!(typed_as("食べを", &object).0, Vec::<String>::new());
        let old = [
            token("けえ", 0, "来る", ["動詞", "非自立可能", "*", "*", "カ行変格"]),
            token("き", 6, "き", ["助動詞", "*", "*", "*", "文語助動詞-キ"]),
        ];
        assert_eq!(typed_as("けえき", &old), (vec![], vec!["jmdict:3".to_owned()]));
    }

    #[test]
    fn the_word_that_is_met_most_comes_first_and_a_slip_is_only_close() {
        assert_eq!(typed_as("はし", &[]).0, ["jmdict:6", "jmdict:5"]);
        assert_eq!(typed_as("だるぇい", &[]), (vec![], vec!["jmdict:4".to_owned()]));
        assert_eq!(with_lines("コオヒイ"), "コーヒー");
    }
}
