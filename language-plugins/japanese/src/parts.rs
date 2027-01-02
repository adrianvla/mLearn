//! Parts of speech: what a learner reads for the dictionary's phrases, and the class of the text
//! analyzer each one belongs to.
use super::DictionarySense;
use crate::Token;
use std::collections::BTreeSet;

/// How a phrase of the dictionary begins, its short label, and its class. The first match counts.
const PARTS: [(&str, &str, &str); 43] = [
    ("noun or participle which takes", "suru", "noun"),
    (
        "noun or verb acting prenominally",
        "prenominal",
        "prenominal",
    ),
    ("noun, used as a prefix", "prefix", ""),
    ("noun, used as a suffix", "suffix", "suffix"),
    ("nouns which may take the genitive", "の adjective", "noun"),
    ("noun", "noun", "noun"),
    ("proper noun", "proper noun", "noun"),
    ("pronoun", "pronoun", "pronoun"),
    ("numeric", "number", "noun"),
    ("counter", "counter", "noun"),
    ("adjectival nouns", "な adjective", "adjectival-noun"),
    (
        "archaic/formal form of na-adjective",
        "な adjective",
        "adjectival-noun",
    ),
    ("adjective", "adjective", "adjective"),
    ("'taru' adjective", "たる adjective", ""),
    ("'kari' adjective", "old adjective", ""),
    ("'ku' adjective", "old adjective", ""),
    ("'shiku' adjective", "old adjective", ""),
    ("pre-noun adjectival", "prenominal", "prenominal"),
    ("adverbial noun", "adverbial noun", "noun"),
    ("adverb", "adverb", "adverb"),
    ("auxiliary adjective", "auxiliary adjective", "adjective"),
    ("auxiliary verb", "auxiliary verb", "auxiliary-verb"),
    ("auxiliary", "auxiliary", "auxiliary-verb"),
    ("copula", "copula", "auxiliary-verb"),
    ("conjunction", "conjunction", ""),
    ("interjection", "interjection", "interjection"),
    ("particle", "particle", "particle"),
    ("prefix", "prefix", ""),
    ("suffix", "suffix", "suffix"),
    ("expressions", "expression", ""),
    ("transitive verb", "transitive", "verb"),
    ("intransitive verb", "intransitive", "verb"),
    ("Godan verb", "5-dan", "verb"),
    ("Ichidan verb", "1-dan", "verb"),
    ("Yodan verb", "old verb", "verb"),
    ("Nidan verb", "old verb", "verb"),
    ("Kuru verb", "kuru verb", "verb"),
    ("suru verb", "suru verb", "verb"),
    ("su verb", "old verb", "verb"),
    ("irregular nu verb", "irregular verb", "verb"),
    ("irregular ru verb", "irregular verb", "verb"),
    ("verb unspecified", "verb", "verb"),
    ("unclassified", "unclassified", ""),
];

fn part(phrase: &str) -> (&'static str, &'static str) {
    let part = PARTS.iter().find(|(start, ..)| phrase.starts_with(start));
    part.map_or(("", ""), |(_, label, class)| (label, class))
}

/// The short labels of these phrases, each once.
pub(super) fn labels<'a>(phrases: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut labels = Vec::new();
    for phrase in phrases {
        let label = match part(phrase).0 {
            "" => phrase.split(" (").next().unwrap_or(phrase),
            label => label,
        };
        if !labels.iter().any(|known| known == label) {
            labels.push(label.to_owned());
        }
    }
    labels
}

/// Whether an entry only attaches to other words, as a particle or an ending of a verb does. Its
/// first meaning decides. A noun written the same, such as 筈 or 半面, keeps the entry a word, and so
/// does a first meaning that is also a verb of its own. A suffix such as 的 is a word.
pub(super) fn only_attaches(senses: &[DictionarySense]) -> bool {
    let has = |sense: &DictionarySense, labels: &[&str]| {
        let mut phrases = sense.pos.iter();
        phrases.any(|phrase| labels.contains(&part(phrase).0))
    };
    let is_suffix = |sense: &DictionarySense| labels(&sense.pos) == ["suffix"];
    let Some(first) = senses.iter().find(|sense| !is_suffix(sense)) else {
        return false;
    };
    let attached = [
        "particle",
        "auxiliary",
        "auxiliary verb",
        "auxiliary adjective",
        "copula",
    ];
    has(first, &attached)
        && !has(first, &["transitive", "intransitive"])
        && !senses
            .iter()
            .any(|sense| has(sense, &["noun"]) && !has(sense, &["suffix"]))
}

pub(super) fn is_class(sense: &DictionarySense, class: &str) -> bool {
    sense.pos.iter().any(|phrase| part(phrase).1 == class)
}

pub(super) fn class(category: &str) -> Option<&'static str> {
    Some(match category {
        "名詞" => "noun",
        "代名詞" => "pronoun",
        "動詞" => "verb",
        "形容詞" => "adjective",
        "形状詞" => "adjectival-noun",
        "連体詞" => "prenominal",
        "副詞" => "adverb",
        "助詞" => "particle",
        "助動詞" => "auxiliary-verb",
        "接尾辞" => "suffix",
        "感動詞" => "interjection",
        _ => return None,
    })
}

/// Whether the analyzer took it for a word, known or not.
pub(super) fn is_word(token: &Token) -> bool {
    let category = token.pos.first().map_or("", String::as_str);
    !matches!(category, "補助記号" | "記号" | "空白")
        && token.surface.chars().any(char::is_alphabetic)
}

/// Whether what is known about a word does not depend on the one before it.
pub(super) fn stands_alone(token: &Token) -> bool {
    token.pos.first().is_none_or(|class| class != "接尾辞")
}

/// The class a word has in its text, if the text decided between the classes of its entry. The
/// analyzer gives a word with one class that class everywhere. It marks a word that can also be
/// another one, such as 副詞可能. In both cases nothing is known.
///
/// A suffix is certain after a counter or the stem of a verb, such as 六年目 and やり方. After a noun it
/// is often a piece of a word that the analyzer cut, such as 同級生.
pub(super) fn known_class(
    token: &Token,
    before: Option<&Token>,
    of_entry: &[String],
    has_word: &impl Fn(&str, &[&str]) -> Result<bool, String>,
) -> Result<Option<&'static str>, String> {
    let own = token.pos.first().map_or("", String::as_str);
    // A verb with the same written form is another word.
    let others = of_entry.iter().map(String::as_str);
    let others: Vec<_> = others
        .filter(|class| *class != own && *class != "動詞")
        .collect();
    if others.is_empty() {
        return Ok(None);
    }
    let decided = match own {
        "接尾辞" => before.is_some_and(|before| {
            let mut parts = before.pos.iter();
            let is_verb = before.pos.first().is_some_and(|class| class == "動詞");
            parts.any(|part| part.starts_with("助数詞") || is_verb && part.starts_with("連用形"))
        }),
        "副詞" | "形状詞" | "助詞" => {
            !token.pos.iter().any(|part| part.ends_with("可能"))
                && has_word(&token.surface, &others)?
        }
        // A noun is what the analyzer falls back to, also for pronouns and names. An interjection
        // or an auxiliary is often only a piece of a word that it cut in the wrong place.
        _ => false,
    };
    Ok(class(own).filter(|_| decided))
}

/// The melodies' own tags of these classes.
pub(super) fn melody_tags<'a>(
    classes: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<&'static str> {
    let tags = classes.into_iter().filter_map(|class| {
        Some(match class {
            "noun" => "n",
            "pronoun" => "pn",
            "adverb" => "adv",
            "adjectival-noun" => "adj-na",
            "interjection" => "int",
            _ => return None,
        })
    });
    tags.collect()
}

pub(super) fn classes(senses: &[DictionarySense]) -> BTreeSet<&'static str> {
    let phrases = senses.iter().flat_map(|sense| &sense.pos);
    phrases.map(|phrase| part(phrase).1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_and_endings_only_attach_and_words_written_the_same_do_not() {
        let entry = |senses: &[&[&str]]| {
            let senses = senses.iter().map(|pos| DictionarySense {
                pos: pos.iter().map(|&phrase| phrase.into()).collect(),
                forms: Vec::new(),
                readings: Vec::new(),
                name: String::new(),
                glosses: vec!["a meaning".into()],
                kana: false,
                usage: Vec::new(),
                notes: Vec::new(),
                origin: Vec::new(),
            });
            only_attaches(&senses.collect::<Vec<_>>())
        };
        let noun = "noun (common) (futsuumeishi)";
        assert!(entry(&[&["particle", "conjunction"]]), "て");
        assert!(entry(&[&["particle"], &["conjunction"]]), "で");
        assert!(entry(&[&["auxiliary verb", "Ichidan verb"]]), "れる");
        assert!(entry(&[&["suffix"], &["particle"]]), "さ");
        assert!(!entry(&[&["auxiliary"], &[noun]]), "筈");
        assert!(!entry(&[&["suffix"]]), "的");
        assert!(!entry(&[&["conjunction"], &["particle"]]), "でも");
        assert!(
            !entry(&[&["Ichidan verb", "intransitive verb"], &["auxiliary verb"]]),
            "居る"
        );
        assert!(
            !entry(&[&["noun or participle which takes the aux. verb suru"]]),
            "勉強"
        );
    }

    #[test]
    fn a_phrase_of_the_dictionary_becomes_a_short_label_once() {
        let phrases = [
            "noun (common) (futsuumeishi)",
            "noun or participle which takes the aux. verb suru",
            "transitive verb",
            "noun (temporal) (jisoumeishi)",
            "adverb (fukushi)",
            "Godan verb with 'ru' ending",
            "a phrase of a later release (new)",
        ]
        .map(String::from);
        let short = [
            "noun",
            "suru",
            "transitive",
            "adverb",
            "5-dan",
            "a phrase of a later release",
        ];
        assert_eq!(labels(&phrases), short);
    }
}
