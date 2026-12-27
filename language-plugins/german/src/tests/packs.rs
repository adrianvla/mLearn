//! What dictionary packs change, and what they never do.
use super::*;
use mlearn_core::package::{Item, ItemLink};
use std::collections::BTreeSet;

const TISCH: &str = "de:word/Tisch/noun/der";
const COURT: &str = "de:word/Gericht/noun/das/~z7ewum";
const NONE: [Option<&str>; 3] = [None, None, None];
const FRENCH: [Option<&str>; 3] = [Some("fr"), None, None];
const BOTH: [Option<&str>; 3] = [Some("fr"), Some("en"), None];
const ALL: [Option<&str>; 3] = [Some("fr"), Some("en"), Some("school")];
const SETS: [[Option<&str>; 3]; 6] = [
    NONE,
    FRENCH,
    BOTH,
    ALL,
    [Some("en"), None, None],
    [None, Some("en"), Some("school")],
];

fn item(fixture: &Fixture, name: &str) -> Item {
    let request = json!({"of": "items", "items": [name], "seen": []});
    links(fixture, request).items.remove(0)
}

fn of_kind<'a>(item: &'a Item, kind: &str) -> Vec<&'a ItemLink> {
    let links = item.links.iter();
    links.filter(|link| link.kind == kind).collect()
}

fn names_of(links: &[mlearn_core::history::Link]) -> Vec<&str> {
    links.iter().map(|link| link.as_str()).collect()
}

fn fact<'a>(item: &'a Item, label: &str) -> Option<&'a [String]> {
    let mut facts = item.facts.iter();
    let fact = facts.find(|fact| fact.label == label)?;
    Some(&fact.values)
}

fn change(values: &mut Values, key: &str, change: impl FnOnce(&mut Value)) {
    let mut value = serde_json::from_slice(&values[key]).unwrap();
    change(&mut value);
    values.insert(key.into(), value.to_string().into_bytes());
}

#[test]
fn texts_are_found_by_halving_and_the_readme_lists_every_one() {
    let english = crate::texts::ENGLISH;
    assert!(english.windows(2).all(|pair| pair[0].0 < pair[1].0));
    let readme = include_str!("../../README.md");
    let table = readme.split("| Name | English |").nth(1).unwrap();
    let rows = table
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'));
    let listed: Vec<(&str, &str)> = rows
        .map(|row| {
            let row = row.strip_prefix("| `").unwrap().strip_suffix(" |").unwrap();
            row.split_once("` | ").unwrap()
        })
        .collect();
    assert_eq!(listed, english);
}

#[test]
fn no_pack_changes_what_is_found_in_a_text() {
    let text = "Das alte Gericht. Er ist verlegen. Na, altes Haus! Es gibt einen Tisch und Znüni.";
    let request = json!({"content": [{"ch": "text", "v": text}]});
    let found = SETS.map(|set| {
        let fixture = Fixture::with(set);
        let packs = Packs::open(&fixture);
        let found = answer("read", request.clone(), &fixture, &packs).unwrap();
        found.get().to_owned()
    });
    assert!(found[0].contains("de:expression/es gibt"));
    assert!(found[0].contains("de:expression/altes Haus"));
    assert!(found.iter().all(|one| *one == found[0]));
}

#[test]
fn without_a_pack_only_the_meaning_is_missing() {
    let fixture = Fixture::with(NONE);
    let tisch = item(&fixture, TISCH);
    assert_eq!(
        fact(&tisch, "Meaning").unwrap(),
        ["No dictionary is chosen"]
    );
    assert!(tisch.senses.is_empty());
    for kind in ["gender", "reading"] {
        assert_eq!(of_kind(&tisch, kind).len(), 1, "{kind}");
    }
    let ask = json!({"item": TISCH, "own": null, "links": [], "options": null});
    let asked = call(&fixture, "ask", ask).unwrap();
    assert_eq!(asked["questions"][0]["parts"][1]["ability"], "de:gender");
    let rule = item(&fixture, "de:rule/dative");
    assert_eq!(rule.shown[0].v, "Dative");
    item(&fixture, "de:expression/es gibt");
}

#[test]
fn the_first_pack_speaks_its_language_and_shows_articles() {
    let fixture = Fixture::with(FRENCH);
    let court = item(&fixture, COURT);
    assert_eq!(court.label, "Nom");
    assert_eq!(court.senses[0].definitions, ["le tribunal", "l'école (f)"]);
    assert_eq!(court.senses[0].labels, ["vieilli"]);
    assert_eq!(court.senses[0].heading, "Vieilli");
    assert_eq!(court.senses[0].notes, ["sich auf + accusatif"]);
    let zeitung = item(&fixture, "de:word/Zeitung/noun/die");
    assert_eq!(fact(&zeitung, "Genre").unwrap(), ["die (ending -ung)"]);
    let missing = item(&fixture, "de:word/Baum/noun/der");
    assert_eq!(
        fact(&missing, "Sens").unwrap(),
        ["Absent des dictionnaires"]
    );
    let description = call(&fixture, "describe", json!({})).unwrap();
    assert_eq!(description["label"], "Allemand");
}

#[test]
fn the_second_pack_only_fills_and_says_its_language() {
    let fixture = Fixture::with(ALL);
    let tisch = item(&fixture, TISCH);
    let meanings: Vec<_> = tisch
        .senses
        .iter()
        .map(|s| (&*s.heading, &*s.definitions[0]))
        .collect();
    assert_eq!(
        meanings,
        [("Sens", "la table"), ("Classe 2a", "le pupitre")]
    );
    let baum = item(&fixture, "de:word/Baum/noun/der");
    assert_eq!(baum.senses[0].heading, "Sens (English)");
    assert_eq!(
        of_kind(&baum, "written")[0].group.as_deref(),
        Some("Sens (English)")
    );
    assert_eq!(baum.senses.len(), 1);
}

#[test]
fn a_swap_keeps_the_names_of_what_is_known() {
    let written = |set, name: &str| {
        let item = item(&Fixture::with(set), name);
        let links = of_kind(&item, "written");
        links
            .iter()
            .map(|link| link.link.to_string())
            .collect::<Vec<_>>()
    };
    let english = [Some("en"), None, None];
    assert_eq!(
        written(FRENCH, TISCH),
        ["de:written/Tisch/noun/der/~k7q2mx"]
    );
    assert_eq!(written(english, TISCH), written(FRENCH, TISCH));
    let see = "de:word/See/noun/der";
    assert_eq!(
        written(FRENCH, see),
        ["de:written/See/noun/der/org.example.de-fr~lac"]
    );
    assert_eq!(
        written(english, see),
        ["de:written/See/noun/der/org.example.de-en~lake"]
    );
    let without = |set| {
        let item = item(&Fixture::with(set), TISCH);
        let links = item.links.into_iter().filter(|link| link.kind == "gender");
        links.collect::<Vec<_>>()
    };
    assert_eq!(without(NONE), without(FRENCH));
}

#[test]
fn every_name_of_the_old_build_leads_to_its_link() {
    let fixture = Fixture::load();
    let old = "de:word/Gericht/noun/das/=court";
    let asked = item(&fixture, old);
    let today = item(&fixture, COURT);
    assert_eq!(asked.item.as_str(), old);
    assert_eq!(asked.links, today.links);
    let court = of_kind(&today, "written")[0];
    let old_link = "de:written/Gericht%2Fnoun%2Fdas%2F=court/a2f89e6fe92d";
    assert!(names_of(&court.same_as).contains(&old_link));
    let gender = of_kind(&today, "gender")[0];
    assert_eq!(
        gender.link.as_str(),
        "de:gender/Gericht%2Fnoun%2Fdas%2F~z7ewum"
    );
    assert_eq!(
        names_of(&gender.same_as),
        ["de:gender/Gericht%2Fnoun%2Fdas%2F=court"]
    );
    let asks = item(&fixture, "de:word/warten/verb");
    let asks = of_kind(&asks, "asks")[0];
    assert_eq!(asks.link.as_str(), "de:asks/warten%2Fverb/auf+acc");
    assert_eq!(
        names_of(&asks.same_as),
        ["de:asks/warten%2Fverb/auf + accusative"]
    );
    let gift = item(&fixture, "de:english/gift/present");
    let page = links(
        &fixture,
        json!({"of": "around", "item": "de:word/Gift/noun/das", "after": null}),
    );
    assert_eq!(gift.links, page.items[0].links);
    assert_eq!(gift.links[0].link.as_str(), "de:lookalike/en/gift");
}

#[test]
fn what_was_known_about_a_divided_word_goes_to_none_of_its_parts() {
    let mut fixture = Fixture::load();
    let both = json!([COURT, "de:word/Gericht/noun/das/~n3db5z"]);
    let key = "older/de:word/Gericht/noun/das";
    fixture
        .values
        .insert(key.into(), both.to_string().into_bytes());
    change(
        &mut fixture.values,
        "entry/Gericht/noun/das/~z7ewum",
        |entry| {
            entry["anchors"] = json!(["c0urtx"]);
        },
    );
    change(
        fixture.first(),
        "item/de:word/Gericht/noun/das/~z7ewum",
        |item| {
            let meaning = item["meanings"][0].as_object_mut().unwrap();
            meaning.remove("name");
            meaning.insert("anchor".into(), json!("c0urtx"));
        },
    );
    let court = item(&fixture, COURT);
    let gender = of_kind(&court, "gender")[0];
    let old = "de:gender/Gericht%2Fnoun%2Fdas";
    assert!(names_of(&gender.split_from).contains(&old));
    assert!(!names_of(&gender.same_as).contains(&old));
    let written = of_kind(&court, "written")[0];
    let anchored = "de:written/Gericht/noun/das/~c0urtx";
    assert!(
        names_of(&written.same_as).contains(&anchored),
        "an anchor is one meaning for ever"
    );
    assert_eq!(
        item(&fixture, "de:word/Gericht/noun/das").links,
        court.links
    );
}

#[test]
fn renamed_and_divided_meanings_name_what_they_were() {
    let mut fixture = Fixture::with(FRENCH);
    change(fixture.first(), "item/de:word/Tisch/noun/der", |item| {
        item["meanings"] = json!([
            {"anchor": "k7q2mx", "texts": [{"text": "table"}], "source": "w", "was": ["table"]},
            {"name": "a", "texts": [{"text": "a"}], "source": "w", "splitFrom": ["both"]},
            {"name": "b", "texts": [{"text": "b"}], "source": "w", "splitFrom": ["both"], "was": ["a"]},
        ]);
    });
    let tisch = item(&fixture, TISCH);
    let written = of_kind(&tisch, "written");
    let own = |name: &str| format!("de:written/Tisch/noun/der/org.example.de-fr~{name}");
    assert_eq!(names_of(&written[0].same_as), [own("table")]);
    assert_eq!(names_of(&written[1].split_from), [own("both")]);
    assert!(
        written[2].same_as.is_empty(),
        "a name in use is no older name"
    );
}

#[test]
fn no_link_has_a_name_that_is_the_older_name_of_another() {
    for set in SETS {
        let fixture = Fixture::with(set);
        let mut names = BTreeSet::new();
        let mut older = Vec::new();
        for key in fixture.values.keys() {
            let Some(id) = key.strip_prefix("entry/") else {
                continue;
            };
            for link in item(&fixture, &format!("de:word/{id}")).links {
                older.extend(link.same_as.iter().chain(&link.split_from).cloned());
                assert!(names.insert(link.link.clone()), "{}", link.link);
            }
        }
        let count = older.len();
        let once: BTreeSet<_> = older.into_iter().collect();
        assert_eq!(count, once.len(), "an older name belongs to one link");
        assert!(names.is_disjoint(&once));
    }
}

#[test]
fn a_pack_that_cannot_be_used_is_said_and_the_rest_works() {
    let said = |change_pack: &dyn Fn(&mut Values)| {
        let mut fixture = Fixture::with(BOTH);
        change_pack(fixture.first());
        let tisch = item(&fixture, TISCH);
        assert_eq!(
            tisch.senses[0].definitions,
            ["table"],
            "the second pack fills"
        );
        assert_eq!(of_kind(&tisch, "gender").len(), 1);
        fixture.packs[1] = None;
        let alone = item(&fixture, TISCH);
        assert!(alone.senses.is_empty());
        let said = alone.facts.last().unwrap().values.clone();
        assert!(tisch.facts.iter().any(|fact| fact.values == said));
        said
    };
    let broken = "A chosen dictionary cannot be read";
    let metadata = |field: &'static str, value: Value| {
        move |values: &mut Values| change(values, "metadata", |all| all[field] = value.clone())
    };
    assert_eq!(said(&metadata("language", json!("ja"))), [broken]);
    assert_eq!(said(&metadata("schema", json!("other"))), [broken]);
    assert_eq!(said(&metadata("id", json!("a/b"))), [broken]);
    assert_eq!(said(&metadata("meaningLanguage", json!("a\n"))), [broken]);
    assert_eq!(said(&|values| drop(values.remove("metadata"))), [broken]);
    assert_eq!(
        said(&metadata("schemaVersion", json!(2))),
        ["A chosen dictionary needs a newer version of mLearn"]
    );
    let key = "item/de:word/Tisch/noun/der";
    for value in [
        &b"x broken"[..],
        b"{}",
        br#"{"meanings":[{"name":"A/B","texts":[{"text":"a"}]}]}"#,
        br#"{"meanings":[{"name":"a","texts":[{"text":"a"}]},{"name":"a","texts":[{"text":"b"}]}]}"#,
        br#"{"meanings":[{"anchor":"a","texts":[{"text":"a"}]},{"anchor":"a","texts":[{"text":"b"}]}]}"#,
    ] {
        let said = said(&|values| drop(values.insert(key.into(), value.to_vec())));
        assert_eq!(said, ["The entry in Allemand – français cannot be read"]);
    }
}

#[test]
fn a_fault_of_a_pack_never_costs_the_good_words_beside_it() {
    let own = "pack:ch.school.2a/Znüni";
    let both = |fixture: &Fixture| {
        let request = json!({"of": "items", "items": [TISCH, own], "seen": []});
        links(fixture, request).items.len()
    };
    let friend = |word: &str, means: &str| json!([{"word": word, "means": means}]);
    let long = "a".repeat(600);
    for wrong in [
        friend("", "m"),
        friend("f", " "),
        friend("f\n", "m"),
        friend(&long, "m"),
    ] {
        let mut fixture = Fixture::with(ALL);
        change(fixture.first(), "item/de:word/Tisch/noun/der", |item| {
            item["falseFriends"] = wrong;
        });
        assert_eq!(both(&fixture), 2);
        links(
            &fixture,
            json!({"of": "around", "item": TISCH, "after": null}),
        );
    }
    for (field, wrong) in [
        ("word", json!({"title": ""})),
        ("word", json!({"title": "a\nb"})),
        ("word", json!({"title": long})),
        (
            "word",
            json!({"title": "a", "facts": [{"label": "", "value": "v"}]}),
        ),
        ("was", json!(["pack:ch.school.2a/Z\n"])),
    ] {
        let mut fixture = Fixture::with(ALL);
        let school = fixture.packs[2].as_mut().unwrap();
        change(school, &format!("item/{own}"), |item| item[field] = wrong);
        assert_eq!(both(&fixture), 1);
    }
    let mut fixture = Fixture::with(ALL);
    let school = fixture.packs[2].as_mut().unwrap();
    change(school, &format!("item/{own}"), |item| {
        item["was"] = json!([own]);
    });
    assert_eq!(both(&fixture), 2);
    change(fixture.first(), "texts", |texts| {
        texts["kind.gender"] = json!("");
    });
    let zeitung = item(&fixture, "de:word/Zeitung/noun/die");
    assert!(
        fact(&zeitung, "Gender").is_some(),
        "an empty text is English"
    );
}

#[test]
fn an_answer_that_is_too_long_leaves_the_later_items_for_the_next_call() {
    let mut fixture = Fixture::load();
    let names: Vec<String> = (0..8)
        .map(|n| format!("de:word/Lang{n}/noun/das"))
        .collect();
    for name in &names {
        let id = name.strip_prefix("de:word/").unwrap();
        let entry = json!({"lemma": id, "class": "noun", "ipa": ["l"]});
        fixture
            .values
            .insert(format!("entry/{id}"), entry.to_string().into_bytes());
        let texts = vec![json!({"text": "x".repeat(200)}); 3];
        let meanings: Vec<_> = (0..24)
            .map(|at| json!({"name": format!("m{at}"), "texts": texts}))
            .collect();
        fixture.first().insert(
            format!("item/{name}"),
            json!({"meanings": meanings}).to_string().into_bytes(),
        );
    }
    let page = links(&fixture, json!({"of": "items", "items": names, "seen": []}));
    assert!((1..8).contains(&page.items.len()));
    assert_eq!(page.next.as_ref(), names.get(page.items.len()));
    assert!(page.items.iter().all(|item| item.senses.len() == 24));
}

#[test]
fn what_was_seen_decides_the_main_links() {
    let mut fixture = Fixture::load();
    change(&mut fixture.values, "entry/Tisch/noun/der", |entry| {
        entry["ipa"] = json!(["tɪʃ", "tiːʃ"]);
    });
    let main = |seen: Value| {
        let page = links(
            &fixture,
            json!({"of": "items", "items": [TISCH], "seen": seen}),
        );
        page.items[0].main["de:reading"].link.to_string()
    };
    assert_eq!(main(json!([])), "de:reading/Tisch%2Fnoun%2Fder/tɪʃ");
    let seen = json!(["de:form/Tisch", "de:sound/tiːʃ"]);
    assert_eq!(main(seen), "de:reading/Tisch%2Fnoun%2Fder/tiːʃ");
}

#[test]
fn an_unknown_item_does_not_take_the_good_ones_before_it_along() {
    let fixture = Fixture::load();
    let unknown = "de:word/Quarkzz/noun/der";
    let request = json!({"of": "items", "items": [TISCH, unknown, COURT], "seen": []});
    let page = links(&fixture, request);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next.as_deref(), Some(unknown));
    let request = json!({"of": "items", "items": [unknown], "seen": []});
    let refused = call(&fixture, "links", request).unwrap_err();
    assert_eq!(refused, "This dictionary has no such word");
}

#[test]
fn a_word_of_a_school_is_an_item_with_its_facts() {
    let fixture = Fixture::with(ALL);
    let own = item(&fixture, "pack:ch.school.2a/Znüni");
    assert_eq!(own.shown[0].v, "Znüni");
    assert_eq!(own.senses[0].definitions, ["les dix-heures (m pl)"]);
    assert_eq!(fact(&own, "Pluriel").unwrap(), ["Znüni"]);
    let link = of_kind(&own, "written")[0];
    let name = |word: &str| format!("de:written/pack/ch.school.2a/{word}/ch.school.2a~dix-heures");
    assert_eq!(link.link.as_str(), name("Znüni"));
    assert_eq!(names_of(&link.same_as), [name("Znueni")]);
    let request = json!({"of": "items", "items": ["pack:org.example.de-fr/Znüni"], "seen": []});
    assert!(call(&fixture, "links", request).is_err());
}

#[test]
fn a_full_call_with_the_most_meanings_stays_inside_the_budget() {
    let mut fixture = Fixture::load();
    let mut names = Vec::new();
    for n in 0..8 {
        let id = format!("Wort{n}/noun/das");
        let entry = json!({"lemma": format!("Wort{n}"), "class": "noun", "ipa": ["vɔʁt"]});
        fixture
            .values
            .insert(format!("entry/{id}"), entry.to_string().into_bytes());
        let was = |at: usize| {
            (0..16)
                .map(|old| format!("old-{at}-{old}"))
                .collect::<Vec<_>>()
        };
        let meanings: Vec<_> = (0..24)
            .map(|at| json!({"name": format!("m{at}"), "texts": [{"text": "mot"}], "source": "w", "was": was(at)}))
            .collect();
        let item = json!({"meanings": meanings});
        fixture
            .first()
            .insert(format!("item/de:word/{id}"), item.to_string().into_bytes());
        names.push(format!("de:word/{id}"));
    }
    let mut left = names.as_slice();
    while !left.is_empty() {
        let page = links(&fixture, json!({"of": "items", "items": left, "seen": []}));
        assert!(!page.items.is_empty());
        left = &left[page.items.len()..];
        assert_eq!(page.next.as_deref(), left.first().map(String::as_str));
    }
}

fn met(fixture: &Fixture, name: &str, hint: &str) -> Item {
    let request = json!({"of": "items", "items": [name], "seen": [], "hints": [hint]});
    links(fixture, request).items.remove(0)
}

#[test]
fn several_forms_are_said_to_be_possible_and_one_to_be_there() {
    let fixture = Fixture::load();
    let one = met(&fixture, TISCH, "seen/Tisch/noun/der/as");
    assert_eq!(
        fact(&one, "In this sentence").unwrap(),
        ["accusative singular"]
    );
    let two = met(&fixture, TISCH, "seen/Tisch/noun/der/ds as");
    assert!(fact(&two, "In this sentence").is_none());
    assert_eq!(
        fact(&two, "Possible in this sentence").unwrap(),
        ["dative singular", "accusative singular"]
    );
    let mir = met(&fixture, "de:word/ich/pronoun", "seen/ich/pronoun/1s-dat");
    assert_eq!(fact(&mir, "In this sentence").unwrap(), ["dative"]);
}

const INS: &str = r#"{"lemma":"ins","class":"contraction","contracts":[[
    {"id":"in/preposition","text":"in","codes":"-"},{"id":"der/article","text":"das","codes":"n-as"}]]}"#;
const IN: &str = r#"{"meanings":[{"name":"dans","texts":[{"text":"dans"}],"source":"w"}]}"#;

#[test]
fn a_contraction_says_what_it_is_made_of_and_borrows_the_meaning_of_its_preposition() {
    let mut fixture = with_words(Fixture::with(FRENCH), &[("entry/ins/contraction", INS)]);
    let bare = item(&fixture, "de:word/ins/contraction");
    assert_eq!(fact(&bare, "Made of").unwrap(), ["in + das"]);
    assert_eq!(fact(&bare, "Sens").unwrap(), ["Absent des dictionnaires"]);
    let mut add = |name: &str, value: &str| {
        let key = ["item/de:word/", name].concat();
        fixture.first().insert(key, value.as_bytes().into());
    };
    add("in/preposition", IN);
    let ins = item(&fixture, "de:word/ins/contraction");
    assert_eq!(ins.senses[0].definitions, ["dans"]);
    assert_eq!(ins.senses[0].heading, "in");
    assert!(ins.links.is_empty(), "it is known under the name of *in*");
    assert!(fact(&ins, "Sens").is_none());
    let mut add = |name: &str, value: &str| {
        let key = ["item/de:word/", name].concat();
        fixture.first().insert(key, value.as_bytes().into());
    };
    add(
        "ins/contraction",
        &IN.replace("\"text\":\"dans", "\"text\":\"dans le"),
    );
    let own = item(&fixture, "de:word/ins/contraction");
    assert_eq!(own.senses[0].definitions, ["dans le"]);
    assert_eq!(of_kind(&own, "written").len(), 1);
}

const FREUEN: &str = r#"{"meanings":[
    {"name":"rejouir","texts":[{"text":"réjouir"}],"source":"w","labels":["transitive"]},
    {"name":"se-rejouir","texts":[{"text":"se réjouir"}],"source":"w","labels":["reflexive"]}]}"#;

#[test]
fn an_expression_without_a_meaning_shows_the_one_its_verb_has_with_sich() {
    let words = [("form/freuen", "freuen/verb\tfreuen\tinf pi1p pi3p\t100")];
    let mut fixture = with_words(Fixture::with(FRENCH), &words);
    let name = "de:expression/sich auf etwas freuen";
    assert!(item(&fixture, name).senses.is_empty());
    let key = "item/de:word/freuen/verb".to_owned();
    fixture.first().insert(key, FREUEN.as_bytes().into());
    let borrowed = item(&fixture, name);
    let senses: Vec<_> = borrowed
        .senses
        .iter()
        .map(|sense| (&*sense.heading, &*sense.definitions[0]))
        .collect();
    assert_eq!(senses, [("freuen", "se réjouir")]);
    assert!(borrowed.links.is_empty());
    // A pack that does not say which meanings go with *sich* still has those of the verb.
    let plain = FREUEN.replace(",\"labels\":[\"reflexive\"]", "");
    let key = "item/de:word/freuen/verb".to_owned();
    fixture.first().insert(key, plain.into_bytes());
    assert_eq!(item(&fixture, name).senses.len(), 2);
    // With a noun of its own the verb alone says nothing.
    let trap = r#"[{"name":"sich ein Bein freuen","words":[{"text":"sich","gap":"reflexive"},
        {"text":"ein","lemma":"ein","id":"ein/article"},{"text":"Bein","lemma":"Bein","id":"Bein/noun/das"},
        {"text":"freuen","lemma":"freuen","id":"freuen/verb"}]}]"#;
    let fixture = with_words(fixture, &[("expression/bein", trap)]);
    let idiom = item(&fixture, "de:expression/sich ein Bein freuen");
    assert!(idiom.senses.is_empty());
    // Its words have their meanings, so that is no failure.
    assert_eq!(
        fact(&idiom, "Made of").unwrap(),
        ["sich + ein + Bein + freuen"]
    );
    assert!(fact(&idiom, "Sens").is_none());
}

#[test]
fn an_expression_whose_words_can_mean_what_they_say_is_only_possible() {
    let fixture = Fixture::with(FRENCH);
    for (text, name, possible) in [
        (
            "Sie trifft eine Entscheidung.",
            "eine Entscheidung treffen",
            true,
        ),
        ("Du hast recht.", "Recht haben", false),
        ("Ich warte auf dich.", "auf jemanden warten", false),
    ] {
        let found = read_with(&fixture, text);
        let whole = format!("de:expression/{name}");
        let at = found.iter().position(|one| names(one) == [whole.as_str()]);
        let at = at.unwrap();
        let words = found.iter().rposition(|one| one.places.len() == 1);
        assert!(words.unwrap() < at, "the words of {text} stand first");
        assert_eq!(found[at].content, !possible, "{text}");
        let hints = &found[at].items[0].hints;
        let ask = json!({"of": "items", "items": [whole], "seen": [], "hints": hints});
        let page = links(&fixture, ask);
        let said = fact(&page.items[0], "Possible in this sentence");
        assert_eq!(said.is_some(), possible, "{text}");
    }
}

#[test]
fn halb_acht_says_the_time_in_figures() {
    let words = [
        ("form/halb", "halb/adverb\thalb\t-\t90"),
        ("form/acht", "acht/numeral\tacht\t-\t90"),
        ("form/eins", "eins/numeral\teins\t-\t90"),
        ("form/drei", "drei/numeral\tdrei\t-\t90"),
        ("form/zehn", "zehn/numeral\tzehn\t-\t90"),
        ("form/um", "um/preposition\tum\t-\t90"),
        ("form/ab", "ab/preposition\tab\t-\t90"),
        ("form/vor", "vor/preposition\tvor\t-\t90"),
        ("form/viertel", "Viertel/noun/das\tViertel\tns ds as\t90"),
        ("form/jahren", "Jahr/noun/das\tJahren\tdp\t90"),
    ];
    let fixture = with_words(Fixture::load(), &words);
    for (text, piece, time) in [
        ("Wir kommen um halb acht.", "halb", "7:30"),
        ("Wir kommen um halb acht.", "acht", "7:30"),
        ("Wir kommen um halb eins.", "eins", "12:30"),
        ("Wir kommen um halb 8.", "halb", "7:30"),
        ("Wir kommen um Viertel vor acht.", "Viertel", "7:45"),
        ("Wir kommen um Viertel vor eins.", "Viertel", "12:45"),
        ("Wir kommen um Viertel ab acht.", "acht", "8:15"),
        ("Wir kommen um drei Viertel acht.", "drei", "7:45"),
        ("Wir kommen um Viertel acht.", "acht", "7:15"),
        ("Wir kommen um zehn vor halb acht.", "zehn", "7:20"),
        ("Wir kommen um acht.", "acht", ""),
        ("Das Viertel vor acht Jahren.", "Viertel", ""),
        ("Das Viertel ab acht ist alt.", "Viertel", ""),
        ("Das ist halb, acht sind da.", "halb", ""),
    ] {
        let found = read_with(&fixture, text);
        let word = at(&found, &[place(text, piece, 0)])[0];
        let mut hints = word.items[0].hints.iter();
        let said = hints.find_map(|hint| hint.strip_prefix("said/")?.rsplit('/').next());
        assert_eq!(said.unwrap_or_default(), time, "{piece} in {text}");
    }
    let acht = json!({"of": "items", "items": ["de:word/Tisch/noun/der"], "seen": [],
        "hints": ["said/Tisch/noun/der/7:30"]});
    let page = links(&fixture, acht);
    assert_eq!(fact(&page.items[0], "In this sentence").unwrap(), ["7:30"]);
}

#[test]
fn a_separable_verb_without_a_meaning_shows_its_two_parts() {
    let entry = r#"{"lemma":"mitgehen","class":"verb","prefix":"mit","separable":true,"base":"gehen/verb"}"#;
    let words = [("entry/mitgehen/verb/sep", entry)];
    let fixture = with_words(Fixture::with(FRENCH), &words);
    let verb = item(&fixture, "de:word/mitgehen/verb/sep");
    assert!(verb.senses.is_empty());
    assert_eq!(fact(&verb, "Made of").unwrap(), ["mit + gehen"]);
    assert_eq!(fact(&verb, "Sens").unwrap(), ["Absent des dictionnaires"]);
}
