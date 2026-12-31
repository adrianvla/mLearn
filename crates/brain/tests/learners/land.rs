//! What the made-up package says: things, their links, inferences and confusions.
//! What it claims is the same in every world; how much of it is true is not.
use mlearn_brain::{AbilityFacts, Confusion, Inference, Map};
use mlearn_core::history::{Dot, LinkEnd, Shown};
use std::collections::HashMap;

/// One link as the learners use it.
pub struct Spot {
    pub link: LinkEnd,
    pub kind: usize,
    pub thing: usize,
    /// What the right answer looks like.
    pub shown: Shown,
    /// Inferences to it: the kind of inference and what it needs.
    pub inferences: Vec<(String, Vec<usize>)>,
}

pub struct Land {
    pub map: Map,
    pub spots: Vec<Spot>,
    pub kinds: Vec<String>,
    /// The links of each thing, in the order people usually meet things.
    pub things: Vec<Vec<usize>>,
    /// Positions of rules, which are only needed together with something else.
    pub rules: Vec<usize>,
    pub confusions: HashMap<usize, usize>,
    /// Links that had another name in an earlier release.
    pub old: HashMap<usize, LinkEnd>,
    index: HashMap<LinkEnd, usize>,
}

/// Link, asked end, kind, channel of the answer.
type Shape = (&'static str, &'static str, &'static str, &'static str);
const WORD: [Shape; 4] = [
    ("ear", "sense", "heard", "text"),
    ("ear", "sound", "said", "sound"),
    ("page", "sense", "read", "text"),
    ("voice", "sound", "voiced", "sound"),
];
const PIECE: [Shape; 1] = [("shape", "sense", "piece", "text")];
const RULE: [Shape; 1] = [("rule", "use", "rule", "text")];
const SIGN: [Shape; 5] = [
    ("whole", "sense", "watched", "picture"),
    ("whole", "sign", "signed", "body"),
    ("hand", "form", "hand", "hands"),
    ("spot", "place", "spot", "body"),
    ("brow", "mark", "brow", "face"),
];

pub fn end(text: &str) -> LinkEnd {
    LinkEnd::parse(text).expect("a made-up name is a name")
}

pub fn dot(text: &str) -> Dot {
    Dot::parse(text).expect("a made-up name is a name")
}

impl Land {
    /// Words with four links each, pieces they are built from, and a few rules.
    pub fn spoken(words: usize) -> Self {
        let mut land = Self::empty();
        for word in 0..words {
            if word % 4 == 0 {
                land.add(&format!("p{}", word / 4), &PIECE, word, words);
            }
            if word % 15 == 7 {
                let rule = land.add(&format!("r{}", word / 15), &RULE, word, words);
                land.rules.push(rule);
            }
            land.add(&format!("t{word}"), &WORD, word, words);
        }
        for word in 0..words {
            let name = |link: &str| format!("t{word}/{link}");
            let page = name("page>sense");
            land.inference(
                &page,
                &[name("voice>sound"), name("ear>sense")],
                "through",
                Some(0.6),
            );
            let pieces = words.div_ceil(4);
            let (one, other) = (word % pieces, (word * 7 + 3) % pieces);
            if word % 3 != 0 && one != other {
                let from = [
                    format!("p{one}/shape>sense"),
                    format!("p{other}/shape>sense"),
                ];
                land.inference(&page, &from, "built", Some(0.4));
            }
            if word % 5 == 1 {
                let related = format!("t{}/ear>sense", word - 1);
                let claim = (word % 2 == 0).then_some(0.3);
                land.inference(&name("ear>sense"), &[related], "akin", claim);
            }
            if word % 10 == 9 {
                land.confusion(&format!("t{}/ear>sense", word - 1), &name("ear>sense"));
            }
        }
        for word in (3..words).step_by(20) {
            land.rename(
                &format!("t{word}/ear>sense"),
                &format!("t{word}/first>sense"),
            );
        }
        land
    }

    /// A signed language: nothing is written or heard, and several things happen at once.
    pub fn signed(signs: usize) -> Self {
        let mut land = Self::empty();
        for sign in 0..signs {
            land.add(&format!("s{sign}"), &SIGN, sign, signs);
        }
        for sign in 0..signs {
            let name = |link: &str| format!("s{sign}/{link}");
            let parts = [name("hand>form"), name("spot>place"), name("brow>mark")];
            land.inference(&name("whole>sign"), &parts, "parts", Some(0.5));
            if sign % 10 == 9 {
                land.confusion(&format!("s{}/whole>sense", sign - 1), &name("whole>sense"));
            }
        }
        land
    }

    fn empty() -> Self {
        Self {
            map: Map::default(),
            spots: Vec::new(),
            kinds: Vec::new(),
            things: Vec::new(),
            rules: Vec::new(),
            confusions: HashMap::new(),
            old: HashMap::new(),
            index: HashMap::new(),
        }
    }

    /// Adds a thing and returns the position of its first link.
    fn add(&mut self, name: &str, shapes: &[Shape], rank: usize, of: usize) -> usize {
        let first = self.spots.len();
        for &(link, asked, kind, channel) in shapes {
            let link = end(&format!("{name}/{link}>{asked}"));
            let kind_at = self.kinds.iter().position(|known| known == kind);
            let kind_at = kind_at.unwrap_or_else(|| {
                self.kinds.push(kind.to_owned());
                self.kinds.len() - 1
            });
            let ability = AbilityFacts {
                kind: kind.to_owned(),
                about: dot(name),
                rank: Some(rank as f64 / of as f64),
                frequency: None,
            };
            self.map.links.insert(link.clone(), ability);
            self.index.insert(link.clone(), self.spots.len());
            self.spots.push(Spot {
                link,
                kind: kind_at,
                thing: self.things.len(),
                shown: Shown {
                    ch: channel.to_owned(),
                    v: format!("{name}.{asked}"),
                    span: None,
                    writing: None,
                },
                inferences: Vec::new(),
            });
        }
        self.things.push((first..self.spots.len()).collect());
        first
    }

    fn inference(&mut self, to: &str, from: &[String], kind: &str, helps: Option<f64>) {
        let from: Vec<LinkEnd> = from.iter().map(|name| end(name)).collect();
        let needs = from.iter().map(|link| self.index[link]).collect();
        let to = end(to);
        let at = self.index[&to];
        self.spots[at].inferences.push((kind.to_owned(), needs));
        self.map.inferences.push(Inference {
            to,
            from,
            kind: kind.to_owned(),
            helps,
        });
    }

    fn confusion(&mut self, one: &str, other: &str) {
        let (one, other) = (end(one), end(other));
        let (a, b) = (self.index[&one], self.index[&other]);
        self.confusions.insert(a, b);
        self.confusions.insert(b, a);
        self.map.confusions.push(Confusion {
            one,
            other,
            kind: "alike".to_owned(),
            confuses: Some(0.2),
        });
    }

    fn rename(&mut self, now: &str, before: &str) {
        let (now, before) = (end(now), end(before));
        let at = self.index[&now];
        self.index.insert(before.clone(), at);
        self.old.insert(at, before.clone());
        self.map.renamed.push((before, now));
    }

    pub fn find(&self, link: &LinkEnd) -> Option<usize> {
        self.index.get(link).copied()
    }

    /// Another link of the same kind, from another thing.
    pub fn neighbour(&self, spot: usize, step: usize) -> usize {
        let same = |&at: &usize| at != spot && self.spots[at].kind == self.spots[spot].kind;
        let count = self.spots.len();
        (0..count)
            .map(|on| (spot + step * 5 + on) % count)
            .find(same)
            .unwrap_or(spot)
    }
}
