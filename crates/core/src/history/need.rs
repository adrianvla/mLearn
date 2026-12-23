//! What a judged part took: one link, several together, or alternatives.
use super::{LinkUse, MAX_NEED_DEPTH, Refused};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Need {
    Link(LinkUse),
    All(All),
    Any(Any),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct All {
    pub all: Vec<Need>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Any {
    pub any: Vec<Need>,
}

impl Need {
    /// Every use of a link in it, in order.
    #[must_use]
    pub fn uses(&self) -> Vec<&LinkUse> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a LinkUse>) {
        match self {
            Self::Link(link) => out.push(link),
            Self::All(All { all: inner }) | Self::Any(Any { any: inner }) => {
                for need in inner {
                    need.collect(out);
                }
            }
        }
    }

    /// The links still proven once some were given away. Empty: nothing is left to prove.
    /// One satisfied alternative satisfies all of them.
    #[must_use]
    pub fn left(&self, given: &impl Fn(&LinkUse) -> bool) -> Vec<&LinkUse> {
        match self {
            Self::Link(link) if given(link) => Vec::new(),
            Self::Link(link) => vec![link],
            Self::All(All { all }) => all.iter().flat_map(|need| need.left(given)).collect(),
            Self::Any(Any { any }) => {
                let ways: Vec<_> = any.iter().map(|need| need.left(given)).collect();
                if ways.iter().any(Vec::is_empty) {
                    Vec::new()
                } else {
                    ways.concat()
                }
            }
        }
    }

    pub(super) fn check(&self) -> Result<(), Refused> {
        self.check_shape(0)?;
        let uses = self.uses();
        let distinct: BTreeSet<_> = uses.iter().collect();
        if distinct.len() != uses.len() {
            return Err(Refused::Rule("a link used twice needs numbered uses"));
        }
        let links: BTreeSet<_> = uses.iter().map(|link| &link.of).collect();
        let bare = |link: &&LinkUse| link.number.is_none();
        if links.len() != uses.len()
            && uses
                .iter()
                .filter(|link| bare(link))
                .any(|link| uses.iter().filter(|other| other.of == link.of).count() > 1)
        {
            return Err(Refused::Rule("every use of a link used twice is numbered"));
        }
        Ok(())
    }

    fn check_shape(&self, depth: usize) -> Result<(), Refused> {
        if depth > MAX_NEED_DEPTH {
            return Err(Refused::TooDeep);
        }
        match self {
            Self::Link(_) => Ok(()),
            Self::All(All { all: inner }) | Self::Any(Any { any: inner }) => {
                if inner.is_empty() {
                    return Err(Refused::Rule("a need names at least one link"));
                }
                inner
                    .iter()
                    .try_for_each(|need| need.check_shape(depth + 1))
            }
        }
    }
}
