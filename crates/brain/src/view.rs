//! The chances for one link and for a whole need, from the state as it is.
use crate::habits::{Number, Pull};
use crate::index::{Index, LinkId, Tree};
use crate::math::{chance, days, logit, sane};
use crate::pause::{Elapsed, Shares};
use crate::state::{PERSONAL, PLAIN, State};
use mlearn_core::history::Share;

/// The chances for one link, before any help.
pub(crate) struct View {
    pub plain: f64,
    pub remembers: f64,
    pub works_out: f64,
    /// How unsure the personal numbers leave the logit of `remembers`.
    pub doubt: f64,
    pub pull: Pull,
    pub route_pull: Pull,
    pub paced: Option<(Elapsed, Shares)>,
}

impl View {
    /// How far the unknown pause spreads the logit.
    pub fn pause_doubt(&self) -> f64 {
        let Some((elapsed, each)) = &self.paced else {
            return 0.0;
        };
        let logits = each.map(logit);
        let mean = |of: &dyn Fn(f64) -> f64| -> f64 {
            let shares = elapsed.shares.iter().zip(logits);
            shares.map(|(share, logit)| share * of(logit)).sum()
        };
        let middle = mean(&|logit| logit);
        mean(&|logit| (logit - middle) * (logit - middle))
    }

    pub fn manages(&self, model: usize) -> f64 {
        match model {
            PLAIN => self.plain,
            PERSONAL => self.remembers,
            _ => self.remembers + (1.0 - self.remembers) * self.works_out,
        }
    }
}

impl State {
    /// Every link of a need that still has something to prove.
    pub fn views(&self, index: &Index, tree: &Tree, now: i64) -> Vec<(LinkId, View)> {
        let open = tree.open().into_iter();
        open.map(|link| (link, self.view(index, link, now)))
            .collect()
    }

    pub fn view(&self, index: &Index, link: LinkId, now: i64) -> View {
        let own = self.record(link);
        let plain = own.map_or(self.firsts.0 / self.firsts.1, |own| {
            own.plain.after(days(own.plain_last, now))
        });
        let (remembers, pull, paced, doubt) = self.remembered(index, link, now);
        let (works_out, route_pull) = self.worked_out(index, link, now);
        View {
            plain: sane(plain),
            remembers,
            works_out,
            doubt,
            pull,
            route_pull,
            paced,
        }
    }

    fn remembered(
        &self,
        index: &Index,
        link: LinkId,
        now: i64,
    ) -> (f64, Pull, Option<(Elapsed, Shares)>, f64) {
        let info = index.links.get(link);
        let kind = info.map_or(0, |info| info.kind);
        let at = |number| self.habits.at(number);
        let own = self.record(link);
        let known = own.map_or(0.0, |own| own.weight.min(1.0));
        let mut pull = Vec::with_capacity(6);
        if known < 1.0 {
            pull.push((at(Number::Level(kind)), 1.0 - known));
            if let Some(rank) = info.and_then(|info| info.rank) {
                pull.push((at(Number::Order(kind)), (1.0 - known) * (0.5 - rank)));
            }
        }
        let Some(own) = own else {
            let (chance, doubt) = self.settle(&pull);
            let pull = scaled(&pull, chance * (1.0 - chance));
            return (chance, pull, None, doubt);
        };
        let elapsed = self.pauses.between(own.last, now);
        let left = elapsed.days.map(|days| own.curve.after(days));
        let average: f64 = elapsed.shares.iter().zip(left).map(|(s, l)| s * l).sum();
        let slope = at(Number::Slope(kind));
        pull.extend([
            (at(Number::Memory(kind)), known),
            (at(Number::OwnWord), -known * own.said),
            (at(Number::Haste), -known * own.haste),
            (slope, known * logit(average)),
        ]);
        let (result, doubt) = self.settle(&pull);
        let steep = self.habits.get(Number::Slope(kind)) * known;
        let base = self.habits.sum(&pull) - steep * logit(average);
        let each = left.map(|left| chance(base + steep * logit(left)));
        let pull = scaled(&pull, result * (1.0 - result));
        (result, pull, Some((elapsed, each)), doubt)
    }

    /// The less the numbers are known, the closer to the middle.
    fn settle(&self, pull: &Pull) -> (f64, f64) {
        let doubt = self.habits.doubt(pull);
        let soften = libm::sqrt(1.0 + std::f64::consts::PI * doubt / 8.0);
        (sane(chance(self.habits.sum(pull) / soften)), doubt)
    }

    /// Only links the learner really answered count, and only one step away.
    fn worked_out(&self, index: &Index, link: LinkId, now: i64) -> (f64, Pull) {
        let Some(info) = index.links.get(link) else {
            return (0.0, Vec::new());
        };
        let mut ways = Vec::new();
        for route in info.routes.iter().map(|&at| &index.routes[at]) {
            let answered = route.from.iter().map(|&from| {
                let weight = self.record(from).map_or(0.0, |own| own.weight.min(1.0));
                weight * self.remembered(index, from, now).0
            });
            let ready: f64 = answered.product();
            if ready > 0.0 {
                let number = Number::Route(route.kind);
                let works = chance(self.habits.get(number));
                ways.push((self.habits.at(number), ready, works));
            }
        }
        let fails = |ways: &[(usize, f64, f64)]| -> f64 {
            let each = ways.iter();
            each.map(|(_, ready, works)| 1.0 - ready * works).product()
        };
        let none = fails(&ways);
        let pull = ways
            .iter()
            .map(|(at, ready, works)| {
                let others = none / (1.0 - ready * works).max(1e-9);
                (*at, others * ready * works * (1.0 - works))
            })
            .collect();
        (1.0 - none, pull)
    }

    pub fn helped(&self, manages: f64, help: Option<Share>) -> f64 {
        match help {
            None => manages,
            Some(Share::Part) => {
                manages + (1.0 - manages) * chance(self.habits.get(Number::PartHelp))
            }
            Some(Share::All) => 1.0,
        }
    }

    /// The chance of a right answer under one of the three models.
    pub fn right(&self, tree: &Tree, options: u32, view: &impl Fn(LinkId) -> f64) -> f64 {
        let met = tree.met(&|link, help| self.helped(view(link), help));
        guessed(met, options)
    }
}

pub(crate) fn known(views: &[(LinkId, View)], link: LinkId, model: usize) -> f64 {
    let found = views.iter().find(|(of, _)| *of == link);
    found.map_or(1.0, |(_, view)| view.manages(model))
}

pub(crate) fn guessed(met: f64, options: u32) -> f64 {
    if options == 0 {
        met
    } else {
        met + (1.0 - met) / f64::from(options)
    }
}

fn scaled(pull: &Pull, by: f64) -> Pull {
    pull.iter().map(|(at, x)| (*at, x * by)).collect()
}
