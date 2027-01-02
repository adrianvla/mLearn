//! From what is in the head to what is saved, and what answering does to the head.
use super::{
    person::{Gives, Leaf, Person, is_met},
    world::Contact,
};
use mlearn_brain::Probe;
use mlearn_core::{
    Environment,
    history::{
        Answer, Got, How, Judge, LinkEnd, Origin, Part, Scaffold, ScaffoldKind, Share, Shown,
        ShownScaffold, Timing, Way, WaySource, given_away,
    },
};

/// What became of one link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fate {
    Remembered,
    WorkedOut,
    Helped,
    Missed,
    TakenFor(usize),
}

pub(super) struct Outcome {
    pub right: bool,
    guessed: bool,
    pub fates: Vec<Fate>,
}

impl Person {
    /// Asks the probes together. Whatever one of them shows helps with all of them.
    pub fn encounter(
        &mut self,
        probes: &[&Probe],
        environment: Environment,
        now: i64,
        (origin, judge): (Origin, Judge),
        release: &str,
    ) -> (Answer, f64) {
        let mut gives = Gives::new();
        for (link, share) in probes
            .iter()
            .flat_map(|probe| given_away(&probe.ask.scaffolds))
        {
            let known = gives.entry(link.clone()).or_insert(share);
            *known = (*known).max(share);
        }
        let hasty = judge == Judge::Learner && self.nature.rates > 0.9;
        let (mut parts, mut ms, mut minutes) = (Vec::new(), 0, Vec::new());
        for probe in probes {
            let leaves = self.leaves(&probe.ask, &gives, now);
            let outcome = self.draw(probe, &leaves, now);
            let pace = self.nature.slow * self.dice.spread(0.25);
            ms += if hasty {
                300
            } else {
                let hesitates = if outcome.right { 1.0 } else { 1.8 };
                (1500.0 * leaves.len() as f64 * pace * hesitates) as u32 + 400
            };
            minutes.push(if hasty { 0.02 } else { probe.minutes * pace });
            parts.push(self.part(probe, &leaves, &outcome, (judge, hasty, ms)));
            self.learn(probe, &leaves, &outcome, (hasty, now));
        }
        let resp = match parts.as_mut_slice() {
            [only] => only.resp.take(),
            _ => None,
        };
        let help = (!gives.is_empty()).then(|| ShownScaffold {
            ms: -200,
            scaffold: Scaffold {
                kind: ScaffoldKind::Package("help".to_owned()),
                gives,
            },
        });
        let paused = !hasty && self.dice.chance(0.01);
        let cue = probes.iter().map(|probe| Shown {
            ch: "prompt".to_owned(),
            v: format!("{} {}", probe.task, probe.about),
            span: None,
            writing: None,
        });
        let answer = Answer {
            origin,
            environment: environment.into(),
            rel: [("made-up".to_owned(), release.to_owned())].into(),
            task: probes.first().map(|probe| probe.task.clone()),
            session: None,
            cue: cue.collect(),
            scaffolds: (judge != Judge::Outside).then(|| help.into_iter().collect()),
            cut_short: false,
            resp,
            ms: (judge != Judge::Outside).then_some(Timing {
                answered: ms,
                submitted: None,
            }),
            away: paused.then(|| vec![(200, ms.max(200))]),
            parts,
            item: None,
            about: None,
            pick: None,
        };
        // Together takes less than one after the other.
        let longest = minutes.iter().copied().fold(0.0, f64::max);
        let rest = minutes.iter().sum::<f64>() - longest;
        (answer, longest + 0.4 * rest)
    }

    fn draw(&mut self, probe: &Probe, leaves: &[Leaf], now: i64) -> Outcome {
        let fates: Vec<Fate> = leaves
            .iter()
            .map(|leaf| match leaf.mixes {
                Some((other, often)) if self.dice.chance(often) => Fate::TakenFor(other),
                _ if leaf.help == Some(Share::All) => Fate::Helped,
                _ => {
                    let throw = self.dice.unit();
                    if throw < leaf.remembers {
                        Fate::Remembered
                    } else if throw >= leaf.manages {
                        Fate::Missed
                    } else if leaf.help.is_some() {
                        Fate::Helped
                    } else {
                        Fate::WorkedOut
                    }
                }
            })
            .collect();
        let managed = |link: &LinkEnd| {
            let at = leaves.iter().position(|leaf| leaf.link == *link);
            at.is_some_and(|at| !matches!(fates[at], Fate::Missed | Fate::TakenFor(_)))
        };
        let met = is_met(&probe.ask.need, &managed);
        let sure_but_wrong = matches!(fates.as_slice(), [Fate::TakenFor(_)]);
        let guesses = self.guesses(&probe.ask, now);
        let guessed = !met && !sure_but_wrong && self.dice.chance(guesses);
        Outcome {
            right: met || guessed,
            guessed,
            fates,
        }
    }

    fn part(
        &mut self,
        probe: &Probe,
        leaves: &[Leaf],
        outcome: &Outcome,
        (judge, hasty, ms): (Judge, bool, u32),
    ) -> Part {
        let some = outcome.fates.contains(&Fate::Remembered);
        let got = match judge {
            Judge::Check if outcome.right => Got::Right,
            Judge::Check if probe.ask.options == 0 && leaves.len() > 1 && some => Got::Part,
            Judge::Check => Got::Wrong,
            _ if hasty => Got::Right,
            _ if self.dice.chance(0.01) => Got::Skip,
            _ if outcome.right && self.dice.chance(0.08) => Got::Shaky,
            _ if outcome.right || self.dice.chance(0.05) => Got::Right,
            _ => Got::Wrong,
        };
        let says = |way| How {
            way,
            by: WaySource::Learner,
        };
        let how = match outcome.fates.as_slice() {
            _ if hasty || !outcome.right || judge == Judge::Outside => None,
            _ if outcome.guessed => self.dice.chance(0.4).then(|| says(Way::Lucky)),
            [Fate::WorkedOut] => self.dice.chance(0.6).then(|| says(Way::WorkedOut)),
            [Fate::Remembered] => self.dice.chance(0.5).then_some(How {
                way: Way::Remembered,
                by: WaySource::Default,
            }),
            _ => None,
        };
        let grade = if got == Got::Right { 3 } else { 1 };
        Part {
            need: probe.ask.need.clone(),
            got,
            judge,
            how,
            free: false,
            ms: (judge != Judge::Outside).then_some(ms),
            resp: (judge == Judge::Check).then(|| self.response(probe, leaves, outcome, ms)),
            raw: (judge != Judge::Check).then(|| grade.into()),
        }
    }

    /// The answer is shown afterwards, so a miss teaches too.
    fn learn(&mut self, probe: &Probe, leaves: &[Leaf], outcome: &Outcome, how: (bool, i64)) {
        let (hasty, now) = how;
        for (leaf, fate) in leaves.iter().zip(&outcome.fates) {
            let Some(at) = leaf.at else { continue };
            let contact = match fate {
                _ if hasty || leaf.help == Some(Share::All) => Contact::Glimpse,
                Fate::Remembered | Fate::WorkedOut => Contact::Managed,
                Fate::Helped | Fate::Missed | Fate::TakenFor(_) => Contact::Shown,
            };
            self.contact(at, contact, now);
        }
        for link in &probe.shows {
            if let Some(at) = self.land.find(link) {
                self.contact(at, Contact::Glimpse, now);
            }
        }
    }
}
