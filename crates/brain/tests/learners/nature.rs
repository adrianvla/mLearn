//! Who the ten learners are.
use super::{
    dice::Dice,
    land::Land,
    world::{Bent, World},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    /// Knows and learns words by ear. Nothing written sticks.
    Ear,
    /// Grew up hearing and saying it: that is old and firm. Reads little, but learns to.
    Heritage,
    /// Hovers everything on screen, known or not.
    HoversAll,
    /// Rates everything Known in 0.3 seconds, whatever is true. Now and then a question is checked.
    Rushed,
    /// The same person as `TwinOther`, with other luck.
    TwinOne,
    TwinOther,
    /// Halfway, forgetting becomes twice as fast and working things out starts to work.
    Changing,
    /// Studies, then does nothing at all for six months.
    Stopped,
    /// The same past as `Stopped`, then six months in the country, using it without mLearn.
    Abroad,
    /// Takes two links for each other in 55% of answers. The package does not list the pair,
    /// and being told the right answer does not cure it.
    MixedUp,
    /// Learns a signed language.
    Signer,
}

/// Everything about a person that is not memory or luck.
#[derive(Clone, Debug, PartialEq)]
pub struct Nature {
    /// Per kind of link, before and after the turn.
    pub bents: [Vec<Bent>; 2],
    /// How well this person works things out compared to others in the world, likewise.
    pub wits: [f64; 2],
    /// Per kind: the share known before the first day.
    pub start: Vec<f64>,
    /// Per kind: how often it is asked.
    pub interest: Vec<f64>,
    /// How far half a hint carries.
    pub hint: f64,
    /// How often a known wrong option is ruled out before guessing.
    pub rules_out: f64,
    /// The share of ordinary answers the learner rates alone.
    pub rates: f64,
    /// The chance to hover something known, and something unknown.
    pub hovers: (f64, f64),
    pub slow: f64,
    /// Two links taken for each other, and how often.
    pub mix_up: Option<(usize, usize, f64)>,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::Ear,
        Self::Heritage,
        Self::HoversAll,
        Self::Rushed,
        Self::TwinOne,
        Self::TwinOther,
        Self::Changing,
        Self::Stopped,
        Self::Abroad,
        Self::MixedUp,
        Self::Signer,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ear => "ear",
            Self::Heritage => "heritage",
            Self::HoversAll => "hovers all",
            Self::Rushed => "rushed",
            Self::TwinOne => "twin one",
            Self::TwinOther => "twin other",
            Self::Changing => "changing",
            Self::Stopped => "stopped",
            Self::Abroad => "abroad",
            Self::MixedUp => "mixed up",
            Self::Signer => "signer",
        }
    }

    /// Those who are the same person share this.
    pub fn person(self) -> &'static str {
        match self {
            Self::TwinOther => Self::TwinOne.name(),
            Self::Abroad => Self::Stopped.name(),
            _ => self.name(),
        }
    }

    pub fn has_break(self) -> bool {
        matches!(self, Self::Stopped | Self::Abroad)
    }

    /// The worlds this learner makes sense in. A break needs time itself to matter.
    pub fn worlds(self) -> &'static [World] {
        use World::{Amber, Birch, Cobalt, Dune, Ember};
        match self {
            Self::Ear => &[Amber, Cobalt, Ember],
            Self::Heritage => &[Birch, Ember],
            Self::HoversAll => &[Amber, Cobalt],
            Self::Rushed => &[Birch, Dune],
            Self::TwinOne | Self::TwinOther => &[Amber, Birch, Dune],
            Self::Changing => &[Amber, Birch, Ember],
            Self::Stopped | Self::Abroad => &[Amber, Birch, Dune, Ember],
            Self::MixedUp => &[Amber, Cobalt, Dune, Ember],
            Self::Signer => &[Amber, Birch, Cobalt],
        }
    }

    pub fn nature(self, land: &Land, dice: &mut Dice) -> Nature {
        let bents: Vec<Bent> = land
            .kinds
            .iter()
            .map(|kind| Bent {
                learn: dice.spread(0.2) * self.talent(kind),
                fade: dice.spread(0.3),
                soon: 0.0,
            })
            .collect();
        let wits = dice.spread(0.15);
        let changed = self == Self::Changing;
        let later = |bent: &Bent| Bent {
            fade: bent.fade * if changed { 2.2 } else { 1.0 },
            ..*bent
        };
        let per_kind = |of: &dyn Fn(&str) -> f64| land.kinds.iter().map(|kind| of(kind)).collect();
        Nature {
            wits: if changed {
                [0.1 * wits, 1.2 * wits]
            } else {
                [wits; 2]
            },
            start: per_kind(&|kind| self.start(kind)),
            interest: per_kind(&|kind| self.interest(kind)),
            hint: dice.between(0.3, 0.5),
            rules_out: dice.between(0.2, 0.8),
            rates: if self == Self::Rushed {
                0.93
            } else {
                dice.between(0.35, 0.6)
            },
            hovers: match self {
                Self::HoversAll => (0.98, 0.98),
                _ => (dice.between(0.03, 0.12), dice.between(0.3, 0.6)),
            },
            slow: dice.spread(0.25),
            mix_up: (self == Self::MixedUp).then(|| planted(land, dice)),
            bents: [bents.clone(), bents.iter().map(later).collect()],
        }
    }

    fn talent(self, kind: &str) -> f64 {
        match (self, kind) {
            (Self::Ear, "read" | "voiced" | "piece") => 0.01,
            (Self::Heritage, "heard" | "said") => 1.4,
            _ => 1.0,
        }
    }

    fn start(self, kind: &str) -> f64 {
        match (self, kind) {
            (Self::Ear, "heard") => 0.6,
            (Self::Ear, "said") => 0.4,
            (Self::Heritage, "heard") => 0.95,
            (Self::Heritage, "said") => 0.85,
            (Self::Ear | Self::Signer, _) => 0.0,
            (Self::Heritage, _) => 0.05,
            _ => 0.1,
        }
    }

    fn interest(self, kind: &str) -> f64 {
        match (self, kind) {
            (Self::Ear, "read" | "voiced") => 0.25,
            (_, "said" | "signed") => 0.6,
            _ => 1.0,
        }
    }
}

/// Two links of one kind that are met early and that no package lists as alike.
fn planted(land: &Land, dice: &mut Dice) -> (usize, usize, f64) {
    let kind = if dice.chance(0.5) { "heard" } else { "read" };
    let mut early: Vec<usize> = (0..land.spots.len())
        .filter(|&at| land.kinds[land.spots[at].kind] == kind)
        .filter(|at| !land.confusions.contains_key(at) && !land.old.contains_key(at))
        .take(10)
        .collect();
    dice.shuffle(&mut early);
    (early[0], early[1], 0.55)
}
