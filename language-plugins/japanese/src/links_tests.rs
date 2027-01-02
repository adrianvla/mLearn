use super::super::meanings::fixture;
use super::*;
use mlearn_core::package::{Description, LinksPage};
use mlearn_language_sdk::serde_json::json;

fn description() -> Description {
    Description {
        language: "ja".into(),
        label: "Japanese".into(),
        attribution: ATTRIBUTION.into(),
        writing: Some(shared::writing(WRITING).unwrap()),
        channels: channels(),
        kinds: kinds().unwrap(),
        abilities: abilities().unwrap().to_vec(),
        situations: situations(),
        bridges: Vec::new(),
        level_scales: None,
        text_coloring: None,
        catalog: None,
    }
}

fn lookup(key: &str) -> Result<Option<Rc<Value>>, String> {
    let variant = |written: &str, reading: &str| json!({"written": written, "reading": reading});
    Ok(match key {
        "entry/1198180" => Some(json!({
            "targetId": "jmdict:1198180", "headword": "会う", "rare": ["遇う"],
            "variants": [variant("あう", "あう"), variant("会う", "あう"), variant("逢う", "あう"),
                variant("遇う", "あう"), variant("遭う", "あう")],
            "senses": [
                {"name": "meet", "pos": ["Godan verb with 'u' ending"], "forms": [], "readings": [], "glosses": ["to meet", "to see"]},
                {"name": "acci", "pos": ["Godan verb with 'u' ending"], "forms": [], "readings": [], "glosses": ["to have an accident"],
                 "only": "遭う", "kana": true, "usage": ["honorific or respectful (sonkeigo) language"], "notes": ["esp. 遭う when in kanji"]}]
        })),
        "entry/1012980" => Some(json!({
            "targetId": "jmdict:1012980", "headword": "遣る", "rare": ["遣る"],
            "variants": [variant("やる", "やる"), variant("遣る", "やる")],
            "senses": [{"name": "only", "pos": ["Godan verb"], "glosses": ["to do"], "kana": true}]
        })),
        "entry/2089370" => Some(json!({
            "targetId": "jmdict:2089370", "headword": "そっち退け", "rare": ["そっち退け"],
            "variants": [variant("そっち退け", "そっちのけ"), variant("其方", "そちのけ")],
            "senses": [{"name": "only", "pos": ["noun"], "glosses": ["laying aside"]}]
        })),
        "linguistic/6:会うあう" => Some(json!({"accent": [{"drop": 1, "pos": []}], "jlpt": [5]})),
        "character/6a4b" => Some(json!({"literal": "橋", "codepoint": "6a4b", "nameReadings": [],
            "groups": [{"name": "only", "readings": [{"text": "はし", "attributes": {"r_type": "ja_kun"}}],
                "meanings": [{"text": "bridge", "attributes": {}}]}]})),
        _ => None,
    }
    .map(Rc::new))
}

fn met(seen: &[&str]) -> Item {
    let seen: Vec<_> = seen.iter().map(|form| form_dot(form).unwrap()).collect();
    let item = inspect(&Dot::parse("jmdict:1198180").unwrap(), &seen, &[], &lookup, &fixture::english(lookup)).unwrap();
    let page = LinksPage {
        items: vec![item],
        bridges: vec![],
        next: None,
        total: None,
    };
    description().check().unwrap();
    page.check(&description(), false).unwrap();
    page.items.into_iter().next().unwrap()
}

/// Kind and shown ends, such as `written 会う = to meet; to see`.
fn said(item: &Item) -> Vec<String> {
    let mut out: Vec<_> = item
        .links
        .iter()
        .map(|link| {
            let end = |names: [&str; 2]| {
                let mut ends = names
                    .iter()
                    .filter_map(|name| link.ends.get(&end(name).unwrap()));
                ends.next().unwrap().shown[0].v.clone()
            };
            let from = if link.kind == "melody" || link.kind == "heard" {
                ["sound", "sound"]
            } else {
                ["form", "form"]
            };
            let to = if link.kind == "reading" {
                ["sound", "sound"]
            } else {
                ["tune", "sense"]
            };
            format!("{} {} = {}", link.kind, end(from), end(to))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn three_spellings_of_one_word_have_their_own_links() {
    let item = met(&[]);
    assert_eq!(
        said(&item),
        [
            "heard あう = to have an accident",
            "heard あう = to meet; to see",
            "melody あう = あꜜう",
            "reading 会う = あう",
            "reading 逢う = あう",
            "reading 遭う = あう",
            "written あう = to have an accident",
            "written あう = to meet; to see",
            "written 会う = to meet; to see",
            "written 逢う = to meet; to see",
            "written 遭う = to have an accident",
            "written 遭う = to meet; to see",
        ]
    );
    assert!(
        item.more,
        "the rare spelling was left out, and the item says so"
    );
}

fn main_form(item: &Item, ability: &str) -> String {
    let main = &item.main[&format!("{PACKAGE}:{ability}")];
    let link = item
        .links
        .iter()
        .find(|link| link.link == main.link)
        .unwrap();
    link.ends[&end("form").unwrap()].shown[0].v.clone()
}

#[test]
fn the_spelling_that_was_just_read_stands_for_the_word() {
    assert_eq!(main_form(&met(&[]), "reading"), "会う");
    for ability in ["meaning", "reading", "spelling"] {
        assert_eq!(main_form(&met(&["遭う"]), ability), "遭う");
    }
    let rare = met(&["遇う"]);
    assert_eq!(main_form(&rare, "reading"), "遇う");
}

#[test]
fn a_meaning_is_called_by_its_name_whatever_its_words_are() {
    let target = Dot::parse("jmdict:1198180").unwrap();
    let senses = |change_to: fn(&mut Value)| {
        let changed = move |key: &str| {
            let mut value = lookup(key)?.map(|value| value.as_ref().clone());
            if let Some(value) = value.as_mut().filter(|_| key == "entry/1198180") {
                change_to(value);
            }
            Ok(value.map(Rc::new))
        };
        let item = inspect(&target, &[], &[], &changed, &fixture::english(changed)).unwrap();
        let links: Vec<_> = item
            .links
            .iter()
            .map(|link| link.link.to_string())
            .collect();
        (
            item.senses
                .into_iter()
                .map(|one| one.dot.to_string())
                .collect::<Vec<_>>(),
            links,
        )
    };
    let before = senses(|_| ());
    assert_eq!(before.0, [
            "ja:sense/1198180/org.example.ja-en~meet",
            "ja:sense/1198180/org.example.ja-en~acci"
        ]);
    let corrected = senses(|entry| {
        entry["senses"][0]["glosses"] = json!(["to meet", "to see", "to encounter"])
    });
    assert_eq!(corrected, before);
}

#[test]
fn a_character_is_not_the_word_written_with_it() {
    let item = inspect(&Dot::parse("kanjidic:6a4b").unwrap(), &[], &[], &lookup, &fixture::english(lookup)).unwrap();
    assert_eq!(said(&item), ["reading 橋 = はし", "written 橋 = bridge"]);
    let word = mlearn_language_sdk::links::name("ja", &["reading", "橋", "はし"]);
    assert!(item.links.iter().all(|link| link.link.as_str() != word));
}

#[test]
fn a_word_is_not_called_by_its_rare_spelling() {
    let item = inspect(&Dot::parse("jmdict:1012980").unwrap(), &[], &[], &lookup, &fixture::english(lookup)).unwrap();
    assert_eq!(item.shown.len(), 1, "the title already says how it sounds");
    assert_eq!(item.shown[0].v, "やる");
    let said: Vec<_> = met(&[])
        .shown
        .into_iter()
        .map(|shown| (shown.ch, shown.v))
        .collect();
    assert_eq!(
        said,
        [
            ("text".into(), "会う".into()),
            ("sound".into(), "あう".into())
        ]
    );
}

#[test]
fn a_usual_title_has_its_own_reading_and_not_that_of_a_rare_spelling() {
    let item = Dot::parse("jmdict:2089370").unwrap();
    let item = inspect(&item, &[], &[], &lookup, &fixture::english(lookup)).unwrap();
    assert_eq!(item.shown[0].v, "其方");
    let presentation = item.presentation.unwrap();
    let readings: Vec<_> = presentation
        .readings
        .iter()
        .map(|reading| (reading.end as usize, reading.text.as_str()))
        .collect();
    assert_eq!(readings, [("其方".len(), "そちのけ")]);
}

#[test]
fn without_a_dictionary_a_word_keeps_its_readings_its_pitch_and_its_level() {
    let target = Dot::parse("jmdict:1198180").unwrap();
    let with = inspect(&target, &[], &[], &lookup, &fixture::english(lookup)).unwrap();
    let without = inspect(&target, &[], &[], &lookup, &fixture::none()).unwrap();
    let own = |item: &Item| {
        let links = item.links.iter();
        let links = links.filter(|link| ["reading", "melody"].contains(&link.kind.as_str()));
        links.cloned().collect::<Vec<_>>()
    };
    assert!(own(&without).iter().any(|link| link.kind == "melody"));
    assert!(own(&without).iter().any(|link| link.kind == "reading"));
    assert_eq!(own(&without), own(&with));
    assert_eq!(without.links.len(), own(&without).len());
    assert_eq!((&without.shown, &without.label), (&with.shown, &with.label));
    assert_eq!(without.presentation, with.presentation);
    let level = |item: &Item| item.listed.as_ref().unwrap().levels.clone();
    assert!(!level(&without).is_empty());
    assert_eq!(level(&without), level(&with));
    assert!(without.senses.is_empty());
    assert_eq!(without.facts[0].values, ["No dictionary is chosen"]);
    let page = LinksPage {
        items: vec![without],
        bridges: vec![],
        next: None,
        total: None,
    };
    page.check(&description(), false).unwrap();
}

#[test]
fn a_meaning_that_is_matched_has_its_spelling_and_one_that_is_not_has_all() {
    let text = |text: &str| json!([{"text": text}]);
    let french = fixture::french(
        "jmdict:1198180",
        json!([
            {"name": "rencontrer", "texts": text("rencontrer"), "labels": ["colloquial"], "source": "made-up"},
            {"name": "subir", "anchor": "acci", "texts": text("avoir un accident"), "source": "made-up"},
        ]),
    );
    let target = Dot::parse("jmdict:1198180").unwrap();
    let item = inspect(&target, &[], &[], &lookup, &french).unwrap();
    let written: Vec<_> = said(&item).into_iter().filter(|line| line.starts_with("written")).collect();
    assert_eq!(
        written,
        [
            "written あう = avoir un accident",
            "written あう = rencontrer",
            "written 会う = rencontrer",
            "written 逢う = rencontrer",
            "written 遭う = avoir un accident",
            "written 遭う = rencontrer",
        ]
    );
    let name = "ja:written/1198180/遭う/org.example.ja-fr~subir";
    let accident = item.links.iter().find(|link| link.link.as_str() == name).unwrap();
    assert_eq!(accident.same_as[0].as_str(), "ja:written/1198180/遭う/~acci");
    assert!(item.senses.iter().all(|sense| sense.language == "fr"));
    assert!(item.attribution.starts_with("Meanings: Made up, CC0-1.0."));
    // What is said about the word is in the language of the dictionary too.
    assert_eq!(item.label, "godan");
    assert_eq!(item.senses[0].labels, ["godan", "familier"]);
    assert_eq!(item.senses[1].notes, ["langage respectueux"]);
    assert_eq!(item.links.iter().find_map(|link| link.group.as_deref()), Some("godan"));
}

#[test]
fn the_readme_lists_every_text_that_a_pack_can_bring() {
    use super::super::{meanings::{part_key, TEXTS}, parts::PARTS};
    let readme = include_str!("../README.md");
    let parts = PARTS.iter().map(|(_, label, _)| (part_key(label), *label));
    let texts = TEXTS.iter().map(|(name, english)| ((*name).to_owned(), *english));
    for (name, english) in parts.chain(texts) {
        assert!(readme.contains(&format!("| `{name}` | {english} |")), "{name}");
    }
}
