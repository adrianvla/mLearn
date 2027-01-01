//! One made-up person: what they carry in their head and what that does to an answer.
use super::{
    dice::Dice,
    land::Land,
    nature::Nature,
    world::{Bent, Contact, DAY, Mind, Trace, World},
};
use mlearn_brain::Ask;
use mlearn_core::history::{All, Any, LinkEnd, Need, Share};
use std::{collections::BTreeMap, rc::Rc};

pub type Gives = BTreeMap<LinkEnd, Share>;

pub struct Person {
    pub world: World,
    pub nature: Nature,
    pub land: Rc<Land>,
    pub dice: Dice,
    /// From this moment the second half of `nature` holds.
    turn: i64,
    traces: Vec<Trace>,
    /// Per kind: how many times something had to be learned.
    crowd: Vec<f64>,
}

/// One link of a need, at the moment it is asked.
pub struct Leaf {
    pub link: LinkEnd,
    pub at: Option<usize>,
    pub help: Option<Share>,
    pub remembers: f64,
    /// With whatever help there is, before any mix-up.
    pub manages: f64,
    pub mixes: Option<(usize, f64)>,
}

impl Leaf {
    fn chance(&self) -> f64 {
        self.manages * (1.0 - self.mixes.map_or(0.0, |(_, often)| often))
    }
}

/// Whether a need is met, given what was managed.
pub fn is_met(need: &Need, managed: &impl Fn(&LinkEnd) -> bool) -> bool {
    match need {
        Need::Link(link) => managed(&link.of),
        Need::All(All { all }) => all.iter().all(|need| is_met(need, managed)),
        Need::Any(Any { any }) => any.iter().any(|need| is_met(need, managed)),
    }
}

impl Person {
    pub fn new(
        world: World,
        mut nature: Nature,
        land: Rc<Land>,
        (youth, luck): (Dice, Dice),
        (birth, turn): (i64, i64),
    ) -> Self {
        for (kind, name) in land.kinds.iter().enumerate() {
            for (half, soon) in world.soon(name).into_iter().enumerate() {
                nature.bents[half][kind].soon = soon;
            }
        }
        let mut person = Self {
            world,
            turn,
            traces: vec![Trace::default(); land.spots.len()],
            crowd: vec![0.0; land.kinds.len()],
            nature,
            land,
            dice: youth,
        };
        person.grow_up(birth);
        person.dice = luck;
        person
    }

    /// What was known before the first day was learned like everything else, only earlier.
    fn grow_up(&mut self, birth: i64) {
        for at in 0..self.traces.len() {
            let start = self.nature.start[self.land.spots[at].kind];
            if !self.dice.chance(start) {
                continue;
            }
            for before in [700, 400, 200, 100, 50, 20, 5] {
                self.contact(at, Contact::Managed, birth - before * DAY);
            }
        }
        self.crowd.fill(0.0);
    }

    fn bent(&self, at: usize, now: i64) -> Bent {
        self.nature.bents[usize::from(now >= self.turn)][self.land.spots[at].kind]
    }

    pub fn remembers(&self, at: usize, now: i64) -> f64 {
        let crowd = self.crowd[self.land.spots[at].kind];
        self.world
            .remembers(&self.traces[at], self.bent(at, now), crowd, now)
    }

    /// Only from what is remembered, never from what was itself worked out.
    fn works_out(&self, at: usize, now: i64) -> f64 {
        let wits = self.nature.wits[usize::from(now >= self.turn)];
        let fails: f64 = self.land.spots[at]
            .inferences
            .iter()
            .map(|(kind, from)| {
                let ready: f64 = from.iter().map(|&at| self.remembers(at, now)).product();
                1.0 - (self.world.inference(kind) * wits).min(0.95) * ready
            })
            .product();
        1.0 - fails
    }

    /// Remembered or worked out, before any mix-up.
    pub fn manages(&self, at: usize, now: i64) -> f64 {
        let remembers = self.remembers(at, now);
        remembers + (1.0 - remembers) * self.works_out(at, now)
    }

    /// Both must have been met before they can be taken for each other.
    fn mixes(&self, at: usize) -> Option<(usize, f64)> {
        let own = self.nature.mix_up.and_then(|(one, other, often)| match at {
            _ if at == one => Some((other, often)),
            _ if at == other => Some((one, often)),
            _ => None,
        });
        let listed = || {
            Some((
                *self.land.confusions.get(&at)?,
                self.world.listed_confusion(),
            ))
        };
        own.or_else(listed)
            .filter(|&(other, often)| often > 0.0 && self.traces[other].seen)
    }

    pub fn mind(&self, link: &LinkEnd, now: i64) -> Option<Mind> {
        let at = self.land.find(link)?;
        let works_out = self.works_out(at, now);
        let kind = self.land.spots[at].kind;
        Some(self.traces[at].mind(kind, self.bent(at, now), works_out, now))
    }

    pub fn truth(&self, link: &LinkEnd, now: i64) -> f64 {
        self.land.find(link).map_or(0.0, |at| {
            let mixes = self.mixes(at).map_or(0.0, |(_, often)| often);
            self.manages(at, now) * (1.0 - mixes)
        })
    }

    /// Each different link of what is asked. A mix-up needs the other one to be possible.
    pub fn leaves(&self, ask: &Ask, gives: &Gives, now: i64) -> Vec<Leaf> {
        let mut leaves: Vec<Leaf> = Vec::new();
        for link in ask.need.uses() {
            if leaves.iter().any(|leaf| leaf.link == link.of) {
                continue;
            }
            let at = self.land.find(&link.of);
            let help = gives.get(&link.of).copied();
            let alone = at.map_or(0.0, |at| self.manages(at, now));
            let offered = |other: usize| {
                let of = |lure: &LinkEnd| self.land.find(lure) == Some(other);
                ask.options == 0 || ask.lures.iter().any(of)
            };
            leaves.push(Leaf {
                link: link.of.clone(),
                at,
                help,
                remembers: at.map_or(0.0, |at| self.remembers(at, now)),
                manages: match help {
                    Some(Share::All) => 1.0,
                    Some(Share::Part) => alone + (1.0 - alone) * self.nature.hint,
                    None => alone,
                },
                mixes: at
                    .filter(|_| help.is_none())
                    .and_then(|at| self.mixes(at))
                    .filter(|&(other, _)| offered(other)),
            });
        }
        leaves
    }

    /// The chance that a blind guess is right, once known wrong options are ruled out.
    pub fn guesses(&self, ask: &Ask, now: i64) -> f64 {
        if ask.options == 0 {
            return 0.0;
        }
        let known: f64 = ask
            .lures
            .iter()
            .filter_map(|lure| self.land.find(lure))
            .map(|at| self.manages(at, now) * self.nature.rules_out)
            .sum();
        1.0 / (f64::from(ask.options) - known).max(1.0)
    }

    /// The real chance that a checked answer is right.
    pub fn real(&self, ask: &Ask, now: i64) -> f64 {
        let given = mlearn_core::history::given_away(&ask.scaffolds).into_iter();
        let given = given.map(|(link, share)| (link.clone(), share)).collect();
        let leaves = self.leaves(ask, &given, now);
        let met = chance_met(&ask.need, &leaves);
        let mixed = match leaves.as_slice() {
            [only] => only.mixes.map_or(0.0, |(_, often)| often),
            _ => 0.0,
        };
        met + (1.0 - met - mixed) * self.guesses(ask, now)
    }

    pub fn contact(&mut self, at: usize, contact: Contact, now: i64) {
        let kind = self.land.spots[at].kind;
        if contact != Contact::Glimpse && self.remembers(at, now) < 0.5 {
            self.crowd[kind] += 1.0;
        }
        let bent = self.bent(at, now);
        let when = (self.crowd[kind], now);
        self.world
            .contact(&mut self.traces[at], bent, contact, when, &mut self.dice);
    }

    /// Lives where the language is used: everything comes by about once a month.
    pub fn live_abroad(&mut self, from: i64, to: i64) {
        for at in 0..self.traces.len() {
            let mut now = from;
            loop {
                now += (self.dice.between(8.0, 40.0) * DAY as f64) as i64;
                if now >= to {
                    break;
                }
                let managed = self.dice.chance(self.remembers(at, now));
                self.contact(
                    at,
                    if managed {
                        Contact::Managed
                    } else {
                        Contact::Shown
                    },
                    now,
                );
            }
        }
    }
}

/// Adds up every combination of managed and missed links.
fn chance_met(need: &Need, leaves: &[Leaf]) -> f64 {
    assert!(leaves.len() <= 12, "too many links in one question");
    (0..1_usize << leaves.len())
        .filter(|ways| {
            let managed = |link: &LinkEnd| {
                leaves
                    .iter()
                    .position(|leaf| leaf.link == *link)
                    .is_some_and(|at| ways >> at & 1 == 1)
            };
            is_met(need, &managed)
        })
        .map(|ways| {
            let each = leaves.iter().enumerate().map(|(at, leaf)| {
                if ways >> at & 1 == 1 {
                    leaf.chance()
                } else {
                    1.0 - leaf.chance()
                }
            });
            each.product::<f64>()
        })
        .sum()
}
