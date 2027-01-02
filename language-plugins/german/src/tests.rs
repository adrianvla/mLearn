use crate::{Packs, Source, answer, lexicon::MAX_LOOKUPS};
use mlearn_core::package::{
    AskPage, AskRequest, CheckRequest, CheckResult, Description, Found, LinksPage, ReadPage,
    ReadRequest,
};
use mlearn_language_sdk::{
    ResourceKeyPage,
    packs::{PackFiles, Slot},
    serde_json::{self, Value, json},
};
use std::{cell::Cell, collections::BTreeMap};

mod notes;
mod packs;
mod proper;

type Values = BTreeMap<String, Vec<u8>>;

/// The dictionary of `tests/fixture.json` with packs of `tests/packs.json`, in the key-value form of
/// the real files.
struct Fixture {
    values: Values,
    /// In the order of `Slot::ALL`.
    packs: [Option<Values>; 3],
    reads: Cell<usize>,
}

fn stored(all: BTreeMap<String, Value>) -> Values {
    let stored = all.into_iter().map(|(key, value)| match value {
        Value::String(text) => (key, text.into_bytes()),
        other => (key, other.to_string().into_bytes()),
    });
    stored.collect()
}

impl Fixture {
    /// With the English pack as the only one.
    fn load() -> Self {
        Self::with([Some("en"), None, None])
    }

    fn with(names: [Option<&str>; 3]) -> Self {
        let words = serde_json::from_str(include_str!("../tests/fixture.json")).unwrap();
        let packs: BTreeMap<String, BTreeMap<String, Value>> =
            serde_json::from_str(include_str!("../tests/packs.json")).unwrap();
        Self {
            values: stored(words),
            packs: names.map(|name| name.map(|name| stored(packs[name].clone()))),
            reads: Cell::new(0),
        }
    }

    fn first(&mut self) -> &mut Values {
        self.packs[0].as_mut().unwrap()
    }
}

impl PackFiles for Fixture {
    fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String> {
        self.reads.set(self.reads.get() + 1);
        let at = Slot::ALL.iter().position(|one| *one == slot).unwrap();
        Ok(self.packs[at]
            .as_ref()
            .ok_or("no such file")?
            .get(key)
            .cloned())
    }
}

impl Source for Fixture {
    fn word_value(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        self.reads.set(self.reads.get() + 1);
        Ok(self.values.get(key).cloned())
    }
    fn keys(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ResourceKeyPage, String> {
        let keys: Vec<String> = self
            .values
            .keys()
            .filter(|key| key.starts_with(prefix) && after.is_none_or(|after| key.as_str() > after))
            .take(limit + 1)
            .cloned()
            .collect();
        let more = keys.len() > limit;
        let keys: Vec<String> = keys.into_iter().take(limit).collect();
        Ok(ResourceKeyPage {
            next: more.then(|| keys[limit - 1].clone()),
            keys,
        })
    }
}

fn call(fixture: &Fixture, name: &str, input: Value) -> Result<Value, String> {
    let packs = Packs::open(fixture);
    fixture.reads.set(0);
    let answer = answer(name, input, fixture, &packs).map_err(|error| error.to_string());
    answer.map(|raw| serde_json::from_str(raw.get()).unwrap())
}

fn language() -> Description {
    serde_json::from_value(call(&Fixture::load(), "describe", json!({})).unwrap()).unwrap()
}

/// Reads one text and checks the answer as the host does.
fn read(text: &str) -> Vec<Found> {
    read_with(&Fixture::load(), text)
}

fn read_with(fixture: &Fixture, text: &str) -> Vec<Found> {
    let request: ReadRequest =
        serde_json::from_value(json!({"content": [{"ch": "text", "v": text}]})).unwrap();
    let value = call(fixture, "read", serde_json::to_value(&request).unwrap()).unwrap();
    let page: ReadPage = serde_json::from_value(value).unwrap();
    page.check(&language(), &request).unwrap();
    page.found.into_iter().next().unwrap()
}

fn place(text: &str, piece: &str, nth: usize) -> (u32, u32) {
    let (start, _) = text.match_indices(piece).nth(nth).unwrap();
    (start as u32, (start + piece.len()) as u32)
}

fn at<'a>(found: &'a [Found], places: &[(u32, u32)]) -> Vec<&'a Found> {
    found.iter().filter(|one| one.places == places).collect()
}

fn names(found: &Found) -> Vec<&str> {
    found.items.iter().map(|item| item.item.as_str()).collect()
}

/// The names of the words found at exactly these places.
fn words_at<'a>(found: &'a [Found], places: &[(u32, u32)]) -> Vec<&'a str> {
    let here = at(found, places);
    here.iter()
        .flat_map(|one| names(one))
        .filter(|name| name.starts_with("de:word/"))
        .collect()
}

fn rules(found: &[Found]) -> Vec<(&str, Vec<(u32, u32)>)> {
    found
        .iter()
        .flat_map(|one| {
            one.items
                .iter()
                .map(move |item| (item.item.as_str(), one.places.clone()))
        })
        .filter(|(name, _)| name.starts_with("de:rule/") || name.starts_with("de:expression/"))
        .collect()
}

#[test]
fn a_verb_in_two_pieces_is_one_word_in_two_places() {
    let text = "Er fährt den Baum um.";
    let found = read(text);
    let places = [place(text, "fährt", 0), place(text, " um", 0)];
    let places = [places[0], (places[1].0 + 1, places[1].1)];
    assert_eq!(words_at(&found, &places), ["de:word/umfahren/verb/sep"]);
    assert!(
        words_at(&found, &[places[1]]).is_empty(),
        "the prefix is no word of its own"
    );
}

#[test]
fn a_subordinate_clause_between_the_pieces_keeps_them_one_word() {
    let text = "Er fährt, wenn es dunkel ist, den Baum um.";
    let found = read(text);
    let um = place(text, "um.", 0);
    let places = [place(text, "fährt", 0), (um.0, um.0 + 2)];
    assert_eq!(words_at(&found, &places), ["de:word/umfahren/verb/sep"]);
}

#[test]
fn a_separable_verb_without_its_prefix_is_not_a_word_of_its_own() {
    let text = "Er fährt nach Hause.";
    assert_eq!(
        words_at(&read(text), &[place(text, "fährt", 0)]),
        ["de:word/fahren/verb"]
    );
}

#[test]
fn der_after_a_comma_is_relative_and_elsewhere_points() {
    let text = "Der Mann, der kommt.";
    assert_eq!(
        words_at(&read(text), &[place(text, "der", 0)]),
        ["de:word/der/pronoun/rel"]
    );
    let text = "Der kommt.";
    assert_eq!(
        words_at(&read(text), &[place(text, "Der", 0)]),
        ["de:word/der/pronoun/dem"]
    );
}

#[test]
fn the_position_of_the_verb_decides_between_separable_and_inseparable() {
    let text = "Er umfährt den Baum.";
    let found = read(text);
    assert_eq!(
        words_at(&found, &[place(text, "umfährt", 0)]),
        ["de:word/umfahren/verb/insep"]
    );
}

#[test]
fn two_readings_the_sentence_leaves_open_are_both_named_the_likeliest_first() {
    let text = "Ich will den Baum umfahren.";
    let found = read(text);
    assert_eq!(
        words_at(&found, &[place(text, "umfahren", 0)]),
        ["de:word/umfahren/verb/sep", "de:word/umfahren/verb/insep"]
    );
}

#[test]
fn the_perfect_is_a_rule_beside_its_verb_and_chooses_the_participle() {
    let text = "Er hat den Baum umfahren.";
    let found = read(text);
    let participle = place(text, "umfahren", 0);
    assert_eq!(
        words_at(&found, &[participle]),
        ["de:word/umfahren/verb/insep"]
    );
    assert!(rules(&found).contains(&("de:rule/perfect", vec![place(text, "hat", 0), participle])));
    let text = "Er hat viel gegessen.";
    let found = read(text);
    assert_eq!(
        words_at(&found, &[place(text, "gegessen", 0)]),
        ["de:word/essen/verb"]
    );
    assert_eq!(
        words_at(&found, &[place(text, "hat", 0)]),
        ["de:word/haben/verb"]
    );
}

#[test]
fn article_and_verb_decide_between_two_words_of_one_spelling() {
    let text = "Der See ist tief.";
    assert_eq!(
        words_at(&read(text), &[place(text, "See", 0)]),
        ["de:word/See/noun/der"]
    );
    let text = "Wir fahren an die See.";
    assert_eq!(
        words_at(&read(text), &[place(text, "See", 0)]),
        ["de:word/See/noun/die"]
    );
    let text = "Die Bank ist zu.";
    assert_eq!(
        words_at(&read(text), &[place(text, "Bank", 0)]),
        [
            "de:word/Bank/noun/die/Bänke",
            "de:word/Bank/noun/die/Banken"
        ]
    );
}

#[test]
fn den_tisch_names_the_word_with_its_gender_and_the_rule_for_the_case() {
    let text = "Ich sehe den Tisch.";
    let found = read(text);
    let tisch = at(&found, &[place(text, "Tisch", 0)]);
    let item = &tisch[0].items[0];
    assert_eq!(item.item.as_str(), "de:word/Tisch/noun/der");
    assert!(item.dots.iter().any(|dot| dot.as_str() == "de:gender/der"));
    assert!(rules(&found).contains(&(
        "de:rule/accusative",
        vec![place(text, "den", 0), place(text, "Tisch", 0)]
    )));
}

#[test]
fn a_voice_is_given_the_word_and_never_its_phonetic_signs() {
    let fixture = Fixture::load();
    let request = json!({"of": "items", "items": ["de:word/Tisch/noun/der"], "seen": []});
    let sounds = links(&fixture, request).items[0].sounds(&language());
    assert_eq!(sounds.spoken.as_deref(), Some("Tisch"));
    assert_eq!(sounds.reading, None);
    assert!(sounds.shown.is_some_and(|signs| signs.contains('ʃ')));
}

#[test]
fn spelling_falls_back_without_mixing_two_words() {
    for (text, piece, word) in [
        (
            "Die Strasse ist lang.",
            "Strasse",
            "de:word/Straße/noun/die",
        ),
        ("Das Maedchen geht.", "Maedchen", "de:word/Mädchen/noun/das"),
        ("Die Masse ist groß.", "Masse", "de:word/Masse/noun/die"),
        ("Die Maße sind groß.", "Maße", "de:word/Maß/noun/das"),
        ("Er sagt, daß es geht.", "daß", "de:word/dass/conjunction"),
        ("Tisch und Baum.", "Tisch", "de:word/Tisch/noun/der"),
    ] {
        assert_eq!(
            words_at(&read(text), &[place(text, piece, 0)]),
            [word],
            "{text}"
        );
    }
    for sign in ["-", "\u{ad}", "‐", "¬", "- \r"] {
        let text = format!("Die Zei{sign}\ntung ist da.");
        let found = read(&text);
        let start = place(&text, "Zei", 0).0;
        let word = at(&found, &[(start, place(&text, "tung", 0).1)]);
        assert_eq!(names(word[0]), ["de:word/Zeitung/noun/die"], "{text:?}");
        assert_eq!(word[0].clean.as_deref(), Some("Zeitung"));
    }
}

#[test]
fn spoken_forms_keep_their_exact_places() {
    let text = "Hab's gesehen, gibt's 'ne Zeit?";
    let found = read(text);
    assert_eq!(
        words_at(&found, &[place(text, "Hab's", 0)]),
        ["de:word/haben/verb"]
    );
    assert_eq!(
        words_at(&found, &[place(text, "gibt", 0)]),
        ["de:word/geben/verb"]
    );
    // Unknown words that start with a letter of two bytes once broke the reader.
    assert!(
        read("Über ärgert's Öl.")
            .iter()
            .all(|found| found.places[0].0 < 30)
    );
    let glued = place(text, "'s ", 1).0;
    assert_eq!(
        words_at(&found, &[(glued, glued + 2)]),
        ["de:word/es/pronoun"]
    );
    assert_eq!(
        words_at(&found, &[place(text, "'ne", 0)]),
        ["de:word/ein/article"]
    );
}

#[test]
fn a_dropped_ich_is_a_word_with_no_length() {
    let text = "Hab keine Zeit.";
    let found = read(text);
    assert_eq!(words_at(&found, &[(0, 0)]), ["de:word/ich/pronoun"]);
    assert!(words_at(&read("Ich sehe den Tisch."), &[(0, 0)]).is_empty());
}

#[test]
fn a_compound_in_no_dictionary_shows_its_parts_and_claims_no_word() {
    let text = "Das Arbeitszimmer.";
    let found = read(text);
    let whole = at(&found, &[place(text, "Arbeitszimmer", 0)]);
    assert_eq!(whole.len(), 1);
    assert!(whole[0].items.is_empty());
    let parts: Vec<_> = whole[0]
        .of
        .iter()
        .map(|&part| &found[part as usize])
        .collect();
    assert_eq!(parts[0].places, [place(text, "Arbeit", 0)]);
    assert_eq!(names(parts[0]), ["de:word/Arbeit/noun/die"]);
    assert_eq!(names(parts[1]), ["de:word/Zimmer/noun/das"]);
    let text = "Die Donaudampfschifffahrt.";
    let found = read(text);
    let whole = at(&found, &[place(text, "Donaudampfschifffahrt", 0)]);
    let parts: Vec<_> = whole[0]
        .of
        .iter()
        .map(|&part| names(&found[part as usize])[0])
        .collect();
    assert_eq!(
        parts,
        [
            "de:word/Donau/noun/die",
            "de:word/Dampf/noun/der",
            "de:word/Schiff/noun/das",
            "de:word/Fahrt/noun/die"
        ]
    );
    let text = "Der Handschuh.";
    assert_eq!(
        words_at(&read(text), &[place(text, "Handschuh", 0)]),
        ["de:word/Handschuh/noun/der"]
    );
}

/// The parts of a compound that claims no word, each with the words it can be.
fn parts(text: &str, piece: &str) -> Vec<String> {
    let found = read(text);
    let whole = at(&found, &[place(text, piece, 0)]);
    let [whole] = whole[..] else {
        panic!("{piece} is there once: {text}")
    };
    assert!(whole.items.is_empty() && !whole.content, "{text}");
    let parts = whole.of.iter().flat_map(|&at| names(&found[at as usize]));
    parts.map(String::from).collect()
}

#[test]
fn a_compound_with_a_capital_ends_in_a_noun_that_is_really_there() {
    for (text, piece, expected) in [
        (
            "Der Xyzzo-Konzern kommt.",
            "Xyzzo-Konzern",
            &["de:word/Konzern/noun/der"][..],
        ),
        (
            "Er kommt mit Online-Angeboten.",
            "Online-Angeboten",
            &["de:word/online/adjective", "de:word/Angebot/noun/das"],
        ),
        (
            "Die Abrechnungspanne.",
            "Abrechnungspanne",
            &["de:word/Abrechnung/noun/die", "de:word/Panne/noun/die"],
        ),
        (
            "Ich sehe den Betatest.",
            "Betatest",
            &["de:word/Beta/noun/das", "de:word/Test/noun/der"],
        ),
        ("Er kommt mit Sprach- und Xyzzo.", "Sprach-", &[]),
    ] {
        assert_eq!(parts(text, piece), expected, "{text}");
    }
}

#[test]
fn a_word_that_differs_only_in_capitals_a_hyphen_or_its_full_stop_is_the_same_word() {
    for (text, piece, expected) in [
        ("Ich sehe die EMail.", "EMail", "de:word/Email/noun/die"),
        (
            "Ich sehe die WebSite.",
            "WebSite",
            "de:word/Website/noun/die",
        ),
        (
            "Ich sehe die Web-Site.",
            "Web-Site",
            "de:word/Website/noun/die",
        ),
        ("Ich sehe es als pdf.", "pdf", "de:word/PDF/abbreviation"),
        ("Ich warte ca 3 Tage.", "ca", "de:word/ca./abbreviation"),
        (
            "Ich warte 3 Std. auf dich.",
            "Std.",
            "de:word/Std./abbreviation",
        ),
    ] {
        assert_eq!(word(text, piece), [expected], "{text}");
    }
    for (text, piece) in [("Es sind 5 mm lang.", "mm"), ("Ich sehe Ono.", "Ono")] {
        assert!(word(text, piece).is_empty(), "{text}");
    }
}

#[test]
fn a_cut_compound_takes_the_last_part_of_the_next_one() {
    let text = "Haupt- und Nebensatz";
    let found = read(text);
    let cut = at(&found, &[place(text, "Haupt-", 0)]);
    assert_eq!(names(cut[0]), ["de:word/Hauptsatz/noun/der"]);
}

#[test]
fn fixed_expressions_are_found_across_gaps() {
    let text = "Sie trifft eine Entscheidung.";
    let found = read(text);
    let places = vec![
        place(text, "trifft", 0),
        place(text, "eine", 0),
        place(text, "Entscheidung", 0),
    ];
    assert!(rules(&found).contains(&("de:expression/eine Entscheidung treffen", places)));
    let text = "Ich freue mich auf den Urlaub.";
    let found = read(text);
    let expressions: Vec<_> = rules(&found)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|n| n.starts_with("de:expression/"))
        .collect();
    assert_eq!(expressions, ["de:expression/sich auf etwas freuen"]);
    let text = "Ich warte auf dich.";
    let places = vec![place(text, "warte", 0), place(text, "auf", 0)];
    assert!(rules(&read(text)).contains(&("de:expression/auf jemanden warten", places)));
}

#[test]
fn a_list_of_expressions_may_be_written_with_blanks_or_escaped_signs() {
    let text = "Sie trifft eine Entscheidung.";
    let usual = read(text);
    assert!(
        rules(&usual)
            .iter()
            .any(|(name, _)| name.starts_with("de:expression/"))
    );
    for written in [
        |list: &str| list.replace(':', ": "),
        |list: &str| list.replace("treffen", "tre\\u0066fen"),
    ] {
        let mut fixture = Fixture::load();
        for (key, value) in &mut fixture.values {
            if key.starts_with("expression/") {
                *value = written(std::str::from_utf8(value).unwrap()).into_bytes();
            }
        }
        assert_eq!(rules(&read_with(&fixture, text)), rules(&usual));
    }
}

#[test]
fn a_word_glued_to_the_one_before_it_leaves_both_to_be_found() {
    for (text, first, second, expected) in [
        (
            "Willste schlafen?",
            "Willst",
            "e",
            ["de:word/wollen/verb", "de:word/du/pronoun"],
        ),
        (
            "Meinste das?",
            "Meinst",
            "e",
            ["de:word/meinen/verb", "de:word/du/pronoun"],
        ),
        (
            "Isses gut?",
            "Iss",
            "es",
            ["de:word/sein/verb", "de:word/es/pronoun"],
        ),
        (
            "Das ist so'n Mann.",
            "so",
            "'n",
            ["de:word/so/adverb", "de:word/ein/article"],
        ),
        (
            "Ich würd's sehen.",
            "würd",
            "'s",
            ["de:word/werden/verb", "de:word/es/pronoun"],
        ),
        (
            "Das ist so’n Mann.",
            "so",
            "’n",
            ["de:word/so/adverb", "de:word/ein/article"],
        ),
        (
            "Geht's gut?",
            "Geht",
            "'s",
            ["de:word/gehen/verb", "de:word/es/pronoun"],
        ),
    ] {
        let from = text.find(&[first, second].concat()).unwrap() as u32;
        let middle = from + first.len() as u32;
        let found = read(text);
        let names = [(from, middle), (middle, middle + second.len() as u32)]
            .map(|place| words_at(&found, &[place]).concat());
        assert_eq!(names, expected, "{text}");
    }
    assert_eq!(
        word("Das würd' ich sehen.", "würd"),
        ["de:word/werden/verb"]
    );
    assert_eq!(word("Im Garten.", "Im"), ["de:word/im/contraction"]);
}

#[test]
fn an_adverb_that_is_free_is_no_prefix() {
    for (text, piece, verb) in [
        ("Mach's gut!", "Mach", "de:word/machen/verb"),
        ("Er kommt gleich.", "kommt", "de:word/kommen/verb"),
    ] {
        assert_eq!(word(text, piece), [verb], "{text}");
    }
    let text = "Das kommt dem Mann gleich.";
    assert_eq!(
        pair(text, "kommt", "gleich"),
        ["de:word/gleichkommen/verb/sep"]
    );
    let text = "Wir lernen uns kennen.";
    assert_eq!(
        pair(text, "lernen", "kennen"),
        ["de:word/kennenlernen/verb/sep"]
    );
}

#[test]
fn a_verb_is_chosen_by_the_object_it_asks_for() {
    for (text, piece, expected) in [
        (
            "Er hat den Baum gebraucht.",
            "gebraucht",
            &["de:word/brauchen/verb"][..],
        ),
        (
            "Er hat an dem Baum gehorcht.",
            "gehorcht",
            &["de:word/horchen/verb"],
        ),
        (
            "Er hat gehorcht.",
            "gehorcht",
            &["de:word/gehorchen/verb/insep", "de:word/horchen/verb"],
        ),
        (
            "Er will den Satz übersetzen.",
            "übersetzen",
            &["de:word/übersetzen/verb/insep"],
        ),
        (
            "Er will mit dem Mann übersetzen.",
            "übersetzen",
            &[
                "de:word/übersetzen/verb/insep",
                "de:word/übersetzen/verb/sep",
            ],
        ),
    ] {
        assert_eq!(word(text, piece), expected, "{text}");
    }
}

#[test]
fn the_verb_decides_between_sie_and_polite_sie() {
    let text = "Sie geht nach Hause.";
    assert_eq!(
        words_at(&read(text), &[place(text, "Sie", 0)]),
        ["de:word/sie/pronoun"]
    );
    let text = "Sie kommen.";
    assert_eq!(
        words_at(&read(text), &[place(text, "Sie", 0)]),
        ["de:word/sie/pronoun", "de:word/Sie/pronoun"]
    );
}

#[test]
fn je_desto_and_zu_with_infinitive_are_rules() {
    let text = "Je länger, desto besser.";
    assert!(rules(&read(text)).contains(&(
        "de:rule/je-desto",
        vec![place(text, "Je", 0), place(text, "desto", 0)]
    )));
    let text = "Er versucht zu schlafen.";
    assert!(rules(&read(text)).contains(&(
        "de:rule/zu-infinitive",
        vec![place(text, "zu", 0), place(text, "schlafen", 0)]
    )));
}

/// The words at the place of one piece of the text.
fn word(text: &str, piece: &str) -> Vec<String> {
    let found = read(text);
    let words = words_at(&found, &[place(text, piece, 0)]);
    words.into_iter().map(String::from).collect()
}

/// The words in two places of the text.
fn pair(text: &str, verb: &str, prefix: &str) -> Vec<String> {
    let found = read(text);
    let last = text.match_indices(prefix).count() - 1;
    let words = words_at(&found, &[place(text, verb, 0), place(text, prefix, last)]);
    words.into_iter().map(String::from).collect()
}

#[test]
fn a_capital_at_the_start_or_in_a_text_in_capitals_marks_no_noun() {
    for (text, piece, expected) in [
        ("Für den Mann.", "Für", "de:word/für/preposition"),
        ("Morgen kommt sie.", "Morgen", "de:word/morgen/adverb"),
        ("Es kommt.", "Es", "de:word/es/pronoun"),
        ("Im Garten.", "Im", "de:word/im/contraction"),
        ("Spiele sind gut.", "Spiele", "de:word/Spiel/noun/das"),
        ("RUHE BITTE", "BITTE", "de:word/bitte/adverb"),
        ("Der Morgen kommt.", "Morgen", "de:word/Morgen/noun/der"),
    ] {
        assert_eq!(word(text, piece), [expected], "{text}");
    }
}

#[test]
fn quotations_brackets_and_inserted_clauses_leave_the_main_clause_whole() {
    for text in [
        "Sie ruft unter dem Titel \"Neue Wege\" den Mann auf.",
        "Sie ruft (es ist früh) den Mann auf.",
        "Sie ruft – es ist früh – den Mann auf.",
        "Sie ruft,\nwenn es dunkel ist,\nden Mann auf.",
    ] {
        assert_eq!(
            pair(text, "ruft", "auf"),
            ["de:word/aufrufen/verb/sep"],
            "{text}"
        );
    }
    let text = "Er bot der Frau, die neben ihm saß, seinen Platz an.";
    assert_eq!(pair(text, "bot", "an"), ["de:word/anbieten/verb/sep"]);
    let text = "Wir laden euch ein zum Fest.";
    assert_eq!(pair(text, "laden", "ein"), ["de:word/einladen/verb/sep"]);
}

#[test]
fn a_verb_in_two_pieces_is_never_its_inseparable_twin() {
    let text = "Er stellt die Uhr um.";
    assert_eq!(pair(text, "stellt", "um"), ["de:word/umstellen/verb/sep"]);
}

#[test]
fn a_verb_that_is_no_word_without_its_prefix_needs_the_prefix() {
    let mut fixture = Fixture::load();
    let line = "anstrengen/verb/sep\tstrengt\tpi3s- pi2p-\t9";
    let entry = json!({"lemma": "anstrengen", "class": "verb", "prefix": "an", "separable": true});
    fixture.values.insert("form/strengt".into(), line.into());
    fixture.values.insert(
        "entry/anstrengen/verb/sep".into(),
        entry.to_string().into_bytes(),
    );
    let words = |text: &str, places: &[(u32, u32)]| -> Vec<String> {
        let found = read_with(&fixture, text);
        let words = words_at(&found, places);
        words.into_iter().map(String::from).collect()
    };
    let text = "Das strengt den Mann an.";
    assert_eq!(
        words(text, &[place(text, "strengt", 0), place(text, "an", 1)]),
        ["de:word/anstrengen/verb/sep"]
    );
    for text in ["Das strengt den Mann.", "Das strengt den Mann um."] {
        assert!(
            words(text, &[place(text, "strengt", 0)]).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn an_unknown_noun_keeps_its_article_and_a_sure_last_part() {
    let text = "Der Blorbax kommt.";
    assert_eq!(word(text, "Der"), ["de:word/der/article"]);
    let mut fixture = Fixture::load();
    fixture.values.remove("form/donau");
    let line = "Schifffahrt/noun/die\tSchifffahrt\tns gs ds as\t9";
    fixture
        .values
        .insert("form/schifffahrt".into(), line.into());
    let text = "Die Donauschifffahrt kommt.";
    let found = read_with(&fixture, text);
    let whole = at(&found, &[place(text, "Donauschifffahrt", 0)]);
    let [last] = whole[0].of[..] else {
        panic!("only the last part is known")
    };
    let last = &found[last as usize];
    assert_eq!(names(last), ["de:word/Schifffahrt/noun/die"]);
    assert_eq!(last.places, [place(text, "schifffahrt", 0)]);
    assert!(whole[0].items.is_empty());
    let text = "Das XYZ-Zimmer kommt.";
    let found = read(text);
    let whole = at(&found, &[place(text, "XYZ-Zimmer", 0)]);
    let parts: Vec<_> = whole[0].of.iter().map(|&at| &found[at as usize]).collect();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].places, [place(text, "Zimmer", 0)]);
}

#[test]
fn a_polite_pronoun_has_a_capital() {
    let mut fixture = Fixture::load();
    let lines = "Du/pronoun\tdich\t3s-acc\t9\ndu/pronoun\tdich\t2s-acc\t9";
    fixture.values.insert("form/dich".into(), lines.into());
    let text = "Ich sehe dich.";
    let found = read_with(&fixture, text);
    assert_eq!(
        words_at(&found, &[place(text, "dich", 0)]),
        ["de:word/du/pronoun"]
    );
}

#[test]
fn a_verb_with_sich_asks_for_something_of_its_own_and_no_link_comes_twice() {
    let mut fixture = Fixture::load();
    let key = "entry/fahren/verb";
    let mut entry: Value = serde_json::from_slice(&fixture.values[key]).unwrap();
    entry["asks"] = json!([
        {"case": "gen"}, {"case": "gen"}, {"reflexive": true},
        {"case": "gen", "reflexive": true},
        {"case": "acc", "preposition": "auf", "reflexive": true}
    ]);
    fixture
        .values
        .insert(key.into(), entry.to_string().into_bytes());
    let request = json!({"of": "items", "items": ["de:word/fahren/verb"], "seen": []});
    let page = links(&fixture, request);
    let asks = page.items[0]
        .links
        .iter()
        .filter(|link| link.kind == "asks");
    let patterns: Vec<_> = asks
        .flat_map(|link| link.ends.iter())
        .filter(|(end, _)| end.as_str() == "pattern")
        .map(|(_, meaning)| meaning.shown[0].v.as_str())
        .collect();
    assert_eq!(
        patterns,
        [
            "+ genitive",
            "sich",
            "sich + genitive",
            "sich auf + accusative"
        ]
    );
}

#[test]
fn an_entry_that_cannot_be_read_costs_only_itself() {
    let ids = ["de:word/Tisch/noun/der", "de:word/Baum/noun/der"];
    let request = json!({"of": "items", "items": ids, "seen": []});
    let mut fixture = Fixture::load();
    let whole = links(&fixture, request.clone());
    let key = "entry/Tisch/noun/der";
    let mut entry: Value = serde_json::from_slice(&fixture.values[key]).unwrap();
    entry["plural"] = json!({"not": "a list"});
    fixture
        .values
        .insert(key.into(), entry.to_string().into_bytes());
    let page = links(&fixture, request.clone());
    assert_eq!(page.items[0].senses, whole.items[0].senses);
    assert_eq!(page.items[1], whole.items[1]);
    fixture.values.insert(key.into(), b"x broken".to_vec());
    let page = links(&fixture, request);
    assert!(
        page.items[0]
            .links
            .iter()
            .all(|link| link.kind == "written")
    );
    assert_eq!(page.items[1], whole.items[1]);
}

#[test]
fn only_a_prefix_is_joined_to_the_verb() {
    for (text, verb, other) in [
        ("Er geht mit und ohne den Mann.", "geht", "mit"),
        ("Er geht mit dem Mann.", "geht", "mit"),
        ("Er schreibt gut.", "schreibt", "gut"),
        ("Er kommt immer wieder.", "kommt", "wieder"),
        ("Er geht mit und ohne den Mann schlafen.", "geht", "mit"),
    ] {
        assert!(pair(text, verb, other).is_empty(), "{text}");
        assert_eq!(word(text, other).len(), 1, "{text}");
    }
    let text = "Er hält den Mann fest.";
    assert_eq!(pair(text, "hält", "fest"), ["de:word/festhalten/verb/sep"]);
    for text in ["Bill kommt.", "Ich sehe Bill."] {
        assert!(word(text, "Bill").is_empty(), "{text}");
    }
}

#[test]
fn small_words_have_the_class_of_their_place() {
    for (text, piece, expected) in [
        ("Er geht mit dem Mann.", "mit", "de:word/mit/preposition"),
        (
            "Während er schläft, kommt sie.",
            "Während",
            "de:word/während/conjunction",
        ),
        (
            "Während der Fahrt schläft er.",
            "Während",
            "de:word/während/preposition",
        ),
        ("Den sehe ich.", "Den", "de:word/der/pronoun"),
        ("Ich sehe den Mann.", "den", "de:word/der/article"),
        ("Ich warte lange.", "lange", "de:word/lange/adverb"),
        ("Er ist gut.", "gut", "de:word/gut/adjective"),
        ("Er schläft gut.", "gut", "de:word/gut/adverb"),
    ] {
        assert_eq!(word(text, piece), [expected], "{text}");
    }
}

#[test]
fn what_a_verb_asks_for_decides_between_two_verbs_with_one_participle() {
    assert_eq!(
        word("Hast du das gehört?", "gehört"),
        ["de:word/hören/verb"]
    );
    assert_eq!(word("Hast du das gehört?", "Hast"), ["de:word/haben/verb"]);
    assert_eq!(
        word("Das hat mir gehört.", "gehört"),
        ["de:word/gehören/verb/insep"]
    );
}

#[test]
fn a_listed_contraction_is_still_its_two_words() {
    for text in ["Gibt's das?", "Es ist, gibt's das?"] {
        let piece = if text.starts_with('G') {
            "Gibt"
        } else {
            "gibt"
        };
        assert_eq!(word(text, piece), ["de:word/geben/verb"], "{text}");
        assert_eq!(word(text, "'s"), ["de:word/es/pronoun"], "{text}");
    }
}

#[test]
fn a_verb_is_connected_with_its_preposition_each_time() {
    let text = "Wir warten auf den Mann, dann warten wir auf den Baum.";
    let name = "de:expression/auf jemanden warten";
    let found = read(text);
    let mut there: Vec<_> = rules(&found)
        .into_iter()
        .filter(|(n, _)| *n == name)
        .collect();
    there.sort();
    let twice = [0, 1].map(|nth| {
        (
            name,
            vec![place(text, "warten", nth), place(text, "auf", nth)],
        )
    });
    assert_eq!(there, twice);
    // *darauf* stands for a thing, never for a person.
    assert!(expressions("Ich warte darauf.").is_empty());
    assert_eq!(
        expressions("Ich freue mich darauf."),
        ["sich auf etwas freuen"]
    );
}

#[test]
fn an_unknown_word_is_found_with_its_place_and_nothing_else() {
    let text = "Ich sehe Xyzzo 12.";
    let found = read(text);
    let unknown = at(&found, &[place(text, "Xyzzo", 0)]);
    assert_eq!(unknown.len(), 1);
    assert!(unknown[0].items.is_empty() && unknown[0].of.is_empty() && !unknown[0].content);
    assert!(at(&found, &[place(text, "12", 0)]).is_empty());
}

#[test]
fn a_command_starts_with_its_verb_although_it_looks_like_a_noun() {
    let text = "Fang bitte an!";
    assert_eq!(pair(text, "Fang", "an"), ["de:word/anfangen/verb/sep"]);
    for text in ["Halt das fest!", "Halt das bitte fest!", "Halt das fest."] {
        assert_eq!(
            pair(text, "Halt", "fest"),
            ["de:word/festhalten/verb/sep"],
            "{text}"
        );
    }
    assert_eq!(
        word("Lauf!", "Lauf"),
        ["de:word/laufen/verb", "de:word/Lauf/noun/der"]
    );
    assert_eq!(word("Lauf der Frau.", "Lauf")[0], "de:word/Lauf/noun/der");
    assert_eq!(word("Ruhe!", "Ruhe")[0], "de:word/Ruhe/noun/die");
    // It is a command, so no *ich* is left out.
    assert!(at(&read("Halt das fest."), &[(0, 0)]).is_empty());
    assert_eq!(word("Aber das Haus!", "Aber"), ["de:word/aber/conjunction"]);
}

#[test]
fn sein_with_a_participle_is_the_perfect_only_of_a_verb_with_sein() {
    let names = |text: &str| -> Vec<String> {
        let found = read(text);
        let named = rules(&found).into_iter().map(|(name, _)| name.to_owned());
        named.filter(|name| !name.ends_with("nominative")).collect()
    };
    assert_eq!(names("Er ist gelandet."), ["de:rule/perfect"]);
    let text = "Die Tür ist geschlossen.";
    assert_eq!(names(text), ["de:rule/state-passive"]);
    assert_eq!(
        word(text, "geschlossen"),
        ["de:word/schließen/verb", "de:word/geschlossen/adjective"]
    );
    let text = "Das Haus ist gebaut worden.";
    assert_eq!(names(text), ["de:rule/passive", "de:rule/perfect"]);
    assert_eq!(word(text, "gebaut"), ["de:word/bauen/verb"]);
}

#[test]
fn words_told_apart_by_their_meaning_are_both_named() {
    let ids = [
        "de:word/Gericht/noun/das/~z7ewum",
        "de:word/Gericht/noun/das/~n3db5z",
    ];
    assert_eq!(word("Das Gericht ist gut.", "Gericht"), ids);
    let request = json!({"of": "items", "items": ids, "seen": []});
    let page = links(&Fixture::load(), request);
    assert!(page.items.iter().all(|item| {
        item.facts
            .iter()
            .all(|fact| !format!("{fact:?}").contains('~'))
    }));
}

fn links(fixture: &Fixture, request: Value) -> LinksPage {
    let in_list = request["of"] == "page";
    let page: LinksPage = serde_json::from_value(call(fixture, "links", request).unwrap()).unwrap();
    page.check(&language(), in_list).unwrap();
    page
}

#[test]
fn a_meaning_leads_only_to_links_that_are_about_it() {
    let fixture = Fixture::load();
    let items = ["de:word/Zeitung/noun/die", "de:word/vernehmen/verb/insep"];
    let page = links(&fixture, json!({"of": "items", "items": items, "seen": []}));
    let mut chosen = 0;
    for item in &page.items {
        for sense in &item.senses {
            let meant = item.meant_by(&sense.dot, &language());
            for main in meant.values() {
                let link = item
                    .links
                    .iter()
                    .find(|link| link.link == main.link)
                    .unwrap();
                let is_about =
                    |dot: &mlearn_core::history::Dot| link.ends.values().any(|end| end.dot == *dot);
                let mut others = item.senses.iter().filter(|other| other.dot != sense.dot);
                assert!(
                    !others.any(|other| is_about(&other.dot)),
                    "{}: {}",
                    sense.dot,
                    main
                );
            }
            chosen += usize::from(!meant.is_empty() && meant != item.main);
        }
    }
    assert!(chosen > 0, "none of these words has a second meaning");
}

#[test]
fn worked_out_values_are_facts_with_their_reason_and_stored_ones_are_links() {
    let fixture = Fixture::load();
    let page = links(
        &fixture,
        json!({"of": "items", "items": ["de:word/Handschuh/noun/der", "de:word/Zeitung/noun/die", "de:word/fahren/verb", "de:word/Gift/noun/das", "de:word/Velo/noun/das"], "seen": []}),
    );
    let [handschuh, zeitung, fahren, gift, velo] = &page.items[..] else {
        panic!("five items")
    };
    assert!(!handschuh.links.iter().any(|link| link.kind == "gender"));
    let gender = handschuh
        .facts
        .iter()
        .find(|fact| fact.label == "Gender")
        .unwrap();
    assert_eq!(gender.values, ["der (like Schuh)"]);
    assert!(
        handschuh
            .facts
            .iter()
            .any(|fact| fact.label == "Made of" && fact.values == ["Hand", "schuh"])
    );
    assert!(handschuh.senses[0].texts == ["glove"]);
    assert_eq!(zeitung.facts[0].values, ["die (ending -ung)"]);
    let kinds: Vec<_> = fahren.links.iter().map(|link| link.kind.as_str()).collect();
    for kind in [
        "past",
        "participle",
        "present",
        "auxiliary",
        "written",
        "heard",
        "reading",
    ] {
        assert!(kinds.contains(&kind), "{kind}");
    }
    assert!(
        gift.facts
            .iter()
            .any(|fact| fact.values == ["gift (present) – English"])
    );
    let written = velo
        .links
        .iter()
        .find(|link| link.kind == "written")
        .unwrap();
    assert_eq!(written.place.as_deref(), Some("Switzerland"));
}

#[test]
fn bridges_join_words_without_claiming_a_strength() {
    let fixture = Fixture::load();
    let page = links(
        &fixture,
        json!({"of": "around", "item": "de:word/vernehmen/verb/insep", "after": null}),
    );
    let bridge = page
        .bridges
        .iter()
        .find(|bridge| bridge.kind == "same-base")
        .unwrap();
    assert!(bridge.to.link.as_str().contains("nehmen"));
    assert_eq!((bridge.helps, bridge.confuses), (None, None));
    let page = links(
        &fixture,
        json!({"of": "around", "item": "de:word/See/noun/der", "after": null}),
    );
    let kinds: Vec<_> = page
        .bridges
        .iter()
        .map(|bridge| bridge.kind.as_str())
        .collect();
    assert_eq!(kinds, ["same-form", "same-sound"]);
    let page = links(
        &fixture,
        json!({"of": "around", "item": "de:word/Gift/noun/das", "after": null}),
    );
    assert_eq!(page.bridges[0].kind, "false-friend");
    let page = links(
        &fixture,
        json!({"of": "around", "item": "de:word/Handschuh/noun/der", "after": null}),
    );
    assert!(page.bridges.iter().all(|bridge| bridge.kind == "part-of") && page.bridges.len() == 2);
}

#[test]
fn the_page_goes_through_every_entry_once() {
    let fixture = Fixture::load();
    let mut after = Value::Null;
    let mut seen = Vec::new();
    loop {
        let page = links(&fixture, json!({"of": "page", "after": after, "limit": 5}));
        assert_eq!(page.total, Some(38));
        seen.extend(page.items.iter().map(|item| item.item.to_string()));
        match page.next {
            Some(next) => after = json!(next),
            None => break,
        }
    }
    let entries = fixture
        .values
        .keys()
        .filter(|key| key.starts_with("entry/"))
        .count();
    assert_eq!(seen.len(), entries);
}

#[test]
fn questions_are_asked_and_checked_through_the_shared_calls() {
    let fixture = Fixture::load();
    let request =
        json!({"item": "de:word/Tisch/noun/der", "own": null, "links": [], "options": null});
    let parsed: AskRequest = serde_json::from_value(request.clone()).unwrap();
    let page: AskPage = serde_json::from_value(call(&fixture, "ask", request).unwrap()).unwrap();
    page.check(&language(), &parsed).unwrap();
    assert!(!page.questions.is_empty());
    let gender = page
        .questions
        .iter()
        .flat_map(|q| &q.parts)
        .find(|part| part.ability.as_deref() == Some("org.mlearn.german:gender"));
    assert!(gender.is_some());
    let meaning = page
        .questions
        .iter()
        .find(|q| {
            q.parts
                .iter()
                .any(|p| p.ability.as_deref() == Some("org.mlearn.german:meaning"))
        })
        .unwrap();
    let link = meaning.parts[0].id.clone();
    let request = json!({"item": "de:word/Tisch/noun/der", "own": null, "links": [link], "options": {"seed": 7, "others": ["de:word/Baum/noun/der"]}});
    let page: AskPage = serde_json::from_value(call(&fixture, "ask", request).unwrap()).unwrap();
    let question = &page.questions[0];
    let check = json!({"task": question.task, "response": {"chose": {"options": [], "chosen": 1}}});
    let parsed: CheckRequest = serde_json::from_value(check.clone()).unwrap();
    let result: CheckResult = serde_json::from_value(
        call(&fixture, "check", serde_json::to_value(parsed).unwrap()).unwrap(),
    )
    .unwrap();
    result
        .check(question.parts.iter().map(|part| part.id.as_str()))
        .unwrap();
}

#[test]
fn an_expression_is_found_by_its_name_alone_in_every_call() {
    let fixture = Fixture::load();
    for name in ["es gibt", "sich auf etwas freuen", "weder … noch"] {
        let item = format!("de:expression/{name}");
        for request in [
            json!({"of": "items", "items": [item], "seen": []}),
            json!({"of": "around", "item": item, "after": null}),
        ] {
            links(&fixture, request);
        }
        let ask = json!({"item": item, "own": null, "links": [], "options": null});
        let asked = call(&fixture, "ask", ask).unwrap();
        assert!(!asked["questions"].as_array().unwrap().is_empty(), "{name}");
    }
    let unknown = json!({"of": "around", "item": "de:expression/es nimmt", "after": null});
    let refused = call(&fixture, "links", unknown).unwrap_err();
    assert_eq!(refused, "No answer: NoEntry");
}

#[test]
fn gern_and_wieder_are_a_prefix_only_where_the_sentence_asks_for_it() {
    let text = "Ich hab dich gern.";
    assert_eq!(pair(text, "hab", "gern"), ["de:word/gernhaben/verb/sep"]);
    let text = "Er gibt mir den Tisch wieder.";
    assert_eq!(
        pair(text, "gibt", "wieder"),
        ["de:word/wiedergeben/verb/sep"]
    );
    for (text, verb, free) in [
        ("Das hätt ich gern.", "hätt", "gern"),
        ("Er gibt mir wieder den Tisch.", "gibt", "wieder"),
        ("Er gibt mir den Tisch immer wieder.", "gibt", "wieder"),
        ("Er kommt wieder.", "kommt", "wieder"),
    ] {
        assert!(pair(text, verb, free).is_empty(), "{text}");
        assert_eq!(word(text, free), [format!("de:word/{free}/adverb")]);
    }
}

#[test]
fn a_separable_verb_and_its_twin_are_told_apart_or_ordered_by_weight() {
    let (sep, insep) = ("de:word/umgehen/verb/sep", "de:word/umgehen/verb/insep");
    for (text, expected) in [
        ("Er will umgehen.", &[sep, insep][..]),
        ("Er will mit dem Mann umgehen.", &[sep]),
        ("Er will den Baum umgehen.", &[insep]),
        ("Wir umgehen den Baum.", &[insep]),
        ("Er versucht zu umgehen.", &[insep]),
    ] {
        assert_eq!(word(text, "umgehen"), expected, "{text}");
    }
    assert_eq!(
        word("Er will unterziehen.", "unterziehen"),
        [
            "de:word/unterziehen/verb/insep",
            "de:word/unterziehen/verb/sep"
        ]
    );
}

#[test]
fn an_adjective_made_of_a_participle_comes_first_after_sein_werden_and_kommen() {
    for (text, piece, first) in [
        ("Er ist verlegen.", "verlegen", "verlegen/adjective"),
        ("Er ist es gewohnt.", "gewohnt", "gewohnt/adjective"),
        ("Das kommt mir gelegen.", "gelegen", "gelegen/adjective"),
        ("Er wird verrückt.", "verrückt", "verrückt/adjective"),
        ("Er wird verlegen.", "verlegen", "verlegen/verb/insep"),
        ("Er hat gut gewohnt.", "gewohnt", "wohnen/verb"),
    ] {
        assert_eq!(word(text, piece)[0], format!("de:word/{first}"), "{text}");
    }
    let passive = |text: &str| {
        let found = read(text);
        let mut rules = rules(&found).into_iter();
        rules.any(|(name, _)| name == "de:rule/passive")
    };
    assert!(!passive("Er wird verrückt."));
    assert!(passive("Das Haus wird gebaut."));
}

#[test]
fn an_expression_of_small_words_needs_them_in_their_order() {
    for (text, name, there) in [
        ("Wir gehen zu zweit.", "zu zweit", true),
        ("Wir gehen zweit zu.", "zu zweit", false),
        ("Er ist weder gut noch tief.", "weder … noch", true),
        ("Noch ist er weder gut.", "weder … noch", false),
    ] {
        let found = read(text);
        let name = format!("de:expression/{name}");
        let named = rules(&found).iter().any(|(rule, _)| *rule == name);
        assert_eq!(named, there, "{text}");
    }
}

/// The names of the expressions in a text.
fn expressions(text: &str) -> Vec<String> {
    let found = read(text);
    let named = rules(&found).into_iter();
    named
        .filter_map(|(name, _)| name.strip_prefix("de:expression/"))
        .map(String::from)
        .collect()
}

#[test]
fn an_expression_is_named_only_where_its_words_belong_together() {
    for (text, expected) in [
        // The open place needs a person, and the verb is the main one.
        ("Du kannst mich mal!", &["jemanden mal können"][..]),
        ("Kannst du mir mal helfen?", &[]),
        ("Kannst du mal kommen?", &[]),
        ("Kannst du den Baum mal sehen?", &[]),
        // An adjective belongs to its noun, and a greeting has no article.
        ("Na, altes Haus!", &["altes Haus"]),
        ("Mein altes Haus ist gut.", &[]),
        ("Das Haus ist alt.", &[]),
        ("Der alte Mann sieht das Haus.", &[]),
        // The reflexive pronoun is that of the subject.
        ("Er lässt sich gehen.", &["sich gehen lassen"]),
        ("Lass dich nicht gehen.", &["sich gehen lassen"]),
        ("Lass uns gehen.", &[]),
        ("Er kommt zu sich.", &["zu sich kommen"]),
        ("Ich komme zu dir.", &[]),
        // The noun is an object by itself.
        ("Du hast recht.", &["Recht haben"]),
        ("Er hat Recht.", &["Recht haben"]),
        ("Er hat ein Recht.", &[]),
        ("Er hat drei Recht.", &[]),
        ("Sie trifft auf eine Entscheidung.", &[]),
        (
            "Sie trifft eine gute Entscheidung.",
            &["eine Entscheidung treffen"],
        ),
        // A wish, and two things that are only two things.
        ("Ich hätte gern den Tisch.", &[]),
        ("Ich sehe Tische und Bäume.", &[]),
    ] {
        assert_eq!(expressions(text), expected, "{text}");
    }
}

#[test]
fn der_before_a_number_in_a_relative_clause_is_a_pronoun() {
    for text in [
        "Der Mann, der drei Tische hat, kommt.",
        "Der Mann, der 3 Tische hat, kommt.",
    ] {
        let found = read(text);
        let der = place(text, "der ", 0);
        let der = (der.0, der.1 - 1);
        assert_eq!(words_at(&found, &[der]), ["de:word/der/pronoun/rel"]);
        assert!(
            rules(&found)
                .iter()
                .all(|(name, _)| *name != "de:rule/genitive"),
            "{text}"
        );
    }
    let text = "Die Hand der drei Lehrer ist gut.";
    assert_eq!(word(text, "der"), ["de:word/der/article"]);
}

#[test]
fn a_bridge_leads_only_to_a_meaning_that_is_there() {
    let mut fixture = Fixture::load();
    fixture.first().remove("item/de:word/See/noun/die");
    let request = json!({"of": "around", "item": "de:word/See/noun/der", "after": null});
    let page = links(&fixture, request);
    assert!(page.bridges.is_empty(), "{:?}", page.bridges);
}

#[test]
fn damaged_data_is_an_error_of_its_own() {
    let read = |fixture: &Fixture, text: &str| {
        let request = json!({"content": [{"ch": "text", "v": text}]});
        call(fixture, "read", request)
    };
    for (key, value) in [
        ("form/haus", &b"\xff\xfe"[..]),
        ("form/haus", b"no line"),
        ("joins/geben", b"\xff\xfe"),
        ("expression/geben", b"[{\"name\":"),
    ] {
        let mut fixture = Fixture::load();
        fixture.values.insert(key.into(), value.to_vec());
        let refused = read(&fixture, "Es gibt das Haus auf.").unwrap_err();
        assert_eq!(refused, "The dictionary is damaged", "{key}");
    }
    let mut fixture = Fixture::load();
    let list = b"[{\"name\":".to_vec();
    fixture.values.insert("expression/geben".into(), list);
    let request = json!({"of": "items", "items": ["de:expression/es gibt"], "seen": []});
    let refused = call(&fixture, "links", request).unwrap_err();
    assert_eq!(refused, "The dictionary is damaged");
}

#[test]
fn a_meaning_is_credited_to_who_wrote_it() {
    let fixture = Fixture::load();
    let credit = |item: &str| {
        let request = json!({"of": "items", "items": [item], "seen": []});
        links(&fixture, request).items[0].attribution.clone()
    };
    let hand = credit("de:expression/eine Entscheidung treffen");
    assert!(hand.starts_with("Meanings: mLearn, CC-BY-SA-4.0. Word: Wiktionary"));
    assert!(credit("de:word/Tisch/noun/der").starts_with("Meanings: English Wiktionary,"));
    let all = language().attribution;
    for source in [
        "Wiktionary",
        "FrequencyWords",
        "UD German GSD",
        "mLearn tests",
    ] {
        assert!(all.contains(source), "{source}");
    }
}

#[test]
fn ss_for_sharp_s_reaches_every_word_of_the_form() {
    let text = "Ich weiss, daß er kommt.";
    assert_eq!(word(text, "weiss"), ["de:word/wissen/verb"]);
    let text = "Der Tisch ist weiss.";
    assert_eq!(word(text, "weiss"), ["de:word/weiß/adjective"]);
}

#[test]
fn a_dropped_ich_is_named_only_where_the_clause_is_no_command() {
    let ich = |text: &str| words_at(&read(text), &[(0, 0)]).len();
    for text in [
        "Komme gleich.",
        "Hab keine Zeit.",
        "Hab den Mann gesehen.",
        "Bin gleich da.",
        "Weiß nicht.",
        "Weiss nicht.",
        "Freue mich.",
    ] {
        assert_eq!(ich(text), 1, "{text}");
    }
    for text in [
        "Lass uns gehen.",
        "Lass uns gehen!",
        "Geh.",
        "Geh nach Hause.",
        "Komm!",
        "Komm mit.",
        "Mach das auf.",
        "Mach gleich auf!",
        "Warte.",
        "Warte auf den Mann.",
        "Komme!",
        "Komme gleich!",
        "Komme mit dem Mann.",
        "Hab keine Angst.",
        "Komme ich gleich.",
        "Weiß der Mann, dass er kommt.",
        "War gut.",
        "Muss gut sein.",
    ] {
        assert_eq!(ich(text), 0, "{text}");
    }
}

#[test]
fn an_adverb_that_is_hardly_ever_a_verb_is_none_at_the_start() {
    for text in ["Schon wieder du!", "Schon wieder?", "Schon gut."] {
        assert_eq!(word(text, "Schon"), ["de:word/schon/adverb"], "{text}");
    }
}

#[test]
fn a_word_far_rarer_than_its_twin_is_named_only_where_the_form_is_its_own() {
    let text = "Ich sehe den Tag.";
    assert_eq!(word(text, "Tag"), ["de:word/Tag/noun/der/Tage"]);
    let text = "Ich sehe die Tags.";
    assert_eq!(word(text, "Tags"), ["de:word/Tag/noun/der/Tags"]);
}

#[test]
fn a_twin_of_another_gender_that_hardly_anybody_says_adds_no_case() {
    let bus = "Bus/noun/der\tBus\tns ds as\t7253\nBus/noun/die\tBus\tns gs ds as\t";
    let forms = |weight: &str, text: &str| {
        let lines = [bus, weight].concat();
        let fixture = with_words(Fixture::load(), &[("form/bus", &lines)]);
        let found = read_with(&fixture, text);
        let word = at(&found, &[place(text, "Bus", 0)])[0];
        let hints = word.items.iter().flat_map(|item| item.hints.clone());
        hints.collect::<Vec<_>>()
    };
    assert_eq!(forms("0", "Der Bus nach Bern"), ["seen/Bus/noun/der/ns"]);
    assert_eq!(forms("0", "Die Bus nach Bern"), ["seen/Bus/noun/die/ns as"]);
    // A twin that people do say keeps its forms.
    let both = forms("264", "Der Bus nach Bern");
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(both[1].contains("ds"));
}

#[test]
fn bad_input_is_refused_cleanly() {
    let fixture = Fixture::load();
    let refused = |name: &str, input: Value| call(&fixture, name, input).unwrap_err();
    assert_eq!(
        refused("read", json!({"content": [{"ch": "sound", "v": "x"}]})),
        "German is read from text"
    );
    assert_eq!(
        refused(
            "read",
            json!({"content": [{"ch": "text", "v": "a ".repeat(3000)}]})
        ),
        "Too much text at once"
    );
    assert_eq!(
        refused(
            "links",
            json!({"of": "items", "items": ["de:word/Nichts/noun/das"], "seen": []})
        ),
        "No answer: NoEntry"
    );
    assert!(
        refused(
            "links",
            json!({"of": "items", "items": ["ja:form/x"], "seen": []})
        )
        .contains("German")
    );
    assert!(refused("teach", json!({})).contains("Not a call"));
    let empty = call(
        &fixture,
        "read",
        json!({"content": [{"ch": "text", "v": ""}]}),
    )
    .unwrap();
    assert_eq!(empty, json!({"found": [[]]}));
}

#[test]
fn prose_up_to_the_limit_passes_and_a_longer_text_is_refused() {
    let sentence = "Er sieht den alten Mann und geht nach Hause. ";
    let limit = crate::read::MAX_BYTES;
    let text = sentence.repeat(limit / sentence.len() + 1);
    let read = |text: &str| {
        let request = json!({"content": [{"ch": "text", "v": text}]});
        call(&Fixture::load(), "read", request)
    };
    assert!(read(&text[..limit]).is_ok());
    assert_eq!(read(&text[..=limit]).unwrap_err(), "Too much text at once");
}

/// A clause full of twins once went through itself for each of them.
#[test]
fn twins_cost_no_more_in_a_long_clause() {
    let fixture = Fixture::load();
    let work = |count: usize| {
        let source: &dyn Source = &fixture;
        let packs = Packs::open(source);
        let lexicon = crate::lexicon::Lexicon::new(source, &packs);
        let text = vec!["umgehen"; count].join(" ");
        let request = json!({"content": [{"ch": "text", "v": text}]});
        crate::read::read(&serde_json::from_value(request).unwrap(), &lexicon).unwrap();
        lexicon.worked()
    };
    let (short, long) = (work(100), work(200));
    assert!(long - short >= 100 * crate::lexicon::work::TWINS);
    assert!(long < 3 * short, "{short} and {long}");
}

/// Every participle after *ist* needs its entry, the most expensive step of all.
#[test]
fn a_text_that_needs_too_much_work_is_refused_before_the_host_ends_the_call() {
    let mut fixture = Fixture::load();
    let mut text = String::new();
    for n in 0..200 {
        let letters = |n: usize| char::from(b'a' + (n % 26) as u8);
        let name = format!("{}{}", letters(n / 26), letters(n));
        let id = format!("{name}en/verb");
        fixture.values.insert(
            format!("form/ge{name}t"),
            format!("{id}\tge{name}t\tpp\t9").into_bytes(),
        );
        let entry = json!({"lemma": format!("{name}en"), "class": "verb", "auxiliary": ["sein"]});
        fixture
            .values
            .insert(format!("entry/{id}"), entry.to_string().into_bytes());
        text.push_str(&format!("Er ist ge{name}t. "));
    }
    let read = |text: &str| {
        let request = json!({"content": [{"ch": "text", "v": text}]});
        call(&fixture, "read", request)
    };
    assert_eq!(read(&text).unwrap_err(), "Too much text at once");
    assert!(read(&text[..text.len() / 4]).is_ok());
}

#[test]
fn nonsense_stays_inside_the_lookup_budget() {
    let fixture = Fixture::load();
    let mut seed = 7u32;
    let letters: Vec<char> = "abcdefghijklmnopqrstuvwxyzäöüßÄÖÜE'-.".chars().collect();
    let mut text = String::new();
    while text.len() < 2048 - 40 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let length = 2 + (seed >> 16) % 12;
        for _ in 0..length {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            text.push(letters[(seed >> 16) as usize % letters.len()]);
        }
        text.push(' ');
    }
    let result = call(
        &fixture,
        "read",
        json!({"content": [{"ch": "text", "v": text}]}),
    );
    assert!(fixture.reads.get() <= MAX_LOOKUPS);
    match result {
        Ok(page) => assert!(page["found"][0].as_array().is_some()),
        Err(error) => assert_eq!(error, "Too much text at once"),
    }
}

/// Adds lines and entries of the real dictionary that the small one of the tests lacks.
fn with_words(mut fixture: Fixture, words: &[(&str, &str)]) -> Fixture {
    for (key, value) in words {
        fixture
            .values
            .insert((*key).into(), value.as_bytes().into());
    }
    fixture
}

const MORE_WORDS: [(&str, &str); 14] = [
    (
        "form/freue",
        "freuen/verb\tfreue\tpi1s pk1s pk3s imp-s\t100",
    ),
    ("form/mach", "machen/verb\tmach\timp-s pi1s\t3000"),
    ("form/aus", "aus/preposition\taus\t-\t3000"),
    ("joins/machen", "aus\tausmachen/verb/sep"),
    ("form/friseur", "Friseur/noun/der\tFriseur\tns ds as\t90"),
    (
        "form/schneidet",
        "schneiden/verb\tschneidet\tpi3s pi2p imp-p\t90",
    ),
    ("form/mir", "ich/pronoun\tmir\t1s-dat\t900"),
    ("form/haare", "Haar/noun/das\tHaare\tnp gp ap\t90"),
    ("form/lerne", "lernen/verb\tlerne\tpi1s pk1s pk3s imp-s\t90"),
    ("form/deutsch", "Deutsch/noun/das\tDeutsch\tns\t90"),
    ("form/kocht", "kochen/verb\tkocht\tpi3s pi2p imp-p\t90"),
    ("form/am", "am/contraction\tam\t-\t900"),
    ("form/liebsten", "lieb/adjective\tliebsten\tsup- sup-en\t90"),
    ("form/fisch", "Fisch/noun/der\tFisch\tns ds as\t90"),
];

#[test]
fn only_the_forms_that_the_sentence_allows_are_noted() {
    let fixture = with_words(Fixture::load(), &MORE_WORDS);
    for (text, piece, forms) in [
        ("Der Friseur schneidet mir die Haare.", "Friseur", "ns"),
        ("Der Friseur schneidet mir die Haare.", "schneidet", "pi3s"),
        ("Der Friseur schneidet mir die Haare.", "mir", "1s-dat"),
        ("Der Friseur schneidet mir die Haare.", "Haare", "ap"),
        ("Ich freue mich.", "freue", "pi1s"),
        ("Ich freue mich.", "mich", "1s-acc"),
        ("Ich sehe den Tisch.", "Tisch", "as"),
        // What nothing decides stays open.
        ("Der Friseur kocht am liebsten Fisch.", "Fisch", "ds as"),
        // The dictionary has only a nominative, and that cannot stand here.
        ("Ich lerne Deutsch.", "Deutsch", ""),
        ("Er sieht mit Deutsch.", "Deutsch", ""),
    ] {
        let found = read_with(&fixture, text);
        let word = at(&found, &[place(text, piece, 0)])[0];
        let hint = word.items[0].hints.iter().find(|h| h.starts_with("seen/"));
        let noted = hint.and_then(|hint| hint.rsplit('/').next());
        assert_eq!(noted.unwrap_or_default(), forms, "{piece} in {text}");
    }
    // Case and number go together, *ein* is no plural, and an infinitive at the end has no subject.
    let words = [
        (
            "form/kellner",
            "Kellner/noun/der\tKellner\tns ds as np gp ap\t90",
        ),
        (
            "form/ein",
            "ein/article\tein\tm-ns n-ns n-as\t900\nein/adverb\tein\t-\t90",
        ),
        (
            "form/brötchen",
            "Brötchen/noun/das\tBrötchen\tns ds as np gp dp ap\t90",
        ),
        ("form/nicht", "nicht/particle\tnicht\t-\t900"),
        (
            "form/rauchen",
            "rauchen/verb\trauchen\tinf pi1p pi3p pk1p pk3p\t90\nRauchen/noun/das\tRauchen\tns ds as\t90",
        ),
        (
            "form/verboten",
            "verbieten/verb/insep\tverboten\tpp ti1p ti3p\t90",
        ),
        ("form/eintritt", "Eintritt/noun/der\tEintritt\tns ds as\t90"),
        ("form/zwei", "zwei/numeral\tzwei\t-\t900"),
        ("form/uhr", "Uhr/noun/die\tUhr\tns gs ds as\t90"),
        ("form/erlaubt", "erlauben/verb/insep\terlaubt\tpp pi3s\t90"),
        ("form/ertönt", "ertönen/verb/insep\tertönt\tpp pi3s\t90"),
    ];
    let fixture = with_words(fixture, &words);
    for (text, piece, forms) in [
        ("Der Kellner sieht den Tisch.", "Kellner", "ns"),
        // After a noun it can be a genitive.
        ("Der Tisch der Kellner ist alt.", "Kellner", "ns gp"),
        ("Wir sehen ein Brötchen.", "Brötchen", "as"),
        ("Nicht rauchen!", "rauchen", "inf"),
        ("Kellner rauchen.", "rauchen", "pi3p"),
        ("Und dem Kellner zu rauchen.", "rauchen", "inf"),
        ("Rauchen verboten!", "Rauchen", "ns"),
        ("Rauchen verboten!", "verboten", "pp"),
        ("Eintritt verboten!", "verboten", "pp"),
        ("Rauchen erlaubt!", "erlaubt", "pp"),
        ("Rauchen ertönt.", "ertönt", "pi3s"),
        ("Kellner verboten.", "verboten", "ti3p"),
        ("Wir sehen zwei Brötchen.", "Brötchen", "dp ap"),
        ("Wir sehen um zwei Uhr den Tisch.", "Uhr", "as"),
    ] {
        let found = read_with(&fixture, text);
        let word = at(&found, &[place(text, piece, 0)])[0];
        let hint = word.items[0].hints.iter().find(|h| h.starts_with("seen/"));
        let noted = hint.and_then(|hint| hint.rsplit('/').next());
        assert_eq!(noted.unwrap_or_default(), forms, "{piece} in {text}");
    }
    let text = "Mach den Tisch aus.";
    let found = read_with(&fixture, text);
    let hints = found
        .iter()
        .flat_map(|one| &one.items)
        .flat_map(|i| &i.hints);
    let mut verb = hints.filter(|hint| hint.starts_with("seen/ausmachen/"));
    assert_eq!(verb.next().unwrap(), "seen/ausmachen/verb/sep/imp-s");
}

#[test]
fn right_before_the_finite_verb_an_infinitive_is_a_noun() {
    let words = [
        (
            "form/reden",
            "Rede/noun/die\tReden\tnp gp dp ap\t492\nreden/verb\treden\tinf pi1p pi3p\t389\nReden/noun/das\tReden\tns ds as\t123",
        ),
        (
            "form/packen",
            "packen/verb\tpacken\tinf pi1p pi3p\t203\nPacken/noun/der\tPacken\tns ds as\t4\nPacken/noun/das\tPacken\tns ds as\t3",
        ),
        (
            "form/wissen",
            "wissen/verb\twissen\tinf pi1p pi3p\t1556\nWissen/noun/das\tWissen\tns ds as\t364",
        ),
        (
            "form/fragen",
            "Frage/noun/die\tFragen\tnp gp dp ap\t46496\nfragen/verb\tfragen\tinf pi1p pi3p\t11643\nFragen/noun/das\tFragen\tns ds as\t9",
        ),
        (
            "form/ihr",
            "sie/pronoun/3s\tihr\t3fs-dat\t900\nihr/pronoun\tihr\t2p-nom\t900",
        ),
        (
            "form/laufen",
            "laufen/verb\tlaufen\tinf pi1p pi3p\t14680\nLaufen/noun/das\tLaufen\tns ds as\t5",
        ),
        ("form/hilft", "helfen/verb\thilft\tpi3s\t90"),
        ("form/sind", "sein/verb\tsind\tpi1p pi3p\t900"),
        ("form/kann", "können/verb\tkann\tpi1s pi3s\t900"),
        ("form/kaufen", "kaufen/verb\tkaufen\tinf pi1p pi3p\t90"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    let (noun, verb) = ("de:word/Wissen/noun/das", "de:word/wissen/verb");
    for (text, first) in [
        ("Reden hilft.", "de:word/Reden/noun/das"),
        ("Reden sind gut.", "de:word/Rede/noun/die"),
        ("Laufen hilft.", "de:word/Laufen/noun/das"),
        ("Laufen wir?", "de:word/laufen/verb"),
        ("Packen hilft.", "de:word/Packen/noun/das"),
        ("Fragen hilft er.", "de:word/Frage/noun/die"),
        ("Fragen hilft ihr.", "de:word/Fragen/noun/das"),
        ("Wissen kann er kaufen.", noun),
        ("Wissen kann er das.", verb),
        ("Wissen wir das?", verb),
        ("Reden wir!", "de:word/reden/verb"),
    ] {
        let found = read_with(&fixture, text);
        let piece = text.split(' ').next().unwrap();
        assert_eq!(
            words_at(&found, &[place(text, piece, 0)])[0],
            first,
            "{text}"
        );
    }
}

#[test]
fn a_word_with_a_meaning_of_its_own_is_not_named_by_the_one_it_came_from() {
    let words = [
        (
            "form/bitte",
            "Bitte/noun/die\tBitte\tns gs ds as\t236962\nbitte/particle\tbitte\t-\t7687\nbitten/verb\tbitte\timp-s pi1s\t4984",
        ),
        ("form/ist", "sein/verb\tist\tpi3s\t900"),
        ("form/war", "sein/verb\twar\tti3s\t900"),
        ("form/nimm", "nehmen/verb\tnimm\timp-s\t900"),
        (
            "form/später",
            "spät/adjective\tspäter\tcmp- pos-er\t44296\nspäter/adverb\tspäter\t-\t12",
        ),
        (
            "form/lauter",
            "laut/adjective\tlauter\tcmp- pos-er\t5050\nlauter/adverb\tlauter\t-\t210",
        ),
        (
            "form/lieber",
            "lieb/adjective\tlieber\tcmp- pos-er\t25266\nlieber/adverb\tlieber\t-\t23834",
        ),
        ("form/ein", "ein/article\tein\tm-ns n-ns n-as\t900"),
        ("form/liebsten", "lieb/adjective\tliebsten\tsup- sup-en\t90"),
        ("form/am", "am/contraction\tam\t-\t900"),
        ("form/gern", "gern/adverb\tgern\t-\t900"),
        (
            "form/parken",
            "Park/noun/der\tParken\tdp\t900\nparken/verb\tparken\tinf pi1p pi3p\t90\nParken/noun/das\tParken\tns ds as\t9",
        ),
        (
            "form/betreten",
            "betreten/verb/insep\tbetreten\tinf pp pi1p pi3p\t1443\nBetreten/noun/das\tBetreten\tns ds as\t1334",
        ),
        (
            "form/verboten",
            "verbieten/verb/insep\tverboten\tpp ti1p ti3p\t900",
        ),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (text, piece, first) in [
        ("Bitte nimm den Tisch!", "Bitte", "bitte/particle"),
        ("Bitte!", "Bitte", "bitte/particle"),
        ("Er kommt, bitte!", "bitte", "bitte/particle"),
        ("Die Bitte ist alt.", "Bitte", "Bitte/noun/die"),
        ("Bitte ist ein Wort.", "Bitte", "Bitte/noun/die"),
        ("Er kommt später.", "später", "später/adverb"),
        ("Später war er alt.", "Später", "später/adverb"),
        ("Ein später Baum.", "später", "spät/adjective"),
        ("Er kommt lauter.", "lauter", "laut/adjective"),
        ("Der Tisch ist mir lieber.", "lieber", "lieber/adverb"),
        ("Lieber Blorbax!", "Lieber", "lieb/adjective"),
        ("Er kommt am liebsten.", "liebsten", "gern/adverb"),
        ("Betreten verboten!", "Betreten", "Betreten/noun/das"),
        ("Parken verboten!", "Parken", "Parken/noun/das"),
        ("Betreten wir das Haus?", "Betreten", "betreten/verb/insep"),
    ] {
        let found = read_with(&fixture, text);
        let named = words_at(&found, &[place(text, piece, 0)]);
        assert_eq!(named[0], format!("de:word/{first}"), "{text}");
    }
}

#[test]
fn kein_and_mehr_say_that_they_belong_together() {
    let words = [
        (
            "form/keinen",
            "kein/determiner\tkeinen\tm-as\t900\nkein/pronoun\tkeinen\tm-as\t90",
        ),
        ("form/mehr", "mehr/adverb\tmehr\t-\t900"),
        ("form/nicht", "nicht/particle\tnicht\t-\t900"),
        ("form/als", "als/conjunction\tals\t-\t900"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (text, said) in [
        ("Ich sehe keinen Baum mehr.", "kein … mehr"),
        ("Er kommt nicht mehr.", "nicht … mehr"),
        ("Er sieht nicht mehr als den Baum.", ""),
        ("Ich sehe mehr.", ""),
    ] {
        let found = read_with(&fixture, text);
        let mehr = at(&found, &[place(text, "mehr", 0)])[0];
        let mut hints = mehr.items[0].hints.iter();
        let own = hints.find_map(|hint| hint.strip_prefix("said/mehr/adverb/"));
        assert_eq!(own.unwrap_or_default(), said, "{text}");
    }
}

/// The parts of a word that no dictionary has.
fn division(fixture: &Fixture, word: &str) -> Vec<String> {
    let found = read_with(fixture, word);
    let whole = found.iter().find(|one| one.items.is_empty()).unwrap();
    let parts = whole.of.iter().map(|&at| names(&found[at as usize])[0]);
    parts.map(String::from).collect()
}

#[test]
fn the_compounds_of_the_dictionary_say_what_a_first_part_is() {
    let words = [
        (
            "form/straf",
            "strafen/verb\tstraf\timp-s pi1s\t22\nStrafe/noun/die\tStraf\tfirst\t40",
        ),
        ("form/rabatt", "Rabatt/noun/der\tRabatt\tns ds as\t90"),
        (
            "form/kon",
            "Kon/noun/der\tKon\tns\t44\nKon/noun/der\tKon\tfirst\t2",
        ),
        ("form/troll", "Troll/noun/der\tTroll\tns ds as\t264"),
        ("form/recht", "Recht/noun/das\tRecht\tns ds as\t9000"),
        (
            "form/verspätung",
            "Verspätung/noun/die\tVerspätung\tns gs ds as\t90\nVerspätung/noun/die\tVerspätung\tfirst\t2",
        ),
        (
            "form/bus",
            "Bus/noun/der\tBus\tns ds as\t900\nBus/noun/der\tBus\tfirst\t30",
        ),
        ("form/ausrede", "Ausrede/noun/die\tAusrede\tns gs ds as\t90"),
        (
            "form/lese",
            "Lese/noun/die\tLese\tns\t9\nlesen/verb\tLese\tfirst\t15",
        ),
        (
            "form/brillenetui",
            "Brillenetui/noun/das\tBrillenetui\tns ds as\t0",
        ),
        (
            "form/brille",
            "Brille/noun/die\tBrille\tns gs ds as\t90\nBrille/noun/die\tBrille\tfirst\t9",
        ),
        ("form/etui", "Etui/noun/das\tEtui\tns ds as\t9"),
        ("form/begleit", "begleiten/verb/insep\tbegleit\tfirst\t9"),
        (
            "form/ende",
            "Ende/noun/das\tEnde\tns ds as\t900\nenden/verb\tende\tpi1s imp-s\t9",
        ),
        (
            "form/hoch",
            "hoch/adjective\thoch\tpos-\t900\nhoch/adjective\thoch\tfirst\t90",
        ),
        ("form/setzen", "setzen/verb\tsetzen\tinf pi1p pi3p\t900"),
        ("form/burg", "Burg/noun/die\tBurg\tns gs ds as\t90"),
        ("form/ham", "haben/verb\tham\tpi1p pi3p\t90"),
        ("form/entgegen", "entgegen/preposition\tentgegen\t-\t90"),
        ("form/hob", "heben/verb\thob\tti1s ti3s\t900"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (word, parts) in [
        ("Strafrabatt", vec!["Strafe/noun/die", "Rabatt/noun/der"]),
        (
            "Busverspätungsausrede",
            vec!["Bus/noun/der", "Verspätung/noun/die", "Ausrede/noun/die"],
        ),
        (
            "Lesebrillenetui",
            vec!["lesen/verb", "Brillenetui/noun/das"],
        ),
        ("Kontrollrecht", vec![]),
        ("Hamburg", vec![]),
        ("entgegenhob", vec!["entgegen/preposition", "heben/verb"]),
        ("begleitende", vec![]),
        ("begleitden", vec![]),
        ("hochsetzen", vec!["hoch/adjective", "setzen/verb"]),
        ("Sprachrabatt", vec![]),
    ] {
        let parts: Vec<String> = parts.iter().map(|id| format!("de:word/{id}")).collect();
        assert_eq!(division(&fixture, word), parts, "{word}");
    }
}

#[test]
fn a_relative_clause_after_its_noun_shows_that_somebody_really_has_it() {
    let pattern = r#"[{"name":"einen Baum haben","words":[{"id":"ein/article","lemma":"ein","text":"einen"},{"id":"Baum/noun/der","lemma":"Baum","text":"Baum"},{"id":"haben/verb","lemma":"haben","text":"haben"}]}]"#;
    let words = [
        ("expression/baum", pattern),
        ("form/einen", "ein/article\teinen\tm-as\t900"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (text, there) in [
        ("Er hat einen Baum.", true),
        ("Er hat einen Baum, der alt ist.", false),
    ] {
        let found = read_with(&fixture, text);
        let mut named = rules(&found).into_iter();
        let named = named.any(|(name, _)| name == "de:expression/einen Baum haben");
        assert_eq!(named, there, "{text}");
    }
}

/// Each row is a word in a sentence, what it is, and which of its forms the sentence allows.
#[test]
fn what_a_student_stumbled_over_stays_repaired() {
    let words = [
        ("form/wo", "wo/adverb\two\t-\t900"),
        (
            "form/umsteigen",
            "umsteigen/verb/sep\tumsteigen\tinf pi1p+ pi3p+\t90",
        ),
        ("form/mia", "Mia/name/person\tMia\tfirst starts mostly\t9"),
        ("form/hatte", "haben/verb\thatte\tti1s ti3s\t900"),
        ("form/gefällt", "gefallen/verb/insep\tgefällt\tpi3s\t90"),
        (
            "entry/gefallen/verb/insep",
            r#"{"lemma":"gefallen","class":"verb","asks":[{"case":"dat"}]}"#,
        ),
        ("form/tram", "Tram/noun/die\tTram\tns gs ds as\t9"),
        ("form/bilder", "Bild/noun/das\tBilder\tnp gp ap\t90"),
        (
            "form/beiden",
            "beide/determiner\tbeiden\tp-dp p-ap p-np\t90",
        ),
        ("form/äpfel", "Apfel/noun/der\tÄpfel\tnp gp ap\t90"),
        (
            "form/schöne",
            "schön/adjective\tschöne\tpos-e\t900\nschönen/verb\tschöne\timp-s pi1s\t20",
        ),
        ("form/ferien", "Ferien/noun/pl\tFerien\tnp gp dp ap\t90"),
        ("form/fertig", "fertig/adjective\tfertig\tpos-\t90"),
        (
            "form/franken",
            "Franke/noun/der\tFranken\tgs ds as np gp dp ap\t300\nFranken/noun/der\tFranken\tns ds as np gp dp ap\t4",
        ),
        ("form/fünf", "fünf/numeral\tfünf\t-\t90"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (text, piece, word, forms) in [
        (
            "Wo muss ich umsteigen?",
            "umsteigen",
            "umsteigen/verb/sep",
            "inf",
        ),
        (
            "Wo muss Mia umsteigen?",
            "umsteigen",
            "umsteigen/verb/sep",
            "inf",
        ),
        (
            "Er sieht, wo wir umsteigen.",
            "umsteigen",
            "umsteigen/verb/sep",
            "pi1p+",
        ),
        ("Mia hatte Angst.", "Angst", "Angst/noun/die", "ds as"),
        ("Dann hatte Mia Angst.", "Angst", "Angst/noun/die", "ds as"),
        (
            "Die Zeitung sieht Mia.",
            "Zeitung",
            "Zeitung/noun/die",
            "ns as",
        ),
        (
            "Mia gefällt die Zeitung.",
            "Zeitung",
            "Zeitung/noun/die",
            "ns as",
        ),
        ("Mia sieht der Lehrer.", "Lehrer", "Lehrer/noun/der", "ns"),
        ("Das Tram hält.", "Das", "der/article", ""),
        (
            "Die beiden Bilder sind alt.",
            "Die",
            "der/article",
            "p-np p-ap",
        ),
        ("Sind das Äpfel?", "das", "der/pronoun", "n-ns n-as"),
        ("Schöne Ferien!", "Schöne", "schön/adjective", "pos-e"),
        ("Ich bin gleich da.", "gleich", "gleich/adverb", "-"),
        ("Das ist gleich.", "gleich", "gleich/adjective", "pos-"),
        (
            "Das hat fünf Franken.",
            "Franken",
            "Franken/noun/der",
            "dp ap",
        ),
        ("Die Franken sind da.", "Franken", "Franke/noun/der", "np"),
        ("Es ist 16.45 Uhr.", "Uhr", "Uhr/noun/die", "16:45"),
        ("Es geht zu fahren.", "zu", "zu/particle", "zu-infinitive"),
        ("Es ist zu tief.", "zu", "zu/particle", ""),
    ] {
        let found = read_with(&fixture, text);
        let first = &at(&found, &[place(text, piece, 0)])[0].items[0];
        assert_eq!(first.item.as_str(), format!("de:word/{word}"), "{text}");
        let noted = first.hints.first();
        let noted = noted.and_then(|hint| hint.rsplit('/').next());
        assert_eq!(noted.unwrap_or_default(), forms, "{piece} in {text}");
    }
    let expressions = |text| {
        let found = read_with(&fixture, text);
        let named = rules(&found).into_iter().map(|(name, _)| name.to_owned());
        named.collect::<Vec<_>>()
    };
    let warten = "de:expression/auf jemanden warten".to_owned();
    assert!(expressions("Er kann auf dich warten.").contains(&warten));
    assert!(!expressions("Er kann sich auf dich warten.").contains(&warten));
    // Where only the content tells, both are named.
    let text = "Ich bin gleich fertig.";
    let both = ["de:word/gleich/adverb", "de:word/gleich/adjective"];
    let found = read_with(&fixture, text);
    assert_eq!(words_at(&found, &[place(text, "gleich", 0)]), both);
}
