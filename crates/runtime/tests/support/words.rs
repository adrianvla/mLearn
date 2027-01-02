//! Requests about words, as the app sends them.
use serde_json::{Value, json};

/// The likeliest word of a token, with what was seen of it.
pub fn first(token: &Value) -> Value {
    let word = token["content"]["candidates"][0].clone();
    assert!(word["item"].is_string(), "{token}");
    word
}

fn met(package: &str, word: &Value) -> Value {
    let hints = word["hints"].as_array().cloned().unwrap_or_default();
    json!({"packageId": package, "expectedRevision": null, "item": word["item"],
        "seen": word["seen"], "hints": hints})
}

pub fn look_up(package: &str, word: &Value) -> Value {
    json!({"type": "look_up", "met": met(package, word)})
}

/// The learner says something about the link that colours the word.
pub fn tap(command: &str, package: &str, word: &Value, said: &str) -> Value {
    json!({"type": "tap", "tap": {"commandId": command, "met": met(package, word),
        "link": word["link"], "said": said, "environment": "reader", "cue": [], "minutesEast": 60,
        "thing": {"place": [0, 1], "candidates": [word], "scaffolds": []}}})
}

/// The state of a word's link in a looked-up word.
pub fn state(of: &Value, word: &Value) -> String {
    let mut states = of["states"].as_array().expect("states").iter();
    let known = states.find(|state| state["link"] == word["link"]);
    known
        .map_or("untracked", |state| state["state"].as_str().unwrap())
        .into()
}

/// The state an analysed text shows where it first has this word.
pub fn shown(batch: &Value, word: &Value) -> String {
    let pieces = ["cues", "blocks", "regions"]
        .iter()
        .find_map(|name| batch[name].as_array());
    let place = |piece: &Value| match &piece["cue"]["index"] {
        Value::Null if piece["blockId"].is_null() => ("regionId", piece["regionId"].clone()),
        Value::Null => ("blockId", piece["blockId"].clone()),
        index => ("cueIndex", index.clone()),
    };
    for piece in pieces.expect("a text") {
        let mut tokens = piece["tokens"].as_array().unwrap().iter();
        if let Some(token) =
            tokens.find(|token| token["content"]["candidates"][0]["link"] == word["link"])
        {
            let (field, id) = place(piece);
            let mut all = batch["annotations"].as_array().unwrap().iter();
            let here = all.find(|at| at[field] == id && at["tokenStart"] == token["start"]);
            return here.unwrap_or_else(|| panic!("{piece}"))["status"]
                .as_str()
                .unwrap()
                .into();
        }
    }
    panic!("the text does not have {word}")
}

pub fn read(package: &str, text: &str) -> Value {
    json!({"type": "invoke_plugin", "packageId": package, "capability": "read",
        "input": {"content": [{"ch": "text", "v": text}]}})
}
