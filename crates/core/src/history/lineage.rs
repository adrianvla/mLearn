//! Names a package says mean exactly the same, across its releases.
use std::collections::BTreeMap;

/// Events keep the name they were saved with. A renamed or merged link is read under
/// all of its names; a split link is not listed, so its halves start untracked.
#[derive(Clone, Debug)]
pub struct Lineage<N> {
    towards: BTreeMap<N, N>,
}

impl<N> Default for Lineage<N> {
    fn default() -> Self {
        Self {
            towards: BTreeMap::new(),
        }
    }
}

impl<N: Clone + Ord> Lineage<N> {
    /// Each pair is two names for the same thing, in any order.
    pub fn new(pairs: impl IntoIterator<Item = (N, N)>) -> Self {
        let mut lineage = Self::default();
        for (one, other) in pairs {
            let (one, other) = (lineage.same(&one).clone(), lineage.same(&other).clone());
            if one != other {
                let (first, second) = if one < other {
                    (one, other)
                } else {
                    (other, one)
                };
                lineage.towards.insert(second, first);
            }
        }
        lineage
    }

    /// One name standing for all of them.
    pub fn same<'a>(&'a self, name: &'a N) -> &'a N {
        let mut name = name;
        while let Some(next) = self.towards.get(name) {
            name = next;
        }
        name
    }

    pub fn is_same(&self, one: &N, other: &N) -> bool {
        self.same(one) == self.same(other)
    }

    /// Every name for the same thing, itself included.
    pub fn names(&self, name: &N) -> Vec<N> {
        let first = self.same(name);
        let others = self
            .towards
            .keys()
            .filter(|other| self.same(other) == first);
        std::iter::once(first).chain(others).cloned().collect()
    }
}
