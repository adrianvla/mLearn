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

/// The class a word has in its text. The analyzer marks a word that can also be another one there,
/// such as 副詞可能, and then nothing is known.
pub(super) fn known_class(token: &Token) -> Option<&'static str> {
    let unsure = token.pos.iter().any(|part| part.ends_with("可能"));
    let category = token.pos.first().filter(|_| !unsure)?;
    class(category)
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
