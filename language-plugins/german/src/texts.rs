//! Everything a learner reads that is not German: each text has a name, its English here and, in a
//! dictionary pack, the same in the language of the meanings. `README.md` lists the names.
use mlearn_language_sdk::packs::{self, PackFiles, Reader};
use std::collections::BTreeMap;

/// In the order of the names, because a text is looked up by halving.
pub const ENGLISH: [(&str, &str); 195] = [
    ("ability.asks", "What it asks for"),
    ("ability.auxiliary", "Auxiliary"),
    ("ability.gender", "Gender"),
    ("ability.grammar", "Using the rule"),
    ("ability.listening", "Listening"),
    ("ability.meaning", "Meaning"),
    ("ability.participle", "Participle"),
    ("ability.past", "Past form"),
    ("ability.plural", "Plural"),
    ("ability.present", "Present form"),
    ("ability.reading", "Reading aloud"),
    ("ability.speaking", "Speaking"),
    ("ability.spelling", "Spelling"),
    ("bridge.false-friend", "Looks like another word"),
    ("bridge.part-of", "Part of"),
    ("bridge.same-base", "Same base word"),
    ("bridge.same-form", "Written the same"),
    ("bridge.same-sound", "Sounds the same"),
    ("case.acc", "accusative"),
    ("case.dat", "dative"),
    ("case.gen", "genitive"),
    ("case.nom", "nominative"),
    ("channel.sound", "Sound"),
    ("channel.text", "Text"),
    ("class.abbreviation", "Abbreviation"),
    ("class.adjective", "Adjective"),
    ("class.adverb", "Adverb"),
    ("class.article", "Article"),
    ("class.conjunction", "Conjunction"),
    ("class.contraction", "Contraction"),
    ("class.determiner", "Determiner"),
    ("class.expression", "Fixed expression"),
    ("class.interjection", "Interjection"),
    ("class.name-other", "Name"),
    ("class.name-person", "Name of a person"),
    ("class.name-place", "Name of a place"),
    ("class.noun", "Noun"),
    ("class.numeral", "Numeral"),
    ("class.own-word", "Added word"),
    ("class.particle", "Particle"),
    ("class.prefix", "Prefix"),
    ("class.preposition", "Preposition"),
    ("class.pronoun", "Pronoun"),
    ("class.rule", "Grammar rule"),
    ("class.suffix", "Suffix"),
    ("class.verb", "Verb"),
    ("end.auxiliary", "Auxiliary"),
    ("end.form", "Written form"),
    ("end.gender", "Gender"),
    ("end.participle", "Participle"),
    ("end.past", "Past form"),
    ("end.pattern", "Pattern"),
    ("end.plural", "Plural"),
    ("end.present", "Present form"),
    ("end.sense", "Meaning"),
    ("end.sound", "Sound"),
    ("end.use", "What it does"),
    ("end.word", "Word"),
    ("fact.entry", "Dictionary entry"),
    ("fact.false-friend", "Do not confuse with"),
    ("fact.in-sentence", "In this sentence"),
    ("fact.made-of", "Made of"),
    ("fact.meaning", "Meaning"),
    ("fact.pack", "Dictionary"),
    ("fact.possible-in-sentence", "Possible in this sentence"),
    ("fact.used-in", "Used in"),
    ("fact.variant-of", "Variant of"),
    ("form.imp", "imperative"),
    ("form.inf", "infinitive"),
    ("form.izu", "infinitive with zu"),
    ("form.pp", "participle"),
    ("form.ppr", "present participle"),
    ("group.meanings", "Meanings"),
    ("group.other", "Other"),
    ("kind.asks", "What it asks for"),
    ("kind.auxiliary", "Perfect with sein"),
    ("kind.gender", "Gender"),
    ("kind.heard", "Sound and meaning"),
    ("kind.participle", "Participle"),
    ("kind.past", "Past form"),
    ("kind.plural", "Plural"),
    ("kind.present", "Present form"),
    ("kind.reading", "Written form and sound"),
    ("kind.rule", "Using a rule"),
    ("kind.written", "Written form and meaning"),
    ("label.archaic", "archaic"),
    ("label.childish", "childish"),
    ("label.colloquial", "colloquial"),
    ("label.dated", "dated"),
    ("label.derogatory", "derogatory"),
    ("label.dialectal", "dialectal"),
    ("label.euphemistic", "euphemistic"),
    ("label.figurative", "figurative"),
    ("label.formal", "formal"),
    ("label.historical", "historical"),
    ("label.humorous", "humorous"),
    ("label.idiomatic", "idiomatic"),
    ("label.impersonal", "impersonal"),
    ("label.intransitive", "intransitive"),
    ("label.ironic", "ironic"),
    ("label.jargon", "jargon"),
    ("label.literary", "literary"),
    ("label.nonstandard", "nonstandard"),
    ("label.obsolete", "obsolete"),
    ("label.plural-only", "plural only"),
    ("label.rare", "rare"),
    ("label.reflexive", "reflexive"),
    ("label.regional", "regional"),
    ("label.singular-only", "singular only"),
    ("label.slang", "slang"),
    ("label.transitive", "transitive"),
    ("label.uncountable", "uncountable"),
    ("label.vulgar", "vulgar"),
    ("language.de", "German"),
    ("number.p", "plural"),
    ("number.s", "singular"),
    ("person.1p", "1. person plural"),
    ("person.1s", "1. person singular"),
    ("person.2p", "2. person plural"),
    ("person.2s", "2. person singular"),
    ("person.3p", "3. person plural"),
    ("person.3s", "3. person singular"),
    ("reason.ending", "ending {}"),
    ("reason.like", "like {}"),
    ("region.AT", "Austria"),
    ("region.BE", "Belgium"),
    ("region.CH", "Switzerland"),
    ("region.DE", "Germany"),
    ("region.DE-N", "Northern Germany"),
    ("region.DE-S", "Southern Germany"),
    ("region.IT", "South Tyrol"),
    ("region.IT-BZ", "South Tyrol"),
    ("region.LI", "Liechtenstein"),
    ("region.LU", "Luxembourg"),
    ("rule.accusative.does", "whom or what something is done to"),
    ("rule.accusative.name", "Accusative"),
    ("rule.accusative.pattern", "den, einen + noun"),
    ("rule.dative.does", "to or for whom; after mit, von, bei"),
    ("rule.dative.name", "Dative"),
    ("rule.dative.pattern", "dem, einem + noun"),
    ("rule.future.does", "what will happen"),
    ("rule.future.name", "Future"),
    ("rule.future.pattern", "werden + infinitive"),
    ("rule.genitive.does", "whose; of someone or something"),
    ("rule.genitive.name", "Genitive"),
    ("rule.genitive.pattern", "des, eines + noun"),
    ("rule.je-desto.does", "the more …, the more …"),
    ("rule.je-desto.name", "je … desto"),
    (
        "rule.je-desto.pattern",
        "je + comparative …, desto + comparative",
    ),
    ("rule.nominative.does", "who or what does something"),
    ("rule.nominative.name", "Nominative"),
    ("rule.nominative.pattern", "der, ein + noun"),
    ("rule.passive.does", "what is done to someone or something"),
    ("rule.passive.name", "Passive"),
    ("rule.passive.pattern", "werden + participle"),
    ("rule.perfect.does", "what has happened"),
    ("rule.perfect.name", "Perfect"),
    ("rule.perfect.pattern", "haben / sein + participle"),
    (
        "rule.state-passive.does",
        "how something is after it was done",
    ),
    ("rule.state-passive.name", "State after an action"),
    ("rule.state-passive.pattern", "sein + participle"),
    ("rule.zu-infinitive.does", "to do something"),
    ("rule.zu-infinitive.name", "zu with infinitive"),
    ("rule.zu-infinitive.pattern", "zu + infinitive"),
    ("situation.listen", "Listen"),
    ("situation.read", "Read"),
    ("situation.read-aloud", "Read aloud"),
    ("situation.say-noun-phrase", "Say a noun with its article"),
    ("situation.say-past", "Say what happened"),
    ("situation.speak", "Speak"),
    ("situation.write", "Write"),
    (
        "source.all",
        "Wiktionary (English and German editions, kaikki.org extracts); FrequencyWords by Hermit Dave (OpenSubtitles 2018); UD German GSD; all CC BY-SA 4.0. Rules: mLearn",
    ),
    ("source.meanings", "Meanings: {}"),
    ("source.own-card", "Your own card"),
    ("source.parts", "A part can help; it is not the meaning"),
    ("source.read", "Read by mLearn"),
    ("source.rules", "Grammar rules written for mLearn"),
    (
        "source.wiktionary",
        "Wiktionary (English and German editions, kaikki.org extracts), CC BY-SA 4.0",
    ),
    ("source.word", "Word: {}"),
    ("source.worked-out", "Worked out by mLearn"),
    ("tense.pi", "present"),
    ("tense.pk", "Konjunktiv I"),
    ("tense.ti", "past"),
    ("tense.tk", "Konjunktiv II"),
    ("value.entry-damaged", "Some of it cannot be read"),
    ("value.missing", "Not in the dictionaries"),
    ("value.no-pack", "No dictionary is chosen"),
    ("value.pack-damaged", "A chosen dictionary cannot be read"),
    ("value.pack-item-damaged", "The entry in {} cannot be read"),
    (
        "value.pack-new",
        "A chosen dictionary needs a newer version of mLearn",
    ),
    (
        "value.pack-other",
        "A chosen dictionary is made for other words",
    ),
    ("variant.old", "old"),
    ("variant.other", "other"),
    ("variant.spoken", "spoken"),
    ("variant.swiss", "swiss"),
];

/// The texts of the chosen pack. A text it does not have is English.
#[derive(Debug, Default)]
pub struct Texts(BTreeMap<String, String>);

/// The packs that were there at the start, and the texts in the language of the first of them.
#[derive(Debug)]
pub struct Packs {
    pub given: packs::Packs,
    pub texts: Texts,
}

impl Packs {
    pub fn open(files: &dyn PackFiles) -> Self {
        let reader = Reader {
            package: "org.mlearn.german",
            language: "de",
        };
        let mut given = packs::Packs::open(files, reader);
        let texts = Texts::new(std::mem::take(&mut given.texts));
        Self { given, texts }
    }
}

impl Texts {
    pub fn new(texts: BTreeMap<String, String>) -> Self {
        Self(texts)
    }

    pub fn find(&self, name: &str) -> Option<&str> {
        if let Some(text) = self.0.get(name) {
            return Some(text);
        }
        let at = ENGLISH.binary_search_by_key(&name, |(name, _)| name).ok()?;
        Some(ENGLISH[at].1)
    }

    /// A code without a text, such as a new region, is shown as it is.
    pub fn say(&self, name: &str) -> String {
        let code = || name.rsplit('.').next().unwrap_or(name);
        self.find(name).unwrap_or_else(code).to_owned()
    }

    pub fn fill(&self, name: &str, value: &str) -> String {
        self.say(name).replacen("{}", value, 1)
    }
}
