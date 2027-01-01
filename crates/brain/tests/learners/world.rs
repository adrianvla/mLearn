//! What is true about memory in each made-up world. The names say nothing on purpose:
//! they are printed in tables that the authors of the models read.
use super::dice::Dice;

pub const DAY: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum World {
    /// Forgetting is exponential: a memory has a half-life. Spacing matters a lot, because
    /// managing it when it was nearly gone lengthens the half-life most. A miss halves it,
    /// so forgotten things come back faster than new ones. Working out one link through
    /// others really helps, but pieces help little and related things not at all.
    Amber,
    /// Forgetting follows a power law: every past contact fades by itself, fast and then ever
    /// more slowly, and their sum decides. How contacts were spaced has no effect of its own.
    /// Pieces help more than the package says; the way through other links helps less.
    Birch,
    /// Time does nothing. Only other things of the same kind that had to be learned (again)
    /// push a memory out. Spacing does not matter. No inference helps, whatever the package says.
    Cobalt,
    /// A memory is there or it is not. It arrives by luck and disappears at a random moment,
    /// later after more successes. While it is there, 6% of answers still fail for no reason.
    /// Spacing does not matter. Inferences help about as often as the package says.
    Dune,
    /// Part of a memory fades within weeks and part never does. The lasting part grows with
    /// the number of different days it was used on; more use on one day adds nothing.
    /// Inferences help a lot, and even related things help a little.
    Ember,
    /// A memory fades by a power law, and managing it after a day or more makes it last longer, the
    /// more the nearer it was to gone. What another try on the same day does is said on [`Again`].
    Spaced(Again),
}

/// What another try on the same day does. Each is a world of its own.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Again {
    /// It helps a lot.
    Flint,
    /// It helps a little.
    Gneiss,
    /// It does nothing.
    Heath,
    /// It harms: what is crammed is gone sooner.
    Islet,
    /// It does nothing, until this learner gets better at learning. Then it helps a lot.
    Jade,
    /// It helps a lot, and later it harms.
    Kelp,
    /// It helps a lot with what is heard and said, and does nothing for what is read.
    Loam,
}

impl Again {
    pub const ALL: [Self; 7] = [
        Self::Flint,
        Self::Gneiss,
        Self::Heath,
        Self::Islet,
        Self::Jade,
        Self::Kelp,
        Self::Loam,
    ];

    /// By which share the first other try of a day makes a memory last longer, before and after
    /// the turn.
    fn helps(self, kind: &str) -> [f64; 2] {
        const LOT: f64 = 1.0;
        const HARM: f64 = -0.3;
        match self {
            Self::Flint => [LOT; 2],
            Self::Gneiss => [0.3; 2],
            Self::Heath => [0.0; 2],
            Self::Islet => [HARM; 2],
            Self::Jade => [0.0, LOT],
            Self::Kelp => [LOT, HARM],
            Self::Loam if matches!(kind, "heard" | "said") => [LOT; 2],
            Self::Loam => [0.0; 2],
        }
    }
}

/// What one contact with a link was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Contact {
    /// It was there, without effort.
    Glimpse,
    /// The answer was shown after a miss, or it came only with help.
    Shown,
    /// The learner managed it.
    Managed,
}

/// How this person deals with one kind of link.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    /// How much a contact leaves behind; 1 is usual, 0 nothing.
    pub learn: f64,
    /// How fast it goes; 1 is usual, 2 twice as fast.
    pub fade: f64,
    /// By which share one more try on the same day makes it last longer. Below 0: shorter.
    pub soon: f64,
}

/// What is left of all contacts with one link. Each world uses the fields it needs.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub seen: bool,
    size: f64,
    count: f64,
    last: i64,
    crowd: f64,
    contacts: Vec<(i64, f64)>,
    /// How often it was tried again since the last new day, and whether it was missed on this one.
    again: f64,
    missed: bool,
}

/// One memory as it really is. Only the judge may look.
#[derive(Clone, Copy, Debug)]
pub struct Mind {
    /// The kind of its link, by number. Each is learned in its own way.
    pub kind: usize,
    pub bent: Bent,
    /// For how many days it holds well. Nothing: it was never met.
    pub size: Option<f64>,
    /// Days since the last contact.
    pub gone: f64,
    /// Since the last new day: whether that is today, how often it was tried again, and whether it was missed.
    pub is_today: bool,
    pub again: f64,
    pub missed: bool,
    /// The chance to work it out from others.
    pub works_out: f64,
}

impl Trace {
    pub fn mind(&self, kind: usize, bent: Bent, works_out: f64, now: i64) -> Mind {
        Mind {
            kind,
            bent,
            // What was only glimpsed is there and holds for no time at all.
            size: self.seen.then_some(self.size.max(1e-3)),
            gone: days(self.last, now),
            is_today: self.seen && self.last / DAY == now / DAY,
            again: self.again,
            missed: self.missed,
            works_out,
        }
    }
}

fn days(from: i64, to: i64) -> f64 {
    (to - from).max(0) as f64 / DAY as f64
}

impl World {
    pub const ALL: [Self; 5] = [
        Self::Amber,
        Self::Birch,
        Self::Cobalt,
        Self::Dune,
        Self::Ember,
    ];

    /// Whether everybody here changes while they are judged, and not only one kind of learner.
    pub fn turns(self) -> bool {
        matches!(self, Self::Spaced(Again::Jade | Again::Kelp))
    }

    /// What another try on the same day does for a kind of link, where that is said on its own.
    pub fn soon(self, kind: &str) -> [f64; 2] {
        match self {
            Self::Spaced(again) => again.helps(kind),
            Self::Amber | Self::Birch | Self::Cobalt | Self::Dune | Self::Ember => [0.0; 2],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Amber => "amber",
            Self::Birch => "birch",
            Self::Cobalt => "cobalt",
            Self::Dune => "dune",
            Self::Ember => "ember",
            Self::Spaced(again) => match again {
                Again::Flint => "flint",
                Again::Gneiss => "gneiss",
                Again::Heath => "heath",
                Again::Islet => "islet",
                Again::Jade => "jade",
                Again::Kelp => "kelp",
                Again::Loam => "loam",
            },
        }
    }

    /// The chance to remember it. `crowd` counts what of its kind had to be learned so far.
    pub fn remembers(self, trace: &Trace, bent: Bent, crowd: f64, now: i64) -> f64 {
        if !trace.seen {
            return 0.0;
        }
        let gone = days(trace.last, now);
        match self {
            Self::Amber => 0.98 * (-gone * bent.fade / trace.size.max(1e-6)).exp2(),
            Self::Birch => {
                let left: f64 = trace
                    .contacts
                    .iter()
                    .map(|&(at, weight)| {
                        weight * (days(at, now) + 0.02).powf(-0.4 * bent.fade.sqrt())
                    })
                    .sum();
                1.0 / (1.0 + (-(left.max(1e-12).ln() + 0.3) / 0.5).exp())
            }
            Self::Cobalt => {
                let pushed = 0.05 + 0.3 * bent.fade * (crowd - trace.crowd).max(0.0);
                trace.size / (trace.size + pushed)
            }
            Self::Dune if days(0, now) < trace.size => 0.94,
            Self::Dune => 0.01,
            Self::Ember => {
                let lasting = 0.9 * (1.0 - 0.8_f64.powf(trace.count * bent.learn));
                let slow = 2.0 * (1.0 + trace.count) / bent.fade;
                let fresh = (0.97 - lasting) * bent.learn.min(1.0);
                lasting + fresh * (-(gone / slow).sqrt()).exp()
            }
            Self::Spaced(_) => 0.97 * (1.0 + gone * bent.fade / trace.size.max(1e-6)).powf(-0.8),
        }
    }

    pub fn contact(
        self,
        trace: &mut Trace,
        bent: Bent,
        contact: Contact,
        (crowd, now): (f64, i64),
        dice: &mut Dice,
    ) {
        let before = self.remembers(trace, bent, crowd, now);
        let is_first = !trace.seen;
        let weight = match contact {
            Contact::Glimpse => 0.3,
            Contact::Shown => 1.0,
            Contact::Managed => 1.4,
        } * bent.learn;
        match self {
            Self::Amber => {
                trace.size = match contact {
                    _ if is_first => 2.5 * weight,
                    Contact::Glimpse => trace.size * (1.0 + 0.3 * bent.learn * (1.0 - before)),
                    Contact::Shown => (trace.size * 0.5).max(2.5 * weight),
                    Contact::Managed => {
                        trace.size * (1.1 + 2.4 * bent.learn * (1.0 - before)) + 0.3 * bent.learn
                    }
                }
                .min(1500.0);
            }
            Self::Birch => {
                trace.contacts.push((now, weight));
                if trace.contacts.len() > 24 {
                    let (_, oldest) = trace.contacts.remove(0);
                    trace.contacts[0].1 += oldest;
                }
            }
            Self::Cobalt => trace.size += weight,
            Self::Dune => self.switch(trace, bent, contact, before, now, dice),
            Self::Ember => {
                if contact != Contact::Glimpse && (is_first || trace.last / DAY != now / DAY) {
                    trace.count += 1.0;
                }
            }
            Self::Spaced(_) => space(trace, bent, contact, before, now),
        }
        trace.seen = true;
        trace.last = now;
        trace.crowd = crowd;
    }

    /// The all-or-nothing world: `size` is the day on which it will be gone.
    fn switch(
        self,
        trace: &mut Trace,
        bent: Bent,
        contact: Contact,
        before: f64,
        now: i64,
        dice: &mut Dice,
    ) {
        let is_there = before > 0.5;
        let arrives = match contact {
            Contact::Glimpse => 0.08,
            Contact::Shown => 0.6,
            Contact::Managed => 1.0,
        } * bent.learn;
        if !is_there && !dice.chance(arrives) {
            return;
        }
        if contact == Contact::Managed {
            trace.count = (trace.count + 1.0).min(6.0);
        } else if !is_there {
            trace.count = (trace.count / 2.0).floor();
        } else {
            return;
        }
        let mean = 12.0 * 1.9_f64.powf(trace.count) / bent.fade;
        let until = days(0, now) + dice.wait(mean);
        trace.size = trace.size.max(until);
    }

    /// How often a kind of inference really works for someone who manages all it needs.
    pub fn inference(self, kind: &str) -> f64 {
        let (through, built, akin, parts) = match self {
            Self::Amber => (0.75, 0.1, 0.0, 0.8),
            Self::Birch => (0.3, 0.55, 0.0, 0.2),
            Self::Cobalt => (0.0, 0.0, 0.0, 0.0),
            Self::Dune => (0.55, 0.35, 0.05, 0.45),
            Self::Ember => (0.85, 0.35, 0.15, 0.6),
            Self::Spaced(_) => (0.3, 0.2, 0.0, 0.4),
        };
        match kind {
            "through" => through,
            "built" => built,
            "akin" => akin,
            "parts" => parts,
            _ => 0.0,
        }
    }

    /// How often a confusion that the package lists really makes this world's people fail.
    pub fn listed_confusion(self) -> f64 {
        match self {
            Self::Birch | Self::Ember => 0.12,
            Self::Dune => 0.25,
            Self::Amber | Self::Cobalt | Self::Spaced(_) => 0.0,
        }
    }
}

/// Where another try on the same day counts by itself. `size` is for how many days it holds well.
/// After a right answer there is less left to gain than after a miss, and every further try of the
/// day adds less than the one before.
fn space(trace: &mut Trace, bent: Bent, contact: Contact, before: f64, now: i64) {
    if contact == Contact::Glimpse {
        return;
    }
    let is_managed = contact == Contact::Managed;
    if trace.seen && trace.last / DAY == now / DAY {
        trace.again += 1.0;
        let share = if trace.missed { 1.0 } else { 0.3 };
        trace.size *= 1.0 + bent.soon * share / trace.again;
        trace.missed |= !is_managed;
        return;
    }
    let first = 1.5 * bent.learn;
    trace.size = match contact {
        _ if !trace.seen => first,
        Contact::Managed => trace.size * (1.1 + 2.2 * bent.learn * (1.0 - before)) + 0.2 * first,
        Contact::Shown | Contact::Glimpse => (0.5 * trace.size).max(first),
    }
    .min(1500.0);
    trace.again = 0.0;
    trace.missed = !is_managed;
}
