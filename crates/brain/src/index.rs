//! The package's names as small numbers, so that a long history stays quick to go through.
use crate::given::{Ask, Map};
use crate::math::{exp, ln};
use mlearn_core::history::{All, Any, Dot, Lineage, LinkEnd, LinkUse, Need, Share, given_away};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) type LinkId = usize;
/// A link nobody has named yet. It has no record and no kind. A second one in the same
/// question gets the number below.
pub(crate) const UNHEARD: LinkId = usize::MAX;

/// A need, with what help did to each of its links.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tree {
    Leaf { link: LinkId, help: Option<Share> },
    All(Vec<Tree>),
    Any(Vec<Tree>),
}

impl Tree {
    /// The chance that the need is met, from the chance of each link.
    pub fn met(&self, chance: &impl Fn(LinkId, Option<Share>) -> f64) -> f64 {
        match self {
            Self::Leaf { link, help } => chance(*link, *help),
            Self::All(all) => all.iter().map(|tree| tree.met(chance)).product(),
            Self::Any(any) => {
                let none: f64 = any.iter().map(|tree| 1.0 - tree.met(chance)).product();
                1.0 - none
            }
        }
    }

    /// Every link that still has something to prove, once each and in the order of the need.
    pub fn open(&self) -> Vec<LinkId> {
        let mut found = Vec::new();
        self.collect(&mut found);
        found
    }

    /// Every link that help gave away whole.
    pub fn given(&self) -> Vec<LinkId> {
        match self {
            Self::Leaf { link, help } => {
                let is_given = *help == Some(Share::All);
                is_given.then_some(*link).into_iter().collect()
            }
            Self::All(inner) | Self::Any(inner) => inner.iter().flat_map(Self::given).collect(),
        }
    }

    /// Whether help alone satisfies it.
    fn is_given(&self) -> bool {
        match self {
            Self::Leaf { help, .. } => *help == Some(Share::All),
            Self::All(inner) => inner.iter().all(Self::is_given),
            Self::Any(inner) => inner.iter().any(Self::is_given),
        }
    }

    fn collect(&self, found: &mut Vec<LinkId>) {
        match self {
            Self::Leaf {
                help: Some(Share::All),
                ..
            } => {}
            Self::Leaf { link, .. } if found.contains(link) => {}
            Self::Leaf { link, .. } => found.push(*link),
            Self::All(inner) => inner.iter().for_each(|tree| tree.collect(found)),
            // One alternative that was given away satisfies the need, and proves no other.
            Self::Any(_) if self.is_given() => {}
            Self::Any(inner) => inner.iter().for_each(|tree| tree.collect(found)),
        }
    }
}

pub(crate) struct Info {
    pub name: LinkEnd,
    /// Position in `Index::kinds`. The first one is for links the package does not list.
    pub kind: usize,
    pub about: Option<Dot>,
    pub rank: Option<f64>,
    pub frequency: Option<f64>,
    /// Positions in `Index::inferences`.
    pub inferences: Vec<usize>,
}

pub(crate) struct IndexedInference {
    pub kind: usize,
    pub from: Vec<LinkId>,
}

/// A kind of inference, with the package's starting strength where it gives one.
pub(crate) struct InferenceKind {
    pub name: String,
    pub helps: f64,
}

pub(crate) struct Index {
    pub names: Lineage<LinkEnd>,
    pub kinds: Vec<String>,
    pub inference_kinds: Vec<InferenceKind>,
    pub inferences: Vec<IndexedInference>,
    pub links: Vec<Info>,
    ids: HashMap<LinkEnd, LinkId>,
    /// How many links of each kind the package lists.
    alike: Vec<u32>,
    /// How often the usual link comes up, where the package says so for any.
    pub usual: Option<f64>,
}

impl Index {
    pub fn new(map: &Map) -> Self {
        let names = Lineage::new(map.renamed.iter().cloned());
        let kinds: BTreeSet<&str> = map.links.values().map(|link| link.kind.as_str()).collect();
        let kinds: Vec<String> = std::iter::once("")
            .chain(kinds.into_iter().filter(|kind| !kind.is_empty()))
            .map(str::to_owned)
            .collect();
        let mut index = Self {
            names,
            kinds,
            inference_kinds: inference_kinds(map),
            inferences: Vec::new(),
            links: Vec::new(),
            ids: HashMap::new(),
            alike: Vec::new(),
            usual: None,
        };
        index.alike = vec![0; index.kinds.len()];
        for (name, ability) in &map.links {
            let id = index.id(name);
            let kind = index.kinds.iter().position(|kind| *kind == ability.kind);
            let info = &mut index.links[id];
            info.kind = kind.unwrap_or(0);
            index.alike[info.kind] += 1;
            info.about = Some(ability.about.clone());
            info.rank = ability.rank.map(|rank| rank.clamp(0.0, 1.0));
            let is_share = |share: &f64| *share > 0.0 && *share <= 1.0;
            info.frequency = ability.frequency.filter(is_share);
        }
        index.usual = usual(&index.links);
        for inference in &map.inferences {
            let to = index.id(&inference.to);
            let from = inference.from.iter().map(|link| index.id(link)).collect();
            let kind = index
                .inference_kinds
                .iter()
                .position(|kind| kind.name == inference.kind);
            index.inferences.push(IndexedInference {
                kind: kind.unwrap_or(0),
                from,
            });
            index.links[to].inferences.push(index.inferences.len() - 1);
        }
        index
    }

    /// The number of a link, also of one the package does not list.
    pub fn id(&mut self, name: &LinkEnd) -> LinkId {
        let first = self.names.same(name);
        if let Some(id) = self.ids.get(first) {
            return *id;
        }
        let first = first.clone();
        self.links.push(Info {
            name: first.clone(),
            kind: 0,
            about: None,
            rank: None,
            frequency: None,
            inferences: Vec::new(),
        });
        self.ids.insert(first, self.links.len() - 1);
        self.links.len() - 1
    }

    /// How likely a wrong answer belongs to one certain other link of the same kind by luck.
    pub fn luck(&self, link: LinkId) -> f64 {
        let kind = self.links[link].kind;
        let others = self
            .alike
            .get(kind)
            .map_or(1, |count| count.saturating_sub(1));
        1.0 / f64::from(others.max(2))
    }

    pub fn find(&self, name: &LinkEnd) -> Option<LinkId> {
        self.ids.get(self.names.same(name)).copied()
    }

    pub fn tree(&self, ask: &Ask) -> Tree {
        let gives: BTreeMap<&LinkEnd, Share> = given_away(&ask.scaffolds)
            .into_iter()
            .map(|(link, share)| (self.names.same(link), share))
            .collect();
        self.grow(&ask.need, &gives, &self.unheard(ask))
    }

    /// The links of a question that nobody has named yet, once each.
    pub fn unheard(&self, ask: &Ask) -> Vec<LinkEnd> {
        let mut found: Vec<LinkEnd> = Vec::new();
        for LinkUse { of, .. } in ask.need.uses() {
            let first = self.names.same(of);
            if !self.ids.contains_key(first) && !found.contains(first) {
                found.push(first.clone());
            }
        }
        found
    }

    /// The name behind a number of `tree`.
    pub fn name<'a>(&'a self, link: LinkId, unheard: &'a [LinkEnd]) -> Option<&'a LinkEnd> {
        let known = self.links.get(link).map(|info| &info.name);
        known.or_else(|| unheard.get(UNHEARD - link))
    }

    fn grow(&self, need: &Need, gives: &BTreeMap<&LinkEnd, Share>, unheard: &[LinkEnd]) -> Tree {
        let inner = |list: &[Need]| {
            let each = list.iter();
            each.map(|need| self.grow(need, gives, unheard)).collect()
        };
        let number = |of: &LinkEnd| {
            let at = unheard.iter().position(|name| name == self.names.same(of));
            UNHEARD - at.unwrap_or(0)
        };
        match need {
            Need::Link(LinkUse { of, .. }) => Tree::Leaf {
                link: self.find(of).unwrap_or_else(|| number(of)),
                help: gives.get(self.names.same(of)).copied(),
            },
            Need::All(All { all }) => Tree::All(inner(all)),
            Need::Any(Any { any }) => Tree::Any(inner(any)),
        }
    }
}

/// Frequencies lie many times apart, so the usual one is the middle of their logarithms.
fn usual(links: &[Info]) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0.0);
    for share in links.iter().filter_map(|info| info.frequency) {
        sum += ln(share);
        count += 1.0;
    }
    (count > 0.0).then(|| exp(sum / count))
}

/// The starting strength of a kind is the average the package gives. Unknown counts as 0.
fn inference_kinds(map: &Map) -> Vec<InferenceKind> {
    let mut found: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for inference in &map.inferences {
        let (sum, count) = found.entry(&inference.kind).or_default();
        *sum += inference.helps.unwrap_or(0.0);
        *count += 1.0;
    }
    let kind = |(name, (sum, count)): (&str, (f64, f64))| InferenceKind {
        name: name.to_owned(),
        helps: sum / count,
    };
    found.into_iter().map(kind).collect()
}
