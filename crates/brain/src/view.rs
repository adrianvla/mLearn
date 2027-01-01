//! The chances for one link and for a whole need, from the state as it is.
use crate::habits::{Number, Pull, USUAL_FADED, USUAL_RECORD};
use crate::index::{Index, LinkId, Tree};
use crate::math::{chance, days, each, ln, logit, sane};
use crate::pause::{Elapsed, Shares};
use crate::state::{Own, PERSONAL, PLAIN, State};
use mlearn_core::history::Share;

/// The chances for one link, before any help.
pub(crate) struct View {
    pub plain: f64,
    pub remembers: f64,
    pub works_out: f64,
    /// How unsure the personal numbers leave the logit of `remembers`.
    pub doubt: f64,
    pub pull: Pull,
    pub inference_pull: Pull,
    pub paced: Option<(Elapsed, Shares)>,
}

impl View {
    /// How far the last answer lies back in another sitting: 0 right after it, 1 from the next day on.
    pub fn later(&self) -> f64 {
        let paced = self.paced.as_ref();
        paced.map_or(1.0, |(elapsed, _)| 1.0 - Own::nearness(elapsed.average()))
    }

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
        let (works_out, inference_pull) = self.worked_out(index, link, now);
        View {
            plain: sane(plain),
            remembers,
            works_out,
            doubt,
            pull,
            inference_pull,
            paced,
        }
    }

    fn remembered(
        &self,
        index: &Index,
        link: LinkId,
        now: i64,
    ) -> (f64, Pull, Option<(Elapsed, Shares)>, f64) {
        let own = self.record(link);
        let elapsed = own.map(|own| self.pauses.between(own.last, now));
        self.remembers(index, link, own, elapsed)
    }

    /// The same for a record as it is, or as it would be.
    pub fn remembers(
        &self,
        index: &Index,
        link: LinkId,
        own: Option<&Own>,
        elapsed: Option<Elapsed>,
    ) -> (f64, Pull, Option<(Elapsed, Shares)>, f64) {
        let info = index.links.get(link);
        let kind = info.map_or(0, |info| info.kind);
        let at = |number| self.habits.at(number);
        let known = own.map_or(0.0, |own| own.weight.min(1.0));
        let mut pull = Vec::with_capacity(10);
        if known < 1.0 {
            pull.push((at(Number::Level(kind)), 1.0 - known));
            if let Some(rank) = info.and_then(|info| info.rank) {
                pull.push((at(Number::Order(kind)), (1.0 - known) * (0.5 - rank)));
            }
        }
        let (Some(own), Some(elapsed)) = (own, elapsed) else {
            let (chance, doubt) = self.settle(&pull, 0.0);
            let pull = scaled(&pull, chance * (1.0 - chance));
            return (chance, pull, None, doubt);
        };
        let (helps, _) = self.habits.soon(kind, own.missed);
        let tried = known * own.tried(&self.habits, kind);
        let left = each(elapsed.days, |days| own.curve.after(days));
        let average = |each: Shares| -> f64 {
            let shares = elapsed.shares.iter().zip(each);
            shares.map(|(share, each)| share * each).sum()
        };
        let faded = each(elapsed.days, |days| ln(1.0 + days) - USUAL_FADED);
        let record = logit(average(left)) - USUAL_RECORD;
        pull.extend([
            (at(Number::Memory(kind)), known),
            (at(Number::AllMemory), known),
            (at(Number::AllFading), -known * average(faded)),
            (at(Number::OwnWord), -known * own.said),
            (at(Number::Haste), -known * own.haste),
            (at(Number::Slope(kind)), known * record),
            (at(Number::Fading(kind)), -known * average(faded)),
        ]);
        let steep = self.habits.get(Number::Slope(kind)) * known;
        // What the soon tries did is counted below, so here they only say how it would change. An answer shows
        // that only against words that had fewer tries, and only on a later day: minutes after a try nearly
        // everything is right.
        let beyond = own.fresh - self.usual_tries(kind, own.missed);
        let moves = known * beyond * average(each(elapsed.days, |days| 1.0 - Own::nearness(days)));
        if moves != 0.0 {
            pull.extend(self.habits.soon_pull(kind, own.missed, moves));
        }
        let counted = helps * moves;
        // What the record says beyond the personal numbers, and what the pause may have taught.
        let taught = elapsed.taught().map(|taught| known * taught);
        let given = known * USUAL_RECORD + average(taught) + tried - counted;
        let (result, doubt) = self.settle(&pull, given);
        let fading = self.habits.get(Number::Fading(kind)) + self.habits.get(Number::AllFading);
        let fading = fading * known;
        let base = self.habits.sum(&pull) + known * USUAL_RECORD + tried - counted - steep * record
            + fading * average(faded);
        let mut paced = each(left, |left| base + steep * (logit(left) - USUAL_RECORD));
        for (at, logit) in paced.iter_mut().enumerate() {
            *logit = *logit - fading * faded[at] + taught[at];
        }
        let paced = each(paced, chance);
        let pull = scaled(&pull, result * (1.0 - result));
        (result, pull, Some((elapsed, paced)), doubt)
    }

    /// The less the numbers are known, the closer to the middle.
    fn settle(&self, pull: &Pull, given: f64) -> (f64, f64) {
        let doubt = self.habits.doubt(pull);
        let soften = libm::sqrt(1.0 + std::f64::consts::PI * doubt / 8.0);
        (
            sane(chance((self.habits.sum(pull) + given) / soften)),
            doubt,
        )
    }

    /// Only links the learner really answered count, and only one step away.
    fn worked_out(&self, index: &Index, link: LinkId, now: i64) -> (f64, Pull) {
        let Some(info) = index.links.get(link) else {
            return (0.0, Vec::new());
        };
        let mut ways = Vec::new();
        for inference in info.inferences.iter().map(|&at| &index.inferences[at]) {
            let answered = inference.from.iter().map(|&from| {
                let weight = self.record(from).map_or(0.0, |own| own.weight.min(1.0));
                weight * self.remembered(index, from, now).0
            });
            let ready: f64 = answered.product();
            if ready > 0.0 {
                let number = Number::Inference(inference.kind);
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
