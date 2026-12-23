use super::*;
use mlearn_language_sdk::serde_json::json;

fn word(id: u32, form: &str) -> Value {
    json!({"targetId": format!("jmdict:{id}"), "headword": form,
        "variants": [{"written": "はし", "reading": "はし"}, {"written": form, "reading": "はし"}],
        "senses": [{"pos": ["noun"], "glosses": [form]}]})
}

fn lookup(key: &str) -> Result<Option<Rc<Value>>, String> {
    let same = |ids: &[u32]| -> Value {
        let of =
            |id: &u32| json!({"id": format!("jmdict:{id}"), "reading": "はし", "pos": ["noun"]});
        ids.iter().map(of).collect()
    };
    Ok(match key {
        "metadata" => Some(json!({"schema": "org.mlearn.japanese.lexicon", "schemaVersion": 4,
            "valueCodec": "zlib-json-v1", "entries": 2,
            "linguisticSchema": {"id": "org.mlearn.japanese.linguistic", "version": 1},
            "characterSchema": {"id": "org.mlearn.japanese.characters", "version": 1, "characters": 1}})),
        "entry/1" => Some(word(1, "橋")),
        "entry/2" => Some(word(2, "箸")),
        "entry/3" => Some(json!({"targetId": "jmdict:3", "headword": "嘴",
            "variants": [{"written": "くちばし", "reading": "くちばし"}, {"written": "はし", "reading": "はし"},
                {"written": "嘴", "reading": "くちばし"}, {"written": "嘴", "reading": "はし"}],
            "senses": [{"pos": ["noun"], "glosses": ["beak"]}]})),
        "form/はし" => Some(same(&[1, 2, 3])),
        "form/橋" => Some(same(&[1])),
        "character/6a4b" => Some(json!({"literal": "橋", "codepoint": "6a4b", "nameReadings": [],
            "groups": [{"readings": [], "meanings": [{"text": "bridge", "attributes": {}}]}]})),
        _ => None,
    }
    .map(Rc::new))
}

fn keys(prefix: &str, after: Option<&str>, _: usize) -> Result<ResourceKeyPage, String> {
    let (keys, next) = match (prefix, after) {
        ("entry/", None) => (vec!["entry/1"], Some("entry/1")),
        ("entry/", Some("entry/1")) => (vec!["entry/2"], None),
        ("character/", None) => (vec!["character/6a4b"], None),
        other => return Err(format!("unexpected {other:?}")),
    };
    Ok(ResourceKeyPage {
        keys: keys.into_iter().map(String::from).collect(),
        next: next.map(String::from),
    })
}

fn call(name: &str, value: Value) -> Value {
    let mut analyze = |_: &str| Ok(Vec::new());
    handle(name, value, &mut analyze, &lookup, &keys).expect("an answer")
}

fn links(value: Value) -> LinksPage {
    let language: Description = input(call("describe", Value::Null)).unwrap();
    language.check().unwrap();
    let page: LinksPage = input(call("links", value)).unwrap();
    page.check(&language).unwrap();
    page
}

fn names(page: &LinksPage) -> Vec<&str> {
    page.items.iter().map(|item| item.item.as_str()).collect()
}

#[test]
fn the_whole_list_is_reached_page_by_page() {
    let (mut after, mut seen) = (None, Vec::new());
    loop {
        let page = links(json!({"of": "page", "after": after, "limit": 64}));
        assert_eq!(page.total, Some(3));
        seen.extend(names(&page).into_iter().map(String::from));
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen, ["jmdict:1", "jmdict:2", "kanjidic:6a4b"]);
}

#[test]
fn a_word_has_neighbours_that_are_never_knowledge() {
    let page = links(json!({"of": "around", "item": "jmdict:1", "after": null}));
    assert_eq!(names(&page), ["jmdict:2", "jmdict:3", "kanjidic:6a4b"]);
    // 嘴 is usually くちばし. Here it is near because it can also be はし.
    assert!(page.bridges[1]
        .to
        .to_string()
        .starts_with("ja:heard/3/はし/"));
    let kinds: Vec<_> = page
        .bridges
        .iter()
        .map(|bridge| bridge.kind.as_str())
        .collect();
    assert_eq!(kinds, ["same-sound", "same-sound", "written-with"]);
    assert!(page
        .bridges
        .iter()
        .all(|bridge| bridge.helps.is_none() && bridge.confuses.is_none()));
}

#[test]
fn what_does_not_fit_in_one_call_is_named() {
    let many: Vec<_> = (0..9)
        .map(|n| if n < 8 { "jmdict:1" } else { "jmdict:2" })
        .collect();
    let page = links(json!({"of": "items", "items": many, "seen": []}));
    assert_eq!(
        (page.items.len(), page.next.as_deref()),
        (8, Some("jmdict:2"))
    );
}
