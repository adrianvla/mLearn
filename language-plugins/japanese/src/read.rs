//! What is in a text: each word with its place, its spelling and its sound.
use super::{found_entries, links, parts, presentation};
use crate::Token;
use mlearn_core::{
    history::Dot,
    package::{Found, FoundItem, ReadPage, ReadRequest},
};
use mlearn_language_sdk::serde_json::{self, Value};
use std::{collections::BTreeMap, rc::Rc};

const MAX_PIECES: usize = 16;
const MAX_PIECE_BYTES: usize = 2048;
const MAX_BYTES: usize = 8192;
const MAX_WORDS: usize = 512;

pub(super) fn read(
    request: &ReadRequest,
    analyze: &mut impl FnMut(&str) -> Result<Vec<Token>, String>,
    has_word: &impl Fn(&str, &[&str]) -> Result<bool, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<ReadPage, String> {
    let bytes: usize = request.content.iter().map(|piece| piece.v.len()).sum();
    if request.content.len() > MAX_PIECES
        || bytes > MAX_BYTES
        || request
            .content
            .iter()
            .any(|piece| piece.v.len() > MAX_PIECE_BYTES)
    {
        return Err("Too much text at once".into());
    }
    let mut words = 0;
    let mut found = Vec::with_capacity(request.content.len());
    for piece in &request.content {
        if piece.ch != "text" {
            return Err("Japanese is read from text".into());
        }
        let tokens = analyze(&piece.v)?;
        words += tokens.len();
        if words > MAX_WORDS {
            return Err("Too many words at once".into());
        }
        found.push(piece_of(&piece.v, &tokens, has_word, lookup)?);
    }
    Ok(ReadPage { found })
}

/// The analyzer said the same about both, wherever they stand.
fn is_same(one: &Token, other: &Token) -> bool {
    (&one.surface, &one.display_text, one.oov) == (&other.surface, &other.display_text, other.oov)
        && (&one.lemma, &one.normalized) == (&other.lemma, &other.normalized)
        && (&one.reading, &one.pos) == (&other.reading, &other.pos)
}

fn piece_of(
    text: &str,
    tokens: &[Token],
    has_word: &impl Fn(&str, &[&str]) -> Result<bool, String>,
    lookup: &impl Fn(&str) -> Result<Option<Rc<Value>>, String>,
) -> Result<Vec<Found>, String> {
    let mut out: Vec<Found> = Vec::with_capacity(tokens.len());
    // A sentence has the same small words again and again. This keeps a long one inside the budget.
    let mut known: BTreeMap<&str, (&Token, Option<usize>)> = BTreeMap::new();
    let mut end = 0;
    let mut before: Option<&Token> = None;
    for token in tokens {
        // One sign can stand for several words. The added ones have no place of their own.
        if token.start == token.end {
            continue;
        }
        if token.start < end || text.get(token.start..token.end) != Some(&token.surface) {
            return Err("The analyzer returned a place outside the text".into());
        }
        end = token.end;
        let follows = before.replace(token);
        let follows = follows.filter(|before| before.end == token.start);
        let place = |at: usize| u32::try_from(at).map_err(|error| error.to_string());
        let places = vec![(place(token.start)?, place(token.end)?)];
        match known.get(token.surface.as_str()) {
            Some((same, at)) if parts::stands_alone(token) && is_same(same, token) => {
                if let Some(at) = *at {
                    let again = out[at].clone();
                    out.push(Found { places, ..again });
                }
                continue;
            }
            _ => {}
        }
        known.insert(&token.surface, (token, None));
        let entries = found_entries(token, lookup)?;
        let presentation = presentation::token(token, &entries, lookup)?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| error.to_string())?;
        // A name or a new word is one too, without an entry. A sign or a number is none.
        if entries.is_empty() && !parts::is_word(token) {
            continue;
        }
        // The spelling in the text, not the one the analyzer would prefer.
        let form = links::form_dot(&token.lemma)?;
        let items: Vec<FoundItem> = entries
            .into_iter()
            .map(|found| {
                let item = Dot::parse(&found.id).map_err(|error| error.to_string())?;
                let dots = vec![form.clone(), links::sound_dot(&found.reading)?];
                let mut hints = Vec::new();
                if !found.has_form {
                    hints.push(links::spelled_hint(&item, &token.lemma));
                }
                if let Some(class) = parts::known_class(token, follows, &found.classes, has_word)? {
                    hints.push(links::class_hint(&item, class));
                }
                Ok(FoundItem { item, dots, hints })
            })
            .collect::<Result<_, String>>()?;
        known.insert(&token.surface, (token, Some(out.len())));
        let category = token.pos.first().map_or("", String::as_str);
        out.push(Found {
            places,
            of: Vec::new(),
            clean: token.display_text.clone(),
            content: !items.is_empty()
                && !token.oov
                && matches!(
                    category,
                    "名詞" | "動詞" | "形容詞" | "形状詞" | "形容動詞" | "副詞"
                ),
            items,
            presentation,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_language_sdk::serde_json::json;

    fn no_word(_: &str, _: &[&str]) -> Result<bool, String> {
        Ok(false)
    }

    fn token(surface: &str, start: usize, lemma: &str, normalized: &str) -> Token {
        Token {
            start,
            end: start + surface.len(),
            surface: surface.into(),
            display_text: None,
            lemma: lemma.into(),
            normalized: normalized.into(),
            reading: "アッ".into(),
            pos: ["動詞", "一般", "*", "*", "五段-ワア行"]
                .map(String::from)
                .into(),
            oov: false,
        }
    }

    #[test]
    fn a_word_is_found_with_the_spelling_that_is_there() {
        let request: ReadRequest =
            serde_json::from_value(json!({"content": [{"ch": "text", "v": "と逢っ"}]})).unwrap();
        let lookup = |key: &str| {
            Ok(matches!(key, "form/会う" | "form/逢う").then(|| {
                Rc::new(json!([{"id": "jmdict:1198180", "reading": "あう", "classes": ["動詞"]}]))
            }))
        };
        let mut analyze = |_: &str| Ok(vec![token("逢っ", 3, "逢う", "会う")]);
        let page = read(&request, &mut analyze, &no_word, &lookup).unwrap();
        let [found] = page.found[0].as_slice() else {
            panic!("one word")
        };
        assert_eq!(found.places, [(3, 9)]);
        assert_eq!(found.items.len(), 1);
        let dots = [
            links::form_dot("逢う").unwrap(),
            links::sound_dot("あう").unwrap(),
        ];
        assert_eq!(found.items[0].dots, dots);
        assert!(found.content);
    }

    #[test]
    fn a_word_without_an_entry_is_named_and_a_sign_or_a_number_is_not() {
        let of = |surface: &str, start, class: &str| {
            let mut token = token(surface, start, surface, surface);
            token.pos = vec![class.into()];
            token.oov = class == "名詞";
            token
        };
        let tokens = vec![
            of("フランパ", 0, "名詞"),
            of("。", 12, "補助記号"),
            of("２０", 15, "名詞"),
        ];
        let content = json!({"content": [{"ch": "text", "v": "フランパ。２０"}]});
        let request = serde_json::from_value(content).unwrap();
        let mut analyze = |_: &str| Ok(tokens.clone());
        let page = read(&request, &mut analyze, &no_word, &|_: &str| Ok(None)).unwrap();
        let [found] = page.found[0].as_slice() else {
            panic!("one word: {page:?}")
        };
        assert_eq!((found.items.len(), found.places[0]), (0, (0, 12)));
        assert!(!found.content);
    }

    #[test]
    fn half_width_signs_keep_their_place_and_an_added_word_has_none() {
        let half = "ｶﾞｯﾂ";
        let mut guts = token(half, 0, "ガッツ", "ガッツ");
        guts.reading = "ガッツ".into();
        guts.pos = vec!["名詞".into()];
        // One sign can stand for several words: the second one takes no room in the text.
        let mut added = guts.clone();
        added.surface = String::new();
        added.start = added.end;
        let content = json!({"content": [{"ch": "text", "v": half}]});
        let lookup = |key: &str| {
            Ok((key == "form/ガッツ").then(|| {
                Rc::new(json!([{"id": "jmdict:1040280", "reading": "ガッツ", "classes": ["名詞"]}]))
            }))
        };
        let mut analyze = |_: &str| Ok(vec![guts.clone(), added.clone()]);
        let request = serde_json::from_value(content).unwrap();
        let page = read(&request, &mut analyze, &no_word, &lookup).unwrap();
        assert_eq!(page.found[0].len(), 1);
        assert_eq!(page.found[0][0].places, [(0, 12)]);
        assert_eq!(page.found[0][0].items[0].item.as_str(), "jmdict:1040280");
    }

    #[test]
    fn too_much_or_another_channel_is_refused() {
        let refused = |content: Value| {
            let request = serde_json::from_value(json!({"content": content})).unwrap();
            let analyze = &mut |_: &str| Ok(vec![]);
            read(&request, analyze, &no_word, &|_: &str| Ok(None)).unwrap_err()
        };
        assert_eq!(
            refused(json!([{"ch": "text", "v": "あ".repeat(700)}])),
            "Too much text at once"
        );
        assert_eq!(
            refused(json!([{"ch": "sound", "v": "clip"}])),
            "Japanese is read from text"
        );
    }
}
