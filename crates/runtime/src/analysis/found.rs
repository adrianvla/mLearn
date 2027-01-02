//! Turns what a package found in a text into the tokens a screen shows.
use crate::{execution::Failure, guest::LanguageWork, items::Met};
use mlearn_core::{
    AnalyzedToken, Candidate, TokenContent,
    history::Shown,
    package::{Found, ReadRequest, Unit},
};
use std::collections::BTreeSet;

fn wrong(error: impl std::fmt::Display) -> Failure {
    Failure::Operation(error.to_string())
}

/// The whole text, in order. A scattered word is
/// there at each of its places; one without a length has nothing to show.
fn tokens(text: &str, found: &[Found]) -> Result<Vec<AnalyzedToken>, Failure> {
    let mut places: Vec<_> = found
        .iter()
        .flat_map(|found| found.places.iter().map(move |place| (*place, found)))
        .filter(|((from, to), _)| from < to)
        .collect();
    places.sort_by_key(|((from, to), _)| (*from, std::cmp::Reverse(*to)));
    let plain = |from: u32, to: u32| -> Result<AnalyzedToken, Failure> {
        let part = text.get(from as usize..to as usize);
        Ok(AnalyzedToken {
            start: from,
            end: to,
            text: part.ok_or_else(|| wrong("A word cuts a character"))?.into(),
            content: TokenContent::Text,
            display_text: None,
            presentation: None,
            nearby_meaning: None,
            not_studied: false,
        })
    };
    let mut out = Vec::with_capacity(places.len() * 2);
    let mut end = 0;
    for ((from, to), found) in places {
        // Of two words in one place, the one that begins first is shown, and then the longer one.
        if from < end {
            continue;
        }
        if from > end {
            out.push(plain(end, from)?);
        }
        let candidates = found.items.iter().map(|word| Candidate {
            item: word.item.clone(),
            seen: word.dots.clone(),
            hints: word.hints.clone(),
            link: None,
        });
        out.push(AnalyzedToken {
            content: if !found.items.is_empty() {
                TokenContent::Word {
                    candidates: candidates.collect(),
                }
            } else if found.of.is_empty() {
                TokenContent::NoEntry
            } else {
                // A compound in no dictionary, whose parts are in one.
                TokenContent::Text
            },
            display_text: found.clean.clone(),
            presentation: found.presentation.clone(),
            nearby_meaning: Some(found.content),
            ..plain(from, to)?
        });
        end = to;
    }
    let length = u32::try_from(text.len()).map_err(wrong)?;
    if end < length {
        out.push(plain(end, length)?);
    }
    Ok(out)
}

impl LanguageWork {
    /// Each call has its own budget and its own check for cancellation.
    pub(crate) fn analyze_span(&self, text: &str) -> Result<Vec<AnalyzedToken>, Failure> {
        let language = self.language()?;
        let mut channels = language.channels.iter();
        let channel = channels
            .find(|channel| channel.unit == Unit::Text)
            .ok_or_else(|| wrong("This language is not read from text"))?;
        let request = ReadRequest {
            content: vec![Shown {
                ch: channel.id.clone(),
                v: text.into(),
                span: None,
                writing: None,
            }],
        };
        let page = self.read(&language, &request)?;
        tokens(text, page.found.first().map_or(&[][..], Vec::as_slice))
    }

    /// Names the link behind the colour of each word: the first ability of the language, for the
    /// form that is there. Its likeliest item says whether a word is something to study.
    pub(super) fn name_links(&self, analyses: &mut [Vec<AnalyzedToken>]) -> Result<(), Failure> {
        let met = |word: &Candidate| Met {
            item: word.item.clone(),
            seen: word.seen.clone(),
            hints: word.hints.clone(),
        };
        let words = analyses
            .iter()
            .flatten()
            .flat_map(|token| token.candidates());
        let asked: Vec<_> = words
            .map(met)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let items = self.items(&asked)?;
        let language = self.language()?;
        let first = language.abilities.first().map(|ability| &ability.id);
        for token in analyses.iter_mut().flatten() {
            let mut not_studied = token.not_studied;
            for (place, word) in token.candidates_mut().iter_mut().enumerate() {
                let at = asked
                    .binary_search(&met(word))
                    .map_err(|_| wrong("A word is missing"))?;
                word.link = first.and_then(|first| items[at].main.get(first)).cloned();
                if place == 0 {
                    not_studied = items[at].not_studied;
                }
            }
            token.not_studied = not_studied;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_word_without_an_entry_and_without_known_parts_is_one() {
        let found: Vec<Found> = serde_json::from_value(serde_json::json!([
            {"items": [], "places": [[0, 3]]},
            {"items": [{"item": "x:b", "dots": []}], "places": [[4, 5]]},
            {"items": [], "places": [[4, 6]], "of": [1]}
        ]))
        .unwrap();
        let tokens = tokens("zor bc.", &found).unwrap();
        let said: Vec<_> = tokens
            .iter()
            .map(|token| (token.text.as_str(), &token.content))
            .collect();
        let text = TokenContent::Text;
        let expected = [
            ("zor", &TokenContent::NoEntry),
            (" ", &text),
            ("bc", &text),
            (".", &text),
        ];
        assert_eq!(said, expected);
    }
    use serde_json::json;

    fn found(places: &[(u32, u32)], item: &str) -> Found {
        let word =
            json!({"items": [{"item": item, "dots": []}], "places": places, "content": true});
        serde_json::from_value(word).expect("a found word")
    }

    #[test]
    fn the_text_stays_whole_around_scattered_and_invisible_words() {
        let text = "give it up now";
        let all = [
            found(&[(8, 10), (0, 4)], "x:give-up"),
            found(&[(4, 4)], "x:nothing"),
            found(&[(5, 7)], "x:it"),
            found(&[(5, 6)], "x:i"),
        ];
        let tokens = tokens(text, &all).expect("the text");
        let joined: String = tokens.iter().map(|token| token.text.as_str()).collect();
        assert_eq!(joined, text);
        let words: Vec<_> = tokens
            .iter()
            .filter_map(|token| {
                Some((
                    token.text.as_str(),
                    token.candidates().first()?.item.as_str(),
                ))
            })
            .collect();
        let expected = [("give", "x:give-up"), ("it", "x:it"), ("up", "x:give-up")];
        assert_eq!(words, expected);
    }
}
