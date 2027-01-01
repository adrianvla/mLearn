//! Notes of other people, and lists, against the invented dictionary.
use super::*;
use mlearn_core::package::{
    MatchPage, MatchRequest, NoteMatch, SamplePage, SampleRequest, TypedPage,
};

fn matched(fixture: &Fixture, notes: Value) -> Vec<NoteMatch> {
    let input = json!({ "notes": notes });
    let request: MatchRequest = serde_json::from_value(input.clone()).unwrap();
    let page: MatchPage = serde_json::from_value(call(fixture, "match", input).unwrap()).unwrap();
    page.check(&request).unwrap();
    page.notes
}

fn note(form: &str, sound: &str, meaning: &str, text: &str) -> Value {
    json!({"form": form, "sound": sound, "meaning": meaning, "text": text})
}

/// The item, and whether its sound and its meaning fit.
fn told(form: &str, sound: &str, meaning: &str) -> (Option<String>, Option<bool>, Option<bool>) {
    let found = matched(&Fixture::load(), json!([note(form, sound, meaning, "")])).remove(0);
    let item = found.item.map(|item| item.to_string());
    (item, found.sound, found.meaning)
}

#[test]
fn a_card_finds_its_word_however_it_writes_the_article() {
    let tisch = |fits| (Some("de:word/Tisch/noun/der".to_owned()), None, fits);
    for form in [
        "Tisch",
        "der Tisch",
        "Tisch, der",
        "der Tisch, -e",
        " Tisch (m) ",
    ] {
        assert_eq!(told(form, "", "table"), tisch(Some(true)), "{form}");
    }
    assert_eq!(told("der Tisch", "", ""), tisch(None));
    assert_eq!(told("der Tisch", "", "桌子"), tisch(None));
    assert_eq!(told("der Tisch", "", "a chair"), tisch(Some(false)));
    assert_eq!(told("Quarkzz", "", "table"), (None, None, None));
}

#[test]
fn two_words_of_one_spelling_are_told_apart_by_article_meaning_or_not_at_all() {
    let see = |gender: &str| Some(format!("de:word/See/noun/{gender}"));
    assert_eq!(told("der See", "", "").0, see("der"));
    assert_eq!(told("die See", "", "").0, see("die"));
    assert_eq!(told("See", "", "the lake").0, see("der"));
    assert_eq!(told("See", "", "").0, None);
    let bank = |plural: &str| Some(format!("de:word/Bank/noun/die/{plural}"));
    assert_eq!(told("die Bank", "", "a bench").0, bank("Bänke"));
    assert_eq!(told("die Bank", "", "bank").0, bank("Banken"));
    assert_eq!(told("die Bank", "", "Schluss").0, None);
}

#[test]
fn a_card_in_french_is_compared_with_the_french_dictionary() {
    let fixture = Fixture::with([Some("fr"), None, None]);
    let found = matched(
        &fixture,
        json!([note("der Tisch", "[tɪʃ]", "une table", "")]),
    );
    assert_eq!((found[0].sound, found[0].meaning), (Some(true), Some(true)));
    assert_eq!(found[0].senses.len(), 1);
}

#[test]
fn a_sentence_holds_a_word_in_any_form_and_a_verb_in_two_pieces() {
    let held = |form: &str, text: &str| {
        matched(&Fixture::load(), json!([note(form, "", "", text)]))[0].held
    };
    assert_eq!(held("der Tisch", "Die Tische sind neu."), Some(true));
    assert_eq!(held("umfahren", "Er fährt den Baum um."), Some(true));
    assert_eq!(held("der Tisch", "Der Baum ist neu."), Some(false));
    assert_eq!(held("der Tisch", "der Tisch"), Some(false));
    assert_eq!(held("der Tisch", ""), None);
}

#[test]
fn a_field_of_german_words_is_told_from_sounds_sentences_and_other_languages() {
    let sampled = |values: &[&str]| -> [u32; 4] {
        let input = json!({ "values": values });
        let request: SampleRequest = serde_json::from_value(input.clone()).unwrap();
        let answer = call(&Fixture::load(), "sample", input).unwrap();
        let page: SamplePage = serde_json::from_value(answer).unwrap();
        page.check(&request).unwrap();
        [page.words, page.sounds, page.texts, page.own]
    };
    assert_eq!(
        sampled(&["der Tisch", "See", "die Zeitung, -en"]),
        [3, 0, 0, 2]
    );
    assert_eq!(sampled(&["[tɪʃ]", "/zeː/"]), [0, 2, 0, 0]);
    assert_eq!(
        sampled(&["Ich sehe den Tisch.", "Er hat den Baum umfahren."]),
        [0, 0, 2, 2]
    );
    assert_eq!(
        sampled(&["the table", "la table est grande", "机", ""]),
        [0, 0, 0, 0]
    );
}

#[test]
fn a_list_of_german_words_has_a_place_for_every_one_of_them() {
    let language = language();
    language.check().unwrap();
    let catalog = language.catalog.as_ref().unwrap();
    catalog.validate("org.mlearn.german").unwrap();
    // What a list can ask is what the package can ask, without a list of its own.
    let asked = catalog.capabilities.iter().map(|one| (&one.id, &one.label));
    let abilities = language.abilities.iter().map(|one| (&one.id, &one.label));
    assert!(asked.eq(abilities));
    let page = links(
        &Fixture::load(),
        json!({"of": "page", "after": null, "limit": 16}),
    );
    for item in &page.items {
        let listed = item.listed.as_ref().unwrap();
        assert!(catalog.kinds.iter().any(|kind| kind.id == listed.kind));
        assert!(
            listed
                .scopes
                .iter()
                .all(|id| catalog.scopes.iter().any(|scope| scope.id == *id))
        );
        assert!(
            item.main
                .keys()
                .all(|id| catalog.capabilities.iter().any(|one| one.id == *id))
        );
    }
}

#[test]
fn a_typed_text_is_every_word_it_is_a_form_of_or_a_few_close_ones() {
    let fixture = Fixture::load();
    let typed = |text: &str| -> (Vec<String>, Vec<String>) {
        let page = call(&fixture, "typed", json!({"text": text})).unwrap();
        let page: TypedPage = serde_json::from_value(page).unwrap();
        page.check().unwrap();
        let exact = page.exact.iter().map(|found| found.item.to_string());
        (exact.collect(), page.close.iter().map(ToString::to_string).collect())
    };
    let one = |item: &str| vec![item.to_owned()];
    assert_eq!(typed("sprach"), (one("de:word/sprechen/verb"), vec![]));
    let see = vec!["de:word/See/noun/der".to_owned(), "de:word/See/noun/die".to_owned()];
    assert_eq!(typed("See"), (see.clone(), vec![]));
    assert_eq!(typed("die See"), (see[1..].to_vec(), vec![]));
    // A capital alone is no slip, and a word that is hardly ever met is no doubt.
    assert_eq!(typed("see").0, see);
    assert_eq!(typed("lauf"), (one("de:word/Lauf/noun/der"), vec![]));
    // Another spelling is close, also in the first letter, and never a match.
    for respelled in ["Strasse", "strasse"] {
        assert_eq!(typed(respelled), (vec![], one("de:word/Straße/noun/die")));
    }
    for respelled in ["uebersetzen", "ubersetzen", "Ubersetzen"] {
        let (exact, close) = typed(respelled);
        assert_eq!((exact.len(), close.len()), (0, 2), "{respelled}: {close:?}");
        assert!(close.iter().all(|item| item.starts_with("de:word/übersetzen/")));
    }
    assert_eq!(typed("Abrechnnug"), (vec![], one("de:word/Abrechnung/noun/die")));
    assert_eq!(typed("Regenschirm"), (vec![], vec![]));
}
