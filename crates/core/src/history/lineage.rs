//! Names a package says mean exactly the same, across its releases.
use std::collections::BTreeMap;

/// Events keep the name they were saved with. A renamed or merged link is read under
/// all of its names; a split link is not listed, so its halves start untracked.
#[derive(Clone, Debug)]
pub struct Lineage<N> {
    /// Every listed name, with the smallest name of its group.
    first: BTreeMap<N, N>,
    groups: BTreeMap<N, Vec<N>>,
}

impl<N> Default for Lineage<N> {
    fn default() -> Self {
        Self {
            first: BTreeMap::new(),
            groups: BTreeMap::new(),
        }
    }
}

impl<N: Clone + Ord> Lineage<N> {
    /// Each pair is two names for the same thing, in any order.
    pub fn new(pairs: impl IntoIterator<Item = (N, N)>) -> Self {
        let mut lineage = Self::default();
        for (one, other) in pairs {
            lineage.join(&one, &other);
        }
        lineage
    }

    fn join(&mut self, one: &N, other: &N) {
        let (one, other) = (self.same(one).clone(), self.same(other).clone());
        if one == other {
            return;
        }
        let mut group = self.names(&one);
        group.extend(self.names(&other));
        group.sort();
        self.groups.remove(&one);
        self.groups.remove(&other);
        let first = one.min(other);
        for name in &group {
            self.first.insert(name.clone(), first.clone());
        }
        self.groups.insert(first, group);
    }

    /// One name standing for all of them.
    pub fn same<'a>(&'a self, name: &'a N) -> &'a N {
        self.first.get(name).unwrap_or(name)
    }

    pub fn is_same(&self, one: &N, other: &N) -> bool {
        self.same(one) == self.same(other)
    }

    /// Every name for the same thing, itself included.
    pub fn names(&self, name: &N) -> Vec<N> {
        let group = self.groups.get(self.same(name));
        group.cloned().unwrap_or_else(|| vec![name.clone()])
    }

    /// Every name that has another one.
    pub fn listed(&self) -> impl Iterator<Item = &N> {
        self.first.keys()
    }
}
