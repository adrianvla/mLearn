//! A stand-in for a written language, for tests only. Its asset names the language, its writing and
//! a few words, so one module can be several packages that share characters and nothing else.
use mlearn_core::{
    Capability, CollectionDescription, LinguisticLabel,
    history::Dot,
    package::{
        Ability, AskPage, AskRequest, Channel, Description, EndKind, Found, FoundItem, Heard, Item,
        ItemLink, LinkKind, LinksPage, LinksRequest, Listed, MatchPage, MatchRequest, NoteMatch,
        NoteText, ReadPage, ReadRequest, SamplePage, SampleRequest, Situation, Unit,
    },
};
use mlearn_language_sdk::{
    Call,
    links::{self, Subject, TEXT},
    notes::{fits, pieces},
    serde_json::{self, Value},
};
use serde::{Deserialize, de::DeserializeOwned};

const ATTRIBUTION: &str = "Invented for tests";

#[derive(Deserialize)]
struct Language {
    /// The package, and the start of every name in it.
    package: String,
    name: String,
    label: String,
    writing: Option<String>,
    /// Each word with its meaning.
    words: Vec<(String, String)>,
}

impl Language {
    fn load() -> Result<Self, String> {
        let asset = mlearn_language_sdk::read_asset("language.json")?;
        serde_json::from_slice(&asset).map_err(|error| error.to_string())
    }

    fn shown(&self, word: &str) -> Vec<mlearn_core::history::Shown> {
        match &self.writing {
            Some(tag) => links::written(tag, TEXT, word),
            None => links::shown(TEXT, word),
        }
    }

    fn abilities(&self) -> Result<Vec<Ability>, String> {
        [("understand", "Meaning", "sense"), ("write", "Written form", "form")]
            .into_iter()
            .map(|(id, label, end)| {
                Ok(Ability {
                    id: format!("{}:{id}", self.package),
                    label: label.into(),
                    kind: "written".into(),
                    end: links::end(end)?,
                })
            })
            .collect()
    }

    fn describe(&self) -> Result<Description, String> {
        let ends = [("form", "Written form"), ("sense", "Meaning")].map(|(end, label)| {
            links::end(end).map(|end| EndKind {
                end,
                label: label.into(),
            })
        });
        let abilities = self.abilities()?;
        Ok(Description {
            language: self.name.clone(),
            label: self.label.clone(),
            attribution: ATTRIBUTION.into(),
            writing: self.writing.as_deref().map(links::writing).transpose()?,
            channels: vec![Channel {
                id: TEXT.into(),
                label: "Text".into(),
                unit: Unit::Text,
                heard: Some(Heard::Written),
            }],
            kinds: vec![LinkKind {
                id: "written".into(),
                label: "Written form and meaning".into(),
                ends: ends.into_iter().collect::<Result<_, _>>()?,
            }],
            situations: vec![Situation {
                id: format!("{}:read", self.name),
                label: "Read".into(),
                ways: vec![vec![abilities[0].id.clone()]],
            }],
            bridges: Vec::new(),
            level_scales: None,
            text_coloring: None,
            catalog: Some(CollectionDescription {
                capabilities: abilities
                    .iter()
                    .map(|ability| Capability {
                        id: ability.id.clone(),
                        label: ability.label.clone(),
                    })
                    .collect(),
                calibration_capabilities: None,
                kinds: vec![LinguisticLabel {
                    id: format!("{}:word", self.package),
                    label: "Word".into(),
                    color: None,
                    attribution: ATTRIBUTION.into(),
                }],
                scopes: Vec::new(),
                levels: Vec::new(),
                outcomes: None,
            }),
            abilities,
        })
    }

    fn dot(&self, word: &str) -> Result<Dot, String> {
        links::dot(&self.name, &["word", word])
    }

    fn item(&self, dot: &Dot) -> Result<Item, String> {
        for (word, meaning) in &self.words {
            if self.dot(word)? == *dot {
                let sense = links::dot(&self.name, &["sense", word])?;
                let ends = [
                    ("form", links::dot(&self.name, &["form", word])?, self.shown(word)),
                    ("sense", sense, links::shown(TEXT, meaning)),
                ];
                let links = vec![links::link(&self.name, &["written", word], "written", ends, None)?];
                return Ok(Item {
                    item: dot.clone(),
                    label: "Word".into(),
                    shown: self.shown(word),
                    main: links::main_links(&links, &self.abilities()?).into_iter().collect(),
                    links,
                    more: false,
                    listed: Some(Listed {
                        kind: format!("{}:word", self.package),
                        scopes: Vec::new(),
                        levels: Vec::new(),
                        unasked: Vec::new(),
                    }),
                    senses: vec![mlearn_core::Meaning {
                        heading: "Word".into(),
                        labels: Vec::new(),
                        definitions: vec![meaning.clone()],
                        notes: Vec::new(),
                    }],
                    presentation: None,
                    facts: Vec::new(),
                    not_studied: false,
                    per_million: None,
                    attribution: ATTRIBUTION.into(),
                });
            }
        }
        Err("No such word".into())
    }

    fn find(&self, request: LinksRequest) -> Result<LinksPage, String> {
        let (items, total) = match request {
            LinksRequest::Items { items, .. } => (items, None),
            LinksRequest::Page { .. } => {
                let all = self.words.iter().map(|(word, _)| self.dot(word));
                let total = u32::try_from(self.words.len()).map_err(|error| error.to_string())?;
                (all.collect::<Result<_, _>>()?, Some(total))
            }
            LinksRequest::Around { .. } => (Vec::new(), None),
        };
        Ok(LinksPage {
            items: items.iter().map(|item| self.item(item)).collect::<Result<_, _>>()?,
            bridges: Vec::new(),
            next: None,
            total,
        })
    }

    fn read(&self, request: &ReadRequest) -> Result<ReadPage, String> {
        let read = |text: &str| -> Result<Vec<Found>, String> {
            let mut found = Vec::new();
            let mut at = 0;
            while let Some(first) = text[at..].chars().next() {
                let here = self.words.iter().filter(|(word, _)| text[at..].starts_with(word.as_str()));
                let Some((word, _)) = here.max_by_key(|(word, _)| word.len()) else {
                    at += first.len_utf8();
                    continue;
                };
                let place = |at: usize| u32::try_from(at).map_err(|error| error.to_string());
                found.push(Found {
                    items: vec![FoundItem {
                        item: self.dot(word)?,
                        dots: vec![links::dot(&self.name, &["form", word])?],
                        hints: Vec::new(),
                    }],
                    places: vec![(place(at)?, place(at + word.len())?)],
                    of: Vec::new(),
                    clean: None,
                    content: true,
                    presentation: None,
                });
                at += word.len();
            }
            Ok(found)
        };
        let found = request.content.iter().map(|piece| read(&piece.v));
        Ok(ReadPage {
            found: found.collect::<Result<_, _>>()?,
        })
    }

    fn ask(&self, request: &AskRequest) -> Result<AskPage, String> {
        let abilities = self.abilities()?;
        let kinds = [("written", ["form", "sense"])];
        let (links, meant): (Vec<ItemLink>, Vec<ItemLink>) = match (&request.item, &request.own) {
            (Some(item), _) => {
                let links = self.item(item)?.links;
                (links.clone(), links)
            }
            (None, Some(own)) => {
                let links = links::own_links(&self.name, self.writing.as_deref(), own, &kinds)?;
                let meant = links::without_text(&links, &own.id);
                (links, meant)
            }
            (None, None) => return Err("Which word?".into()),
        };
        let main: Vec<_> = links::main_links(&links, &abilities).into_iter().map(|(_, link)| link).collect();
        let subject = Subject {
            links: &links,
            meant: &meant,
            main: &main,
            abilities: &abilities,
            attribution: ATTRIBUTION,
            unasked: &[],
            visible: &|answer, cue| answer == cue,
        };
        links::ask(request, &subject, &|other| Ok(self.item(other)?.links))
    }

    fn sample(&self, request: &SampleRequest) -> SamplePage {
        let is_word = |value: &&String| self.words.iter().any(|(word, _)| word == *value);
        let holds_word = |value: &&String| self.words.iter().any(|(word, _)| value.contains(word));
        let count = |values: usize| u32::try_from(values).unwrap_or(u32::MAX);
        let words = request.values.iter().filter(is_word).count();
        let texts = request.values.iter().filter(holds_word).count() - words;
        SamplePage {
            words: count(words),
            sounds: 0,
            texts: count(texts),
            own: count(words + texts),
        }
    }

    fn note(&self, note: &NoteText) -> Result<NoteMatch, String> {
        let known = self.words.iter().find(|(word, _)| *word == note.form);
        let said = pieces(&note.meaning, &[]);
        let meaning = known.map(|(_, meaning)| fits(&said, std::slice::from_ref(meaning), &[]));
        let sense = known.filter(|_| meaning == Some(true));
        let sense = sense.map(|(word, _)| links::dot(&self.name, &["sense", word]));
        Ok(NoteMatch {
            item: known.map(|(word, _)| self.dot(word)).transpose()?,
            senses: sense.into_iter().collect::<Result<_, _>>()?,
            form: known.is_some(),
            sound: None,
            meaning: meaning.filter(|_| !said.is_empty()),
            held: (!note.text.is_empty())
                .then(|| note.text != note.form && note.text.contains(&note.form)),
        })
    }

    fn matched(&self, request: &MatchRequest) -> Result<MatchPage, String> {
        let notes = request.notes.iter().map(|note| self.note(note));
        Ok(MatchPage {
            notes: notes.collect::<Result<_, _>>()?,
        })
    }
}

fn handle(call: Call) -> Result<Value, String> {
    fn input<T: DeserializeOwned>(value: Value) -> Result<T, String> {
        serde_json::from_value(value).map_err(|error| error.to_string())
    }
    let language = Language::load()?;
    let answer = match call.capability.as_str() {
        "describe" => serde_json::to_value(language.describe()?),
        "links" => serde_json::to_value(language.find(input(call.input)?)?),
        "read" => serde_json::to_value(language.read(&input(call.input)?)?),
        "ask" => serde_json::to_value(language.ask(&input(call.input)?)?),
        "check" => serde_json::to_value(links::check(&input(call.input)?)?),
        "sample" => serde_json::to_value(language.sample(&input(call.input)?)),
        "match" => serde_json::to_value(language.matched(&input(call.input)?)?),
        _ => return Err("Not a call of a language package".into()),
    };
    answer.map_err(|error| error.to_string())
}

mlearn_language_sdk::export_plugin!(handle);
