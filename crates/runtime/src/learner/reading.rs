//! Asks the packages about every candidate, a few at a time, so that nobody waits long behind it.
use super::questions::{
    Askable, Language, Near, Packages, Subject, Told, asked, item_of, key, language, near,
    package_of, question, releases, work,
};
use crate::{
    Installed, exchange_write::now_ms, execution::Failure, guest_gate::GuestGate, items::Met,
    review::storage_failure,
};
use mlearn_core::{
    history::{Dot, LinkEnd},
    package::Item,
};
use mlearn_storage::{BrainCache, Candidate, Planned, ProfileStore};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, OnceLock},
};

/// As many items as one lookup in `items` answers at once.
const TOGETHER: usize = 8;

struct Entry {
    key: String,
    stamp: String,
    candidate: Candidate,
    /// Otherwise it was answered once and is only known for its neighbours.
    may_be_asked: bool,
}

/// Everything one step needs.
pub(super) struct Source<'a> {
    pub store: &'a ProfileStore,
    pub cache: &'a BrainCache,
    pub packages: &'a Packages,
    pub gate: &'a GuestGate,
}

/// The list of candidates, and how far the packages were asked about it.
pub(super) struct Reading {
    pub mark: i64,
    list: Vec<Entry>,
    /// How many of the first in it may be asked whatever the plans want.
    own: usize,
    planned: Vec<Planned>,
    first: HashMap<LinkEnd, LinkEnd>,
    languages: BTreeMap<String, Arc<Language>>,
    releases: BTreeMap<String, String>,
    missing: Option<String>,
    subjects: HashMap<String, Arc<Subject>>,
    /// How far in the list the questions and the neighbours are known.
    told: usize,
    near: usize,
}

/// An answer that says something about the package and not about this moment.
fn is_final(error: &Failure) -> bool {
    !matches!(error, Failure::Busy | Failure::Cancelled)
}

/// Several items by the names asked for. One the package does not know is left out.
fn items(package: &Installed, names: &[&str]) -> Result<HashMap<String, Arc<Item>>, Failure> {
    let work = work(package);
    let look_up = |names: &[&str]| -> Result<Vec<Arc<Item>>, Failure> {
        let met = names.iter().map(|name| {
            Ok(Met {
                item: Dot::parse(name).map_err(|error| Failure::Operation(error.to_string()))?,
                seen: Vec::new(),
                hints: Vec::new(),
            })
        });
        work.items(&met.collect::<Result<Vec<_>, Failure>>()?)
    };
    let mut found = HashMap::new();
    match look_up(names) {
        Ok(items) => found.extend(names.iter().map(|name| (*name).to_owned()).zip(items)),
        Err(error) if is_final(&error) => {
            for name in names {
                match look_up(&[*name]) {
                    Ok(items) => found.extend(items.into_iter().map(|item| ((*name).into(), item))),
                    Err(error) if is_final(&error) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Err(error) => return Err(error),
    }
    Ok(found)
}

fn languages(
    source: &Source<'_>,
    releases: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Arc<Language>>, Failure> {
    let mut found = BTreeMap::new();
    for (id, package) in source.packages {
        let release = &releases[id];
        let known = source.cache.get("language", id, release);
        if let Some(known) = known.map_err(storage_failure)? {
            found.insert(id.clone(), Arc::new(known));
            continue;
        }
        let description = {
            let _slot = source.gate.lock_behind()?;
            work(package).language()
        };
        match description {
            Ok(description) => {
                let told = language(id, &description);
                let kept = source.cache.put("language", id, release, &told);
                kept.map_err(storage_failure)?;
                found.insert(id.clone(), Arc::new(told));
            }
            // A broken package does not take the others with it.
            Err(error) if is_final(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

impl Reading {
    /// Lists what may be asked now. What `before` was told already is not asked again.
    pub fn new(source: &Source<'_>, before: Option<Self>) -> Result<Self, Failure> {
        let store = source.store;
        let mark = store.candidate_mark().map_err(storage_failure)?;
        // A plan whose day has passed counts as no plan.
        let mut planned = store.planned().map_err(storage_failure)?;
        let now = now_ms();
        planned.retain(|plan| plan.by.is_none_or(|by| by > now));
        let mut candidates = store.candidates().map_err(storage_failure)?;
        let mut listed: BTreeSet<(String, String)> = candidates
            .iter()
            .filter_map(|one| Some((package_of(one).to_owned(), item_of(one)?.to_owned())))
            .collect();
        let without_plans = candidates.len();
        for plan in &planned {
            for target in &plan.targets {
                if listed.insert((plan.package_id.clone(), target.clone())) {
                    candidates.push(Candidate::Item {
                        package_id: plan.package_id.clone(),
                        target_id: target.clone(),
                    });
                }
            }
        }
        // How links lead to each other is learned from everything that was answered, so it must not
        // change when the learner takes something out of Review.
        let asked = candidates.len();
        for (package_id, target_id) in store.answered_items().map_err(storage_failure)? {
            if listed.insert((package_id.clone(), target_id.clone())) {
                candidates.push(Candidate::Item {
                    package_id,
                    target_id,
                });
            }
        }
        let releases = releases(source.packages)?;
        let mut missing = None;
        let mut list = Vec::with_capacity(candidates.len());
        let mut own = 0;
        for (at, candidate) in candidates.into_iter().enumerate() {
            let may_be_asked = at < asked;
            let id = package_of(&candidate);
            let Some(release) = releases.get(id) else {
                if may_be_asked {
                    missing.get_or_insert_with(|| id.to_owned());
                }
                continue;
            };
            let stamp = match &candidate {
                Candidate::Card {
                    revision,
                    is_waiting,
                    ..
                } => format!("{release} {revision}{}", if *is_waiting { " waiting" } else { "" }),
                Candidate::Item { .. } if may_be_asked => release.clone(),
                Candidate::Item { .. } => format!("{release} not asked"),
            };
            own += usize::from(at < without_plans);
            list.push(Entry {
                key: key(&candidate),
                stamp,
                candidate,
                may_be_asked,
            });
        }
        let (_, history) = store.history_after(0, 1).map_err(storage_failure)?;
        let languages = if list.is_empty() && history.is_empty() {
            BTreeMap::new()
        } else {
            languages(source, &releases)?
        };
        let mut known = before.map_or_else(HashMap::new, |before| before.subjects);
        let subjects = list.iter().filter_map(|entry| {
            let known = known.remove(&entry.key)?;
            (known.stamp == entry.stamp).then(|| (entry.key.clone(), known))
        });
        let subjects = subjects.collect();
        Ok(Self {
            mark,
            list,
            own,
            planned,
            first: store.renamed_links().into_iter().collect(),
            languages,
            releases,
            missing,
            subjects,
            told: 0,
            near: 0,
        })
    }

    /// Its package makes other questions of these by now, so it is asked again.
    pub fn forget(&mut self, source: &Source<'_>, keys: &[String]) -> Result<(), Failure> {
        for key in keys {
            let forgotten = source.cache.forget("subject", key);
            forgotten.map_err(storage_failure)?;
            self.subjects.remove(key);
        }
        self.told = 0;
        self.near = 0;
        Ok(())
    }

    pub fn is_about(&self, packages: &Packages) -> Result<bool, Failure> {
        Ok(self.releases == releases(packages)?)
    }

    /// When the first of its plans passes.
    pub fn until(&self) -> Option<i64> {
        self.planned.iter().filter_map(|plan| plan.by).min()
    }

    pub fn told(&self) -> usize {
        self.told
    }

    pub fn is_told(&self) -> bool {
        self.told == self.list.len()
    }

    pub fn is_near(&self) -> bool {
        self.near == self.list.len()
    }

    /// Learns the questions about the next candidates. At most `most` are new to the packages.
    pub fn tell(&mut self, source: &Source<'_>, most: usize) -> Result<(), Failure> {
        let mut new: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut count = 0;
        while self.told < self.list.len() && count < most {
            let entry = &self.list[self.told];
            if !entry.may_be_asked {
                self.keep(source, self.told, Told::default())?;
            } else if !self.subjects.contains_key(&entry.key) {
                let told = source.cache.get("subject", &entry.key, &entry.stamp);
                match told.map_err(storage_failure)? {
                    Some(told) => self.keep(source, self.told, told)?,
                    None => {
                        let id = package_of(&entry.candidate).to_owned();
                        new.entry(id).or_default().push(self.told);
                        count += 1;
                    }
                }
            }
            self.told += 1;
        }
        for (id, places) in new {
            for places in places.chunks(TOGETHER) {
                self.ask(source, &id, places)?;
            }
        }
        Ok(())
    }

    fn ask(&mut self, source: &Source<'_>, id: &str, places: &[usize]) -> Result<(), Failure> {
        let package = &source.packages[id];
        let names = places.iter();
        let names = names.filter_map(|&at| item_of(&self.list[at].candidate));
        let names: Vec<&str> = names.collect::<BTreeSet<_>>().into_iter().collect();
        let found = if names.is_empty() {
            HashMap::new()
        } else {
            let _slot = source.gate.lock_behind()?;
            items(package, &names)?
        };
        for &at in places {
            let entry = &self.list[at];
            let item = item_of(&entry.candidate).and_then(|name| found.get(name));
            let mut told = Told {
                questions: Vec::new(),
                share: item
                    .and_then(|item| item.per_million)
                    .map(|times| times / 1_000_000.0),
            };
            if item.is_none_or(|item| !item.not_studied) {
                let _slot = source.gate.lock_behind()?;
                match asked(source.store, package, &entry.candidate) {
                    Ok(asked) => {
                        told.questions = asked.iter().map(|one| question(id, one)).collect();
                    }
                    // What its package cannot ask about does not hold up the others.
                    Err(error) if is_final(&error) => {}
                    Err(error) => return Err(error),
                }
            }
            let kept = source.cache.put("subject", &entry.key, &entry.stamp, &told);
            kept.map_err(storage_failure)?;
            self.keep(source, at, told)?;
        }
        Ok(())
    }

    fn keep(&mut self, source: &Source<'_>, at: usize, told: Told) -> Result<(), Failure> {
        let entry = &self.list[at];
        let near = match item_of(&entry.candidate) {
            Some(item) => {
                let id = package_of(&entry.candidate);
                let known = source
                    .cache
                    .get("near", &format!("{id} {item}"), &self.releases[id]);
                known.map_err(storage_failure)?
            }
            None => Some(Near::default()),
        };
        let subject = Subject {
            candidate: entry.candidate.clone(),
            stamp: entry.stamp.clone(),
            told,
            near: near.map_or_else(OnceLock::new, OnceLock::from),
        };
        self.subjects.insert(entry.key.clone(), Arc::new(subject));
        Ok(())
    }

    /// Learns the neighbours of the next candidates, at most `most` of them from the packages.
    pub fn look_around(&mut self, source: &Source<'_>, most: usize) -> Result<(), Failure> {
        let mut count = 0;
        while self.near < self.list.len() && count < most {
            let subject = &self.subjects[&self.list[self.near].key];
            if let (None, Some(item)) = (subject.near.get(), item_of(&subject.candidate)) {
                let id = package_of(&subject.candidate);
                let found = {
                    let _slot = source.gate.lock_behind()?;
                    near(&source.packages[id], item)
                };
                let found = match found {
                    Ok(found) => found,
                    Err(error) if is_final(&error) => Near::default(),
                    Err(error) => return Err(error),
                };
                let name = format!("{id} {item}");
                let kept = source.cache.put("near", &name, &self.releases[id], &found);
                kept.map_err(storage_failure)?;
                subject.near.get_or_init(|| found);
                count += 1;
            }
            self.near += 1;
        }
        Ok(())
    }

    /// Everything that is known so far. `before` says what could win until all is compared again.
    pub fn askable(&self, before: &Askable) -> Askable {
        let subjects = self.list[..self.told].iter();
        let subjects = subjects.map(|entry| self.subjects[&entry.key].clone());
        let askable = Askable {
            mark: self.mark,
            until: self.until(),
            subjects: subjects.collect(),
            own: self.own.min(self.told),
            first: self.first.clone(),
            languages: self.languages.clone(),
            releases: self.releases.clone(),
            is_partial: !self.is_told(),
            is_near: self.is_near(),
            missing: self.missing.clone(),
            ..Askable::default()
        };
        askable.complete(&self.planned, before)
    }
}
