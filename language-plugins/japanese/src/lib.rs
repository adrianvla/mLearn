//! Japanese morphology owned by the language package, not by the runtime.
//!
//! The host supplies authenticated dictionary bytes once. This owner retains
//! the buffer and reuses Sudachi's tokenizer and result buffers between calls.
//! Offsets always address the original UTF-8 input, before normalization.

use std::rc::Rc;
#[cfg(any(target_arch = "wasm32", test))]
mod plugin;

use serde::Serialize;
use sha2::{Digest, Sha256};
use sudachi::analysis::stateful_tokenizer::StatefulTokenizer;
use sudachi::analysis::stateless_tokenizer::DictionaryAccess;
use sudachi::config::ConfigBuilder;
use sudachi::dic::dictionary::JapaneseDictionary;
use sudachi::dic::storage::{Storage, SudachiDicData};
use sudachi::dic::subset::InfoSubset;
use sudachi::prelude::{Mode, MorphemeList, SudachiError};
use thiserror::Error;

pub const ENGINE_REVISION: &str = "90fd6068c80c2fc3b63e0dbab0e341475bad4d8f";
pub const DICTIONARY_BYTES: usize = 122_948_155;
pub const DICTIONARY_SHA256: [u8; 32] = [
    0x34, 0xbd, 0xc3, 0xd2, 0x79, 0x53, 0x05, 0x67, 0x39, 0x98, 0x74, 0xe6, 0x2d, 0x7f, 0x98, 0xea,
    0x32, 0x7c, 0x53, 0x6d, 0xd7, 0x02, 0x9a, 0x3d, 0xfd, 0xf5, 0xc6, 0x94, 0xdb, 0x19, 0x42, 0xc7,
];

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Small 20260116 dictionary has {actual} bytes; expected {DICTIONARY_BYTES}")]
    DictionarySize { actual: usize },
    #[error("Small 20260116 dictionary SHA-256 mismatch")]
    DictionaryDigest,
    #[error(transparent)]
    Sudachi(Box<SudachiError>),
    #[error(transparent)]
    Configuration(#[from] sudachi::config::ConfigError),
}

impl From<SudachiError> for EngineError {
    fn from(error: SudachiError) -> Self {
        Self::Sudachi(Box::new(error))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Token {
    /// Half-open byte range in the original input, not normalized text.
    pub start: usize,
    pub end: usize,
    pub surface: String,
    /// The surface without authored reading notation such as `思(おも)う`.
    #[serde(rename = "displayText", skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,
    pub lemma: String,
    pub normalized: String,
    pub reading: String,
    /// Sudachi's six POS components, without a core-owned taxonomy.
    pub pos: Vec<String>,
    pub oov: bool,
}

/// One thread-local owner. Dropping it releases the dictionary and analysis
/// buffers. No filesystem, mmap, dynamic plugin, SDK or host API is needed.
pub struct JapaneseEngine {
    tokenizer: StatefulTokenizer<Rc<JapaneseDictionary>>,
    result: MorphemeList<Rc<JapaneseDictionary>>,
}

impl JapaneseEngine {
    /// Consume the complete, pinned V0 dictionary without cloning its buffer.
    /// Digest checking precedes upstream's trusted binary parser.
    pub fn from_dictionary_bytes(bytes: Vec<u8>) -> Result<Self, EngineError> {
        if bytes.len() != DICTIONARY_BYTES {
            return Err(EngineError::DictionarySize {
                actual: bytes.len(),
            });
        }
        if Sha256::digest(&bytes).as_slice() != DICTIONARY_SHA256 {
            return Err(EngineError::DictionaryDigest);
        }
        Self::from_verified_dictionary_bytes(bytes)
    }

    // The SDK initialization path already checks the exact pinned size/digest
    // against the host's immutable, streaming-verified resource snapshot. Repeating
    // SHA-256 inside the interpreter made a debug native open take minutes.
    // Untrusted native callers still use from_dictionary_bytes above.
    fn from_verified_dictionary_bytes(bytes: Vec<u8>) -> Result<Self, EngineError> {
        let config =
            ConfigBuilder::from_bytes(include_bytes!("../vendor/resources/sudachi.json"))?.build();
        let dictionary = Rc::new(JapaneseDictionary::from_cfg_storage_with_embedded_chardef(
            &config,
            SudachiDicData::new(Storage::Owned(bytes)),
        )?);
        Ok(Self {
            tokenizer: StatefulTokenizer::new(Rc::clone(&dictionary), Mode::C),
            result: MorphemeList::empty(dictionary),
        })
    }

    pub fn analyze(&mut self, text: &str) -> Result<Vec<Token>, EngineError> {
        self.tokenizer.reset().push_str(text);
        self.tokenizer.do_tokenize()?;
        self.result.collect_results(&mut self.tokenizer)?;
        let spans = self.result.input().yomigana().to_vec();
        let mut tokens = Vec::with_capacity(self.result.len());
        for m in self.result.iter() {
            tokens.push(Token {
                start: m.begin(),
                end: m.end(),
                surface: m.surface().to_string(),
                display_text: None,
                lemma: m.dictionary_form().to_owned(),
                normalized: m.normalized_form().to_owned(),
                reading: m.reading_form().to_owned(),
                pos: m.part_of_speech().to_vec(),
                oov: m.is_oov(),
            });
        }
        for span in &spans {
            merge_authored_run(&mut tokens, text, span, &spans);
        }
        for token in &mut tokens {
            let shown = without_notation(text, token.start, token.end, &spans);
            if shown != token.surface {
                token.display_text = Some(shown);
            }
        }
        Ok(tokens)
    }

    /// Whether the dictionary has a word with this written form in one of these classes.
    pub fn has_word(&self, surface: &str, classes: &[&str]) -> Result<bool, EngineError> {
        let dictionary = self.tokenizer.dict();
        let lexicon = dictionary.lexicon();
        let found = lexicon.lookup(surface.as_bytes(), 0);
        for entry in found.filter(|entry| entry.end == surface.len()) {
            let word = lexicon.get_word_info_subset(entry.word_id, InfoSubset::POS_ID)?;
            let class = dictionary.grammar().pos_list[usize::from(word.pos_id())].first();
            if class.is_some_and(|class| classes.contains(&class.as_str())) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The source text of `start..end` with every authored reading notation removed.
fn without_notation(
    text: &str,
    start: usize,
    end: usize,
    spans: &[sudachi::input_text::Yomigana],
) -> String {
    let mut shown = String::new();
    let mut cursor = start;
    for span in spans {
        let (notation_start, notation_end) = (span.base.end.max(cursor), span.end.min(end));
        if notation_start < notation_end {
            shown.push_str(&text[cursor..notation_start]);
            cursor = notation_end;
        }
    }
    shown.push_str(&text[cursor..end]);
    shown
}

fn is_kana(c: char) -> bool {
    // Hiragana and katakana letters plus the prolonged-sound and iteration marks; not ・ or ゠.
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{309d}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{30fc}'..='\u{30ff}')
}

/// The author's reading names its whole base run, so a run Sudachi split into
/// several morphemes becomes one unit carrying that reading. Only a run that
/// starts at the base, carries this one reading and ends in kana is merged;
/// anything else keeps Sudachi's morphemes and readings.
fn merge_authored_run(
    tokens: &mut Vec<Token>,
    text: &str,
    span: &sudachi::input_text::Yomigana,
    spans: &[sudachi::input_text::Yomigana],
) {
    let first = tokens.partition_point(|token| token.end <= span.base.start);
    let last = first + tokens[first..].partition_point(|token| token.start < span.end);
    if last < first + 2 {
        return;
    }
    let (start, end) = (tokens[first].start, tokens[last - 1].end);
    if start != span.base.start || end < span.end || !text[span.end..end].chars().all(is_kana) {
        return;
    }
    if spans
        .iter()
        .filter(|other| other.base.start < end && other.end > start)
        .count()
        != 1
    {
        return;
    }
    let display = without_notation(text, start, end, spans);
    let merged = Token {
        start,
        end,
        surface: text[start..end].to_owned(),
        lemma: display.clone(),
        normalized: display.clone(),
        reading: format!("{}{}", &text[span.reading.clone()], &text[span.end..end]),
        pos: tokens[first].pos.clone(),
        oov: false,
        display_text: Some(display),
    };
    tokens.splice(first..last, [merged]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sudachi::input_text::Yomigana;

    fn morpheme(text: &str, start: usize, end: usize, reading: &str) -> Token {
        Token {
            start,
            end,
            surface: text[start..end].into(),
            display_text: None,
            lemma: text[start..end].into(),
            normalized: text[start..end].into(),
            reading: reading.into(),
            pos: vec!["名詞".into()],
            oov: false,
        }
    }

    #[test]
    fn authored_run_with_a_kana_prefix_keeps_sudachi_morphemes() {
        // Given お茶(ちゃ) where Sudachi's first morpheme お茶 starts before the authored base 茶.
        let text = "お茶(ちゃ)";
        let span = Yomigana {
            base: 3..6,
            reading: 7..13,
            end: 14,
        };
        let mut tokens = vec![morpheme(text, 0, 6, "オチャ"), morpheme(text, 6, 14, "")];
        // When applying the authored reading.
        merge_authored_run(&mut tokens, text, &span, std::slice::from_ref(&span));
        // Then お茶 is not merged under the reading ちゃ.
        assert_eq!(
            tokens
                .iter()
                .map(|t| t.reading.as_str())
                .collect::<Vec<_>>(),
            ["オチャ", ""]
        );
    }

    #[test]
    fn kana_excludes_the_middle_dot_and_double_hyphen() {
        assert!(is_kana('ち') && is_kana('ー') && is_kana('ゝ'));
        assert!(!is_kana('・') && !is_kana('゠') && !is_kana('漢'));
    }

    #[test]
    fn authored_run_continuing_into_kanji_is_not_merged() {
        // Given 烈 / 空(れっくう)王, where Sudachi's last morpheme continues past the notation into kanji.
        let text = "烈空(れっくう)王";
        let span = Yomigana {
            base: 0..6,
            reading: 7..19,
            end: 20,
        };
        let mut tokens = vec![
            morpheme(text, 0, 3, "レツ"),
            morpheme(text, 3, 23, "クウオウ"),
        ];
        // When applying the authored reading.
        merge_authored_run(&mut tokens, text, &span, std::slice::from_ref(&span));
        // Then no reading combines the authored kana with kanji.
        assert_eq!(
            tokens
                .iter()
                .map(|t| t.reading.as_str())
                .collect::<Vec<_>>(),
            ["レツ", "クウオウ"]
        );
    }

    #[test]
    fn authored_run_ending_in_kana_merges_under_the_authored_reading() {
        // Given 烈 / 空(れっくう) as two morphemes covering exactly the authored base.
        let text = "烈空(れっくう)";
        let span = Yomigana {
            base: 0..6,
            reading: 7..19,
            end: 20,
        };
        let mut tokens = vec![morpheme(text, 0, 3, "レツ"), morpheme(text, 3, 20, "クウ")];
        // When applying the authored reading.
        merge_authored_run(&mut tokens, text, &span, std::slice::from_ref(&span));
        // Then one unit carries the authored reading and clean display text.
        assert_eq!(tokens.len(), 1);
        assert_eq!(
            (
                tokens[0].reading.as_str(),
                tokens[0].display_text.as_deref()
            ),
            ("れっくう", Some("烈空"))
        );
    }

    #[test]
    fn rejects_wrong_dictionary_before_parsing() {
        // Given a buffer which is not the pinned dictionary.
        let bytes = vec![0; 8];
        // When constructing the engine.
        let result = JapaneseEngine::from_dictionary_bytes(bytes);
        // Then it is rejected before upstream binary parsing.
        assert!(matches!(
            result,
            Err(EngineError::DictionarySize { actual: 8 })
        ));
    }
}
