//! Items of a language package that were just looked up. A page asks for the same items again and
//! again, for its colours, its questions and the Inspector. The store goes with its package.
use crate::{Runtime, execution::Failure, guest::LanguageWork, ocr_package::OcrPackageProfile};
use mlearn_core::{
    history::{Dot, Link, LinkEnd},
    package::{Description, Item, LinksRequest},
};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

pub(super) const OCR_PROFILE: &str = "image.ocr.profile.v1";
const KEPT: usize = 2_048;
/// As many as the packages answer in one call. A shorter answer is continued.
const AT_ONCE: usize = 8;
/// The client refuses a word of a text with more, so no text gives more.
const MAX_NOTICED: usize = 16;
/// A hint names its item, which has up to 512 bytes, and says something about it.
const MAX_HINT_BYTES: usize = 1_024;

/// An item as it was met: in this form and with this sound, and what its package noticed there.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct Met {
    pub item: Dot,
    pub seen: Vec<Dot>,
    pub hints: Vec<String>,
}

impl Met {
    /// A word that arrives from outside the core. Its `Dot`s bound their own length when they are parsed.
    pub(super) fn from_outside(
        item: Dot,
        seen: Vec<Dot>,
        hints: Vec<String>,
    ) -> Result<Self, Failure> {
        if seen.len() > MAX_NOTICED
            || hints.len() > MAX_NOTICED
            || hints.iter().any(|hint| hint.len() > MAX_HINT_BYTES)
        {
            return Err(Failure::Operation(
                "A word came with more than a text can tell about it".into(),
            ));
        }
        Ok(Self { item, seen, hints })
    }
}

#[derive(Default)]
struct Kept {
    items: HashMap<Met, Arc<Item>>,
    order: VecDeque<Met>,
}

#[derive(Default)]
pub(super) struct Items {
    language: OnceLock<Arc<Description>>,
    recognition: OnceLock<OcrPackageProfile>,
    kept: Mutex<Kept>,
    /// Older names of links that the store has not heard of yet.
    older: Mutex<BTreeSet<(LinkEnd, LinkEnd)>>,
}

impl Items {
    pub(super) fn recognition(&self) -> Option<&OcrPackageProfile> {
        self.recognition.get()
    }

    fn kept(&self) -> Result<MutexGuard<'_, Kept>, Failure> {
        self.kept
            .lock()
            .map_err(|_| Failure::Operation("Looked-up words lock poisoned".into()))
    }

    fn older(&self) -> Result<MutexGuard<'_, BTreeSet<(LinkEnd, LinkEnd)>>, Failure> {
        self.older
            .lock()
            .map_err(|_| Failure::Operation("Older names lock poisoned".into()))
    }

    /// Notes under which older names the history of these items may be.
    pub(super) fn renamed(&self, items: &[Item]) -> Result<(), Failure> {
        let links = items.iter().flat_map(|item| &item.links);
        for link in links.filter(|link| !link.same_as.is_empty()) {
            let mut older = self.older()?;
            for (old, end) in link
                .same_as
                .iter()
                .flat_map(|old| link.ends.keys().map(move |end| (old, end)))
            {
                let named = |link: &Link| LinkEnd {
                    link: link.clone(),
                    end: end.clone(),
                };
                older.insert((named(old), named(&link.link)));
            }
        }
        Ok(())
    }

    /// What the package said about its language. Every item here came after it.
    pub(super) fn described(&self) -> Result<&Description, Failure> {
        let language = self.language.get().map(AsRef::as_ref);
        language.ok_or_else(|| Failure::Operation("This language was not read yet".into()))
    }

    /// An item that was looked up a moment ago, without asking the package again.
    pub(super) fn at_hand(&self, met: &Met) -> Option<Arc<Item>> {
        self.kept().ok()?.items.get(met).cloned()
    }

    fn keep(&self, met: Met, item: Arc<Item>) -> Result<(), Failure> {
        let mut kept = self.kept()?;
        if kept.items.insert(met.clone(), item).is_none() {
            kept.order.push_back(met);
        }
        if kept.items.len() > KEPT
            && let Some(oldest) = kept.order.pop_front()
        {
            kept.items.remove(&oldest);
        }
        Ok(())
    }
}

impl Runtime {
    /// Before a state is read: the packages may have told older names of the links it is about.
    pub(super) fn learn_names(&mut self) -> Result<(), Failure> {
        for package in self.installed.values() {
            let older = std::mem::take(&mut *package.items.older()?);
            let pairs: Vec<_> = older.into_iter().collect();
            self.store
                .same_links(&pairs)
                .map_err(|error| Failure::Operation(error.to_string()))?;
        }
        Ok(())
    }
}

impl LanguageWork {
    pub(super) fn language(&self) -> Result<Arc<Description>, Failure> {
        let items = &self.package.items;
        if let Some(language) = items.language.get() {
            return Ok(language.clone());
        }
        let language = Arc::new(self.describe()?);
        Ok(items.language.get_or_init(|| language).clone())
    }

    /// What the package reads text in pictures with.
    pub(super) fn recognition(&self) -> Result<&OcrPackageProfile, Failure> {
        let kept = &self.package.items.recognition;
        if let Some(profile) = kept.get() {
            return Ok(profile);
        }
        let profile = self.invoke(OCR_PROFILE, serde_json::json!({}))?;
        let profile = serde_json::from_value(profile)
            .map_err(|error| Failure::Operation(error.to_string()))?;
        Ok(kept.get_or_init(|| profile))
    }

    /// One item by the name a material or a list has for it.
    pub(super) fn item(&self, name: &str) -> Result<Arc<Item>, Failure> {
        let item = Dot::parse(name).map_err(|error| Failure::Operation(error.to_string()))?;
        let met = Met {
            item,
            seen: Vec::new(),
            hints: Vec::new(),
        };
        Ok(self.items(&[met])?.remove(0))
    }

    /// Each item with its links, in the same order. An item the package does not have is an error.
    pub(super) fn items(&self, met: &[Met]) -> Result<Vec<Arc<Item>>, Failure> {
        let store = &self.package.items;
        let mut found = HashMap::with_capacity(met.len());
        let mut missing = Vec::new();
        {
            let kept = store.kept()?;
            for met in met.iter().collect::<BTreeSet<_>>() {
                match kept.items.get(met) {
                    Some(item) => drop(found.insert(met, item.clone())),
                    None => missing.push(met),
                }
            }
        }
        let language = self.language()?;
        let mut rest = missing.as_slice();
        while !rest.is_empty() {
            self.cancellation.check()?;
            // One item is asked for once in a call, so that what was seen of it stays its own.
            let mut names = BTreeSet::new();
            let alone = rest.iter().take_while(|met| names.insert(&met.item));
            let now = &rest[..alone.take(AT_ONCE).count()];
            let seen: BTreeSet<_> = now.iter().flat_map(|met| &met.seen).cloned().collect();
            let request = LinksRequest::Items {
                items: now.iter().map(|met| met.item.clone()).collect(),
                seen: seen.into_iter().collect(),
                hints: now.iter().flat_map(|met| &met.hints).cloned().collect(),
            };
            let page = self.links(&language, &request)?;
            let answered = page.items.len();
            let in_order = now
                .iter()
                .zip(&page.items)
                .all(|(met, item)| met.item == item.item);
            if answered == 0 || answered > now.len() || !in_order {
                return Err(Failure::Operation(
                    "The language package answered about other items".into(),
                ));
            }
            for (met, mut item) in now.iter().zip(page.items) {
                let is_meaning = |dot: &&Dot| item.senses.iter().any(|sense| sense.dot == **dot);
                if let Some(meaning) = met.seen.iter().find(is_meaning) {
                    item.main = item.meant_by(meaning, &language);
                }
                let item = Arc::new(item);
                store.keep((*met).clone(), item.clone())?;
                found.insert(met, item);
            }
            rest = &rest[answered..];
        }
        met.iter()
            .map(|met| {
                found
                    .get(met)
                    .cloned()
                    .ok_or_else(|| Failure::Operation("A looked-up word is missing".into()))
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{BundledPackage, Runtime, execution::Cancellation, guest::LanguageAction};
    use mlearn_language_host::CodePolicy;
    use sha2::Digest;

    pub(crate) fn tide_plugin() -> BundledPackage {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = root.join("target/wasm32-unknown-unknown/release/mlearn_example_tide.wasm");
        let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
        let manifest = serde_json::json!({
            "id": "example.tide", "version": "1", "abiVersion": 9, "assets": {},
            "capabilities": ["describe", "links", "read", "ask", "check"],
            "code": {"path": "tide.wasm", "byteLength": code.len(),
                "sha256": format!("{:x}", sha2::Sha256::digest(&code))},
        });
        BundledPackage {
            manifest: serde_json::from_value(manifest).expect("a manifest"),
            code,
            assets: std::collections::BTreeMap::new(),
        }
    }

    fn tide() -> (tempfile::TempDir, LanguageWork) {
        let plugin = tide_plugin();
        let folder = tempfile::tempdir().expect("a folder");
        let runtime = Runtime::open(folder.path(), CodePolicy::MobileBundled, None, vec![plugin])
            .expect("a profile");
        let work = LanguageWork {
            package: runtime.installed["example.tide"].clone(),
            cancellation: Cancellation::durable(),
            action: LanguageAction::Describe,
        };
        (folder, work)
    }

    fn met(sign: &str) -> Met {
        Met {
            item: Dot::parse(&format!("tide:sign/{sign}")).expect("a sign"),
            seen: Vec::new(),
            hints: Vec::new(),
        }
    }

    #[test]
    fn a_word_is_looked_up_once_and_comes_back_in_the_order_asked() {
        let (_folder, work) = tide();
        let asked = [met("wave"), met("boat"), met("wave")];
        let first = work.items(&asked).expect("signs");
        let names: Vec<_> = first.iter().map(|item| item.item.as_str()).collect();
        assert_eq!(
            names,
            ["tide:sign/wave", "tide:sign/boat", "tide:sign/wave"]
        );
        let again = work.items(&asked[..1]).expect("the same sign");
        assert!(Arc::ptr_eq(&first[0], &again[0]));
        assert!(work.items(&[met("mountain")]).is_err());
    }

    #[test]
    fn the_store_never_grows_past_its_limit() {
        let (_folder, work) = tide();
        let item = work.items(&[met("wave")]).expect("a sign").remove(0);
        let items = &work.package.items;
        for number in 0..KEPT + 10 {
            items
                .keep(met(&number.to_string()), item.clone())
                .expect("kept");
        }
        let kept = items.kept().expect("the store");
        assert_eq!((kept.items.len(), kept.order.len()), (KEPT, KEPT));
        assert!(
            !kept.items.contains_key(&met("wave")),
            "the oldest goes first"
        );
    }
}
