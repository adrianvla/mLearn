//! What the chosen dictionary packs say about a word or a character, joined with what this package's own
//! dictionary knows about each meaning: its class, its spellings and its name.
use super::{DictionarySense, PACKAGE};
use mlearn_core::{history::Dot, package::Fact, Example};
use mlearn_language_sdk::{
    notes,
    packs::{
        self, Meant, MeaningName, PackFiles, PackItem, PackText, Packs, Reader, Slot, Trouble,
    },
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub(super) fn open(files: &dyn PackFiles) -> Packs {
    let reader = Reader {
        package: PACKAGE,
        language: "ja",
    };
    Packs::open(files, reader)
}

/// A meaning as a pack says it.
pub(super) struct Said {
    pub name: MeaningName,
    pub sense: DictionarySense,
    pub texts: Vec<String>,
    pub labels: Vec<String>,
    pub examples: Vec<Example>,
    pub notes: Vec<String>,
    pub language: String,
    /// The pack, if it is not the first one.
    pub from: Option<String>,
    /// What a school added stands under the school's own name.
    pub group: Option<String>,
}

pub(super) struct Found {
    pub said: Vec<Said>,
    pub facts: Vec<Fact>,
    pub sources: Vec<String>,
}

type Values = BTreeMap<(&'static str, String), Option<Rc<[u8]>>>;

/// The packs during one call. What was read once is kept.
pub(super) struct Meanings<'a> {
    packs: &'a Packs,
    files: &'a dyn PackFiles,
    values: RefCell<Values>,
}

impl<'a> Meanings<'a> {
    pub fn new(packs: &'a Packs, files: &'a dyn PackFiles) -> Self {
        Self {
            packs,
            files,
            values: RefCell::default(),
        }
    }

    pub fn attribution(&self) -> String {
        let packs = self.packs.all_ready();
        let each = packs.map(|pack| format!("\n{}: {}", pack.name, pack.attribution));
        each.collect()
    }

    /// Whether a meaning in these letters can be compared with what a chosen pack says.
    pub fn can_compare(&self, meaning: &str) -> bool {
        let mut packs = self.packs.all_ready();
        packs.any(|pack| notes::is_comparable(meaning, &pack.meaning_language_name))
    }

    /// Whether anything a note says can be in a pack's record of an item. Most are ruled out as they
    /// are stored.
    pub fn can_fit(&self, item: &str, note: &[String]) -> Result<bool, String> {
        for slot in Slot::ALL {
            if self.packs.ready(slot).is_none() {
                continue;
            }
            if let Ok(Some(value)) = self.value(slot, item) {
                if notes::can_fit(note, &String::from_utf8_lossy(&value)) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn value(&self, slot: Slot, item: &str) -> Result<Option<Rc<[u8]>>, String> {
        let key = (slot.name(), item.to_owned());
        if let Some(value) = self.values.borrow().get(&key) {
            return Ok(value.clone());
        }
        let value = self.files.pack_value(slot, &["item/", item].concat())?;
        let value = value.map(|value| Rc::from(packs::plain(value)));
        self.values.borrow_mut().insert(key, value.clone());
        Ok(value)
    }

    fn meant(&self, slot: Slot, item: &str) -> Meant {
        let (Ok(value), Some(pack)) = (self.value(slot, item), self.packs.ready(slot)) else {
            return Meant::Damaged;
        };
        let Some(value) = value else {
            return Meant::Nothing;
        };
        PackItem::read(&value, pack).map_or(Meant::Damaged, Meant::Item)
    }

    /// What an item means. `senses`: the meanings the dictionary of this package has for it. A meaning of
    /// a pack that is the same as none of them belongs to every spelling.
    pub fn find(&self, item: &Dot, senses: &[DictionarySense]) -> Result<Found, String> {
        let told = self
            .packs
            .told(&[item.as_str()], |slot, name| Ok(self.meant(slot, name)))?;
        let every = told.by.iter().flat_map(|(slot, pack, item)| {
            let meanings = item.meanings.iter();
            meanings.map(move |meaning| (*slot, *pack, meaning))
        });
        let names = packs::of_meanings(
            every.clone().map(|(_, pack, meaning)| (pack, meaning)),
            &[],
        );
        let mut said = Vec::new();
        for ((slot, pack, meaning), name) in every.zip(names) {
            let Some(name) = name else { continue };
            let same: Vec<_> = senses
                .iter()
                .filter(|sense| meaning.anchor.as_ref() == Some(&sense.name))
                .cloned()
                .collect();
            let same = if same.is_empty() {
                vec![shared_by(senses)]
            } else {
                same
            };
            for sense in same {
                said.push(Said {
                    name: name.clone(),
                    sense,
                    texts: meaning.texts.iter().map(PackText::said).collect(),
                    labels: meaning.labels.clone(),
                    examples: meaning.examples.iter().map(Example::from).collect(),
                    notes: meaning.notes.clone(),
                    language: pack.meaning_language.clone(),
                    from: (slot == Slot::Second).then(|| pack.id.clone()),
                    group: (slot == Slot::School).then(|| pack.name.clone()),
                });
            }
        }
        let troubles: Vec<_> = told.troubles.iter().map(explained).collect();
        let facts = if !troubles.is_empty() {
            vec![fact(troubles)]
        } else if !said.is_empty() {
            Vec::new()
        } else if self.packs.are_missing() {
            vec![fact(vec!["No dictionary is chosen".into()])]
        } else {
            vec![fact(vec!["Not in the chosen dictionary".into()])]
        };
        Ok(Found {
            said,
            facts,
            sources: packs::sources(&told.by),
        })
    }
}

/// What is true of every meaning of a word is true of one that nobody has matched with them.
fn shared_by(senses: &[DictionarySense]) -> DictionarySense {
    let pos = senses.first().map(|sense| sense.pos.clone());
    DictionarySense {
        pos: pos
            .filter(|pos| senses.iter().all(|sense| sense.pos == *pos))
            .unwrap_or_default(),
        kana: !senses.is_empty() && senses.iter().all(|sense| sense.kana),
        ..DictionarySense::default()
    }
}

fn explained(trouble: &Trouble) -> String {
    match trouble {
        Trouble::Damaged => "A chosen dictionary cannot be read".into(),
        Trouble::TooNew => "A chosen dictionary needs a newer version of mLearn".into(),
        Trouble::OtherWords => "A chosen dictionary is for another language package".into(),
        Trouble::Incomplete => "A part of this entry could not be read".into(),
        Trouble::ItemDamaged(pack) => format!("This entry cannot be read in {pack}"),
    }
}

fn fact(values: Vec<String>) -> Fact {
    Fact {
        label: "Meaning".into(),
        values,
        attribution: "The chosen dictionaries".into(),
    }
}

#[cfg(test)]
pub(super) mod fixture {
    use super::*;
    use mlearn_language_sdk::serde_json::{json, Value};

    /// The English pack that belongs to the dictionary of a test, which has the words of each meaning
    /// beside it.
    struct English<L>(L);

    impl<L: Fn(&str) -> Result<Option<Rc<Value>>, String>> PackFiles for English<L> {
        fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String> {
            if slot != Slot::First {
                return Err("no such file".into());
            }
            if key == "metadata" {
                return Ok(Some(metadata("en", "English")));
            }
            let item = key.strip_prefix("item/").unwrap_or_default();
            let place = match item.split_once(':') {
                Some(("jmdict", number)) => Some((format!("entry/{number}"), "senses", "glosses")),
                Some(("kanjidic", point)) => {
                    Some((format!("character/{point}"), "groups", "meanings"))
                }
                _ => None,
            };
            let Some((key, list, texts)) = place else {
                return Ok(None);
            };
            let Some(found) = (self.0)(&key)? else {
                return Ok(None);
            };
            let meanings = found[list].as_array().unwrap().iter().filter_map(|one| {
                // A character has its words with their language, and one without is English.
                let texts = one[texts].as_array()?.iter();
                let texts = texts.filter(|text| text["attributes"]["m_lang"].is_null());
                let texts = texts.map(|text| json!({"text": text.get("text").unwrap_or(text)}));
                let texts: Vec<_> = texts.collect();
                if texts.is_empty() {
                    return None;
                }
                let notes = one.get("notes").cloned().unwrap_or_else(|| json!([]));
                Some(json!({"anchor": one["name"], "texts": texts, "notes": notes, "source": "made-up"}))
            });
            let meanings: Vec<_> = meanings.collect();
            let item = (!meanings.is_empty()).then(|| json!({"meanings": meanings}));
            Ok(item.map(|item| item.to_string().into_bytes()))
        }
    }

    fn metadata(language: &str, name: &str) -> Vec<u8> {
        let pack = json!({"schema": "org.mlearn.dictionary-pack", "schemaVersion": 2,
            "id": format!("org.example.ja-{language}"), "name": format!("Japanese – {name}"),
            "language": "ja", "meaningLanguage": language, "meaningLanguageName": name,
            "attribution": "Somebody", "words": {"package": PACKAGE},
            "sources": [{"id": "made-up", "name": "Made up", "license": "CC0-1.0"}]});
        pack.to_string().into_bytes()
    }

    /// A French pack with one item.
    struct French(&'static str, Value);

    impl PackFiles for French {
        fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>, String> {
            match key {
                _ if slot != Slot::First => Err("no such file".into()),
                "metadata" => Ok(Some(metadata("fr", "français"))),
                _ => Ok((key.strip_prefix("item/") == Some(self.0))
                    .then(|| json!({"meanings": self.1}).to_string().into_bytes())),
            }
        }
    }

    pub fn french(item: &'static str, meanings: Value) -> Meanings<'static> {
        of(French(item, meanings))
    }

    struct Nothing;

    impl PackFiles for Nothing {
        fn pack_value(&self, _: Slot, _: &str) -> Result<Option<Vec<u8>>, String> {
            Err("no such file".into())
        }
    }

    fn of(files: impl PackFiles + 'static) -> Meanings<'static> {
        let files = Box::leak(Box::new(files));
        Meanings::new(Box::leak(Box::new(open(files))), files)
    }

    pub fn english(
        lookup: impl Fn(&str) -> Result<Option<Rc<Value>>, String> + 'static,
    ) -> Meanings<'static> {
        of(English(lookup))
    }

    pub fn none() -> Meanings<'static> {
        of(Nothing)
    }
}
