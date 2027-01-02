//! A stand-in for a written language, for tests only. Its asset names the language, its writing and
//! a few words, so one module can be several packages that share characters and nothing else.
use mlearn_core::{
    CollectionDescription, LinguisticLabel,
    history::Dot,
    package::{
        Ability, AskPage, AskRequest, Channel, Description, EndKind, Found, FoundItem, Heard, Item,
        ItemLink, LinkKind, LinksPage, LinksRequest, Listed, MatchPage, MatchRequest, NoteMatch,
        MAX_CLOSE, NoteText, ReadPage, ReadRequest, SamplePage, SampleRequest, Situation, TypedPage,
        TypedRequest, Unit,
    },
};
use mlearn_language_sdk::{
    Call, CallError, NoAnswer, ResourceKeyPage,
    links::{self, Subject, TEXT},
    notes::{fits, pieces},
    serde_json::{self, Value},
    slips::slips,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::collections::BTreeMap;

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
    /// Missing: it says nothing about how a word sounds.
    sounds: Option<Sounds>,
}

#[derive(Deserialize)]
struct Sounds {
    /// What the language calls the channel its readings are on.
    channel: String,
    readings: BTreeMap<String, String>,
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
        let read = self.sounds.as_ref().map(|_| ("read", "Reading", "read", "sound"));
        [
            ("understand", "Meaning", "written", "sense"),
            ("write", "Written form", "written", "form"),
        ]
            .into_iter()
            .chain(read)
            .map(|(id, label, kind, end)| {
                Ok(Ability {
                    id: format!("{}:{id}", self.package),
                    label: label.into(),
                    kind: kind.into(),
                    end: links::end(end)?,
                })
            })
            .collect()
    }

    fn describe(&self) -> Result<Description, String> {
        let kind = |id: &str, label: &str, ends: [(&str, &str); 2]| {
            let ends = ends.map(|(end, label)| {
                links::end(end).map(|end| EndKind {
                    end,
                    label: label.into(),
                })
            });
            Ok::<_, String>(LinkKind {
                id: id.into(),
                label: label.into(),
                ends: ends.into_iter().collect::<Result<_, _>>()?,
            })
        };
        let form = ("form", "Written form");
        let mut kinds = vec![kind("written", "Written form and meaning", [form, ("sense", "Meaning")])?];
        let mut channels = vec![Channel {
            id: TEXT.into(),
            label: "Text".into(),
            unit: Unit::Text,
            heard: Some(Heard::Written),
        }];
        if let Some(sounds) = &self.sounds {
            kinds.push(kind("read", "Written form and sound", [form, ("sound", "Sound")])?);
            channels.push(Channel {
                id: sounds.channel.clone(),
                label: "Sound".into(),
                unit: Unit::Time,
                heard: Some(Heard::Reading),
            });
        }
        let abilities = self.abilities()?;
        Ok(Description {
            language: self.name.clone(),
            label: self.label.clone(),
            attribution: ATTRIBUTION.into(),
            writing: self.writing.as_deref().map(links::writing).transpose()?,
            channels,
            kinds,
            situations: vec![Situation {
                id: format!("{}:read", self.name),
                label: "Read".into(),
                ways: vec![vec![abilities[0].id.clone()]],
            }],
            bridges: Vec::new(),
            level_scales: None,
            text_coloring: None,
            catalog: Some(CollectionDescription {
                abilities: abilities.clone(),
                word_sync_abilities: None,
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

    fn item(&self, dot: &Dot) -> Result<Item, CallError> {
        for (word, _) in &self.words {
            if self.dot(word)? == *dot {
                let form = ("form", links::dot(&self.name, &["form", word])?, self.shown(word));
                let (mut links, mut senses) = (Vec::new(), Vec::new());
                // A word that is listed again has another meaning.
                let meanings = self.words.iter().filter(|(other, _)| other == word);
                for (at, (_, meaning)) in meanings.enumerate() {
                    let number = at.to_string();
                    let name = |first| {
                        let all = [first, word.as_str(), number.as_str()];
                        if at == 0 { all[..2].to_vec() } else { all.to_vec() }
                    };
                    let sense = links::dot(&self.name, &name("sense"))?;
                    let ends = [form.clone(), ("sense", sense.clone(), links::shown(TEXT, meaning))];
                    links.push(links::link(&self.name, &name("written"), "written", ends, None)?);
                    senses.push(mlearn_core::Meaning {
                        dot: sense,
                        heading: "Word".into(),
                        labels: Vec::new(),
                        texts: vec![meaning.clone()],
                        examples: Vec::new(),
                        notes: Vec::new(),
                        language: "en".into(),
                        from: None,
                    });
                }
                if let Some(sounds) = &self.sounds
                    && let Some(reading) = sounds.readings.get(word)
                {
                    let sound = links::dot(&self.name, &["sound", reading])?;
                    let ends = [form, ("sound", sound, links::shown(&sounds.channel, reading))];
                    links.push(links::link(&self.name, &["read", word], "read", ends, None)?);
                }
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
                    senses,
                    presentation: None,
                    facts: Vec::new(),
                    not_studied: false,
                    per_million: None,
                    attribution: ATTRIBUTION.into(),
                });
            }
        }
        Err(NoAnswer::NoEntry.into())
    }

    fn find(&self, request: LinksRequest) -> Result<LinksPage, CallError> {
        let (items, total) = match request {
            LinksRequest::Items { items, .. } => (items, None),
            LinksRequest::Page { .. } => {
                let names: std::collections::BTreeSet<_> = self.words.iter().map(|(word, _)| word).collect();
                let total = u32::try_from(names.len()).map_err(|error| error.to_string())?;
                let all = names.into_iter().map(|word| self.dot(word));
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

    fn ask(&self, request: &AskRequest) -> Result<AskPage, CallError> {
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

    fn typed(&self, request: &TypedRequest) -> Result<TypedPage, String> {
        let text = request.text.trim();
        let same = self.words.iter().filter(|(word, _)| word == text);
        let exact = same.map(|(word, _)| {
            let item = self.dot(word)?;
            Ok(FoundItem { dots: vec![item.clone()], item, hints: Vec::new() })
        });
        let exact: Vec<_> = exact.collect::<Result<_, String>>()?;
        let mut all: Vec<&str> = self.words.iter().map(|(word, _)| word.as_str()).collect();
        all.sort_unstable();
        let keys = |prefix: &str, after: Option<&str>, limit: usize| {
            let left = all.iter().filter(|word| word.starts_with(prefix));
            let left = left.filter(|word| after.is_none_or(|after| **word > after));
            let mut keys: Vec<_> = left.take(limit + 1).map(ToString::to_string).collect();
            let more = keys.len() > limit;
            keys.truncate(limit);
            Ok(ResourceKeyPage { next: keys.last().filter(|_| more).cloned(), keys })
        };
        let near = if exact.is_empty() { slips("", text, &keys)? } else { Vec::new() };
        let close = near.iter().take(MAX_CLOSE).map(|word| self.dot(word));
        Ok(TypedPage { close: close.collect::<Result<_, _>>()?, exact })
    }
}

fn handle(call: Call) -> Result<Value, CallError> {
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
        "typed" => serde_json::to_value(language.typed(&input(call.input)?)?),
        _ => return Err("Not a call of a language package".into()),
    };
    answer.map_err(|error| error.to_string().into())
}

mlearn_language_sdk::export_plugin!(handle);
