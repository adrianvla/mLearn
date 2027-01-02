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
                 "kana": true, "notes": ["esp. 遭う when in kanji"]}]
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
    let item = inspect(&Dot::parse("jmdict:1198180").unwrap(), &seen, &[], &lookup).unwrap();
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
        let changed = |key: &str| {
            let mut value = lookup(key)?.map(|value| value.as_ref().clone());
            if let Some(value) = value.as_mut().filter(|_| key == "entry/1198180") {
                change_to(value);
            }
            Ok(value.map(Rc::new))
        };
        let item = inspect(&target, &[], &[], &changed).unwrap();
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
    assert_eq!(before.0, ["ja:sense/1198180/meet", "ja:sense/1198180/acci"]);
    let corrected = senses(|entry| {
        entry["senses"][0]["glosses"] = json!(["to meet", "to see", "to encounter"])
    });
    assert_eq!(corrected, before);
}

#[test]
fn a_character_is_not_the_word_written_with_it() {
    let item = inspect(&Dot::parse("kanjidic:6a4b").unwrap(), &[], &[], &lookup).unwrap();
    assert_eq!(said(&item), ["reading 橋 = はし", "written 橋 = bridge"]);
    let word = mlearn_language_sdk::links::name("ja", &["reading", "橋", "はし"]);
    assert!(item.links.iter().all(|link| link.link.as_str() != word));
}

#[test]
fn a_word_is_not_called_by_its_rare_spelling() {
    let item = inspect(&Dot::parse("jmdict:1012980").unwrap(), &[], &[], &lookup).unwrap();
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
    let item = inspect(&item, &[], &[], &lookup).unwrap();
    assert_eq!(item.shown[0].v, "其方");
    let presentation = item.presentation.unwrap();
    let readings: Vec<_> = presentation
        .readings
        .iter()
        .map(|reading| (reading.end as usize, reading.text.as_str()))
        .collect();
    assert_eq!(readings, [("其方".len(), "そちのけ")]);
}
