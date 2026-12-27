//! The questions that go to a language package. Every answer about a word comes from here.
use crate::{Result, text::fold};
use mlearn_core::package::{Description, Found, Item, LinksPage, ReadPage, ReadRequest, Unit};
use mlearn_language_host::{
    AssetMap, CompiledPlugin, ExecutionPolicy, Resource, ResourceKind, Resources,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Something the package found in a text.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// In bytes. Several if it is scattered.
    pub places: Vec<(usize, usize)>,
    /// What it can be. Empty: nothing the package knows.
    pub items: Vec<String>,
    /// It carries meaning by itself.
    pub content: bool,
    /// The pieces it is built from.
    pub of: Vec<usize>,
}

/// An item of the package, with the texts it lists about it, such as a form or a mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub item: String,
    pub title: String,
    pub listed: Vec<String>,
}

pub trait Language {
    fn read(&self, text: &str) -> Result<Vec<Piece>>;
    /// An item that the package does not have is left out.
    fn words(&self, items: &[String]) -> Result<Vec<Word>>;
    /// Items that the package connects with this one.
    fn around(&self, item: &str) -> Result<Vec<Word>>;
}

/// Asks each question once.
pub struct Asked<'a> {
    language: &'a dyn Language,
    read: RefCell<HashMap<String, Rc<Vec<Piece>>>>,
    words: RefCell<HashMap<String, Option<Rc<Word>>>>,
}

impl<'a> Asked<'a> {
    pub fn new(language: &'a dyn Language) -> Self {
        Self {
            language,
            read: RefCell::default(),
            words: RefCell::default(),
        }
    }

    pub fn read(&self, text: &str) -> Result<Rc<Vec<Piece>>> {
        if let Some(known) = self.read.borrow().get(text) {
            return Ok(known.clone());
        }
        let found = Rc::new(self.language.read(text)?);
        self.read.borrow_mut().insert(text.into(), found.clone());
        Ok(found)
    }

    pub fn words(&self, items: &[String]) -> Result<Vec<Rc<Word>>> {
        let missing: Vec<String> = {
            let known = self.words.borrow();
            let new: BTreeSet<_> = items.iter().filter(|i| !known.contains_key(*i)).collect();
            new.into_iter().cloned().collect()
        };
        if !missing.is_empty() {
            let mut answers = self.language.words(&missing)?;
            let mut known = self.words.borrow_mut();
            for item in missing {
                let at = answers.iter().position(|word| word.item == item);
                known.insert(item, at.map(|at| Rc::new(answers.swap_remove(at))));
            }
        }
        let known = self.words.borrow();
        Ok(items
            .iter()
            .filter_map(|item| known[item].clone())
            .collect())
    }

    /// Items that are connected with this one and have the same title.
    pub fn written_alike(&self, word: &Word) -> Result<Vec<Rc<Word>>> {
        let title = fold(&word.title);
        let around = self.language.around(&word.item)?;
        let alike = around.into_iter().filter(|one| fold(&one.title) == title);
        Ok(alike.map(Rc::new).collect())
    }
}

#[derive(Debug, Deserialize)]
struct Manifest {
    id: String,
    version: String,
    execution: ExecutionPolicy,
    resources: BTreeMap<String, ResourceKind>,
}

/// A built package in the real language host.
pub struct Host {
    pub package: String,
    pub version: String,
    description: Description,
    channel: String,
    /// The ends that only one kind of link has. Such an end is what this kind says about an
    /// item; an end that many kinds share is what they speak about.
    telling: BTreeSet<String>,
    plugin: CompiledPlugin,
}

const ITEMS_IN_A_CALL: usize = 8;

impl Host {
    pub fn open(manifest: &Path, module: &Path, files: &BTreeMap<String, PathBuf>) -> Result<Self> {
        let cannot = |path: &Path| format!("{} cannot be read.", path.display());
        let text = std::fs::read(manifest).map_err(|_| cannot(manifest))?;
        let manifest: Manifest = serde_json::from_slice(&text).map_err(|_| cannot(manifest))?;
        let mut resources = Resources::new();
        for (name, path) in files {
            let kind = manifest.resources.get(name);
            let kind = kind.ok_or_else(|| format!("The package has no file named {name}."))?;
            let mut file = std::fs::File::open(path).map_err(|_| cannot(path))?;
            let mut hash = Sha256::new();
            let size = std::io::copy(&mut file, &mut hash).map_err(|_| cannot(path))?;
            let size = usize::try_from(size).map_err(|_| cannot(path))?;
            let digest = format!("{:x}", hash.finalize());
            resources.insert(name.clone(), Resource::open(path, size, &digest, *kind)?);
        }
        let code = std::fs::read(module).map_err(|_| cannot(module))?;
        let plugin = CompiledPlugin::with_verified_resources(
            &code,
            AssetMap::new(),
            resources,
            manifest.execution,
        )?;
        let description: Description = answer(&plugin, "describe", Value::Null)?;
        description.check().map_err(|error| error.to_string())?;
        let mut channels = description.channels.iter();
        let channel = channels.find(|channel| channel.unit == Unit::Text);
        let channel = channel
            .ok_or("This language has no written text.")?
            .id
            .clone();
        let ends = || description.kinds.iter().flat_map(|kind| &kind.ends);
        let once = |end: &str| ends().filter(|one| one.end.as_str() == end).count() == 1;
        let telling = ends().map(|one| one.end.to_string());
        Ok(Self {
            telling: telling.filter(|end| once(end)).collect(),
            package: manifest.id,
            version: manifest.version,
            channel,
            plugin,
            description,
        })
    }

    pub fn language(&self) -> &str {
        &self.description.language
    }

    fn links(&self, request: Value) -> Result<LinksPage> {
        let page: LinksPage = answer(&self.plugin, "links", request)?;
        page.check(&self.description, false)
            .map_err(|error| error.to_string())?;
        Ok(page)
    }

    fn word(&self, item: Item) -> Option<Word> {
        let title = item.shown.iter().find(|shown| shown.ch == self.channel)?;
        let title = title.v.clone();
        let mut listed = BTreeSet::new();
        let mut add = |text: &str| {
            let each = text.split(" / ").map(str::trim);
            listed.extend(each.filter(|one| !one.is_empty()).map(str::to_owned));
        };
        for link in &item.links {
            for (end, meaning) in &link.ends {
                if self.telling.contains(end.as_str()) {
                    let written = meaning.shown.iter().filter(|one| one.ch == self.channel);
                    written.for_each(|one| add(&one.v));
                }
            }
        }
        // What can be worked out is no link but a fact under the same label, with its reason
        // in brackets.
        for fact in &item.facts {
            let tells = self.description.kinds.iter().any(|kind| {
                let mut ends = kind.ends.iter();
                ends.any(|end| self.telling.contains(end.end.as_str()) && end.label == fact.label)
            });
            if tells {
                let values = fact.values.iter();
                values.for_each(|value| add(value.split(" (").next().unwrap_or(value)));
            }
        }
        Some(Word {
            item: item.item.to_string(),
            title,
            listed: listed.into_iter().collect(),
        })
    }
}

fn answer<T: DeserializeOwned>(plugin: &CompiledPlugin, call: &str, input: Value) -> Result<T> {
    let answer = plugin.invoke(call, input).map_err(|e| e.to_string())?;
    serde_json::from_value(answer).map_err(|error| format!("{call}: {error}"))
}

impl From<Found> for Piece {
    fn from(found: Found) -> Self {
        let place = |(from, to): (u32, u32)| (from as usize, to as usize);
        Self {
            places: found.places.into_iter().map(place).collect(),
            items: found.items.iter().map(|one| one.item.to_string()).collect(),
            content: found.content,
            of: found.of.iter().map(|&part| part as usize).collect(),
        }
    }
}

impl Language for Host {
    fn read(&self, text: &str) -> Result<Vec<Piece>> {
        let input = json!({"content": [{"ch": self.channel, "v": text}]});
        let request: ReadRequest =
            serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        let mut page: ReadPage = answer(&self.plugin, "read", input)?;
        page.check(&self.description, &request)
            .map_err(|error| error.to_string())?;
        Ok(page.found.remove(0).into_iter().map(Piece::from).collect())
    }

    fn words(&self, items: &[String]) -> Result<Vec<Word>> {
        let mut words = Vec::new();
        let (mut at, mut size) = (0, ITEMS_IN_A_CALL);
        while at < items.len() {
            let some = &items[at..items.len().min(at + size)];
            let asked = self.links(json!({"of": "items", "items": some, "seen": []}));
            match asked {
                // The package stops before an item that no longer fits.
                Ok(page) if !page.items.is_empty() => {
                    at += page.items.len().min(some.len());
                    words.extend(page.items.into_iter().filter_map(|item| self.word(item)));
                    size = ITEMS_IN_A_CALL;
                }
                _ if some.len() > 1 => size = 1,
                _ => at += 1,
            }
        }
        Ok(words)
    }

    fn around(&self, item: &str) -> Result<Vec<Word>> {
        let page = self.links(json!({"of": "around", "item": item, "after": null}))?;
        let words = page.items.into_iter();
        Ok(words.filter_map(|item| self.word(item)).collect())
    }
}
