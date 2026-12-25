//! What one answer proves about each of its links, given or only imagined.
use crate::curve::{Curve, Grade};
use crate::evidence::Trial;
use crate::index::{Index, LinkId, Tree};
use crate::math::sane;
use crate::state::{LINKED, State};
use crate::view::{View, known};
use mlearn_core::history::{Judge, Way};

/// What one answer would do to one link.
pub(crate) struct Outlook {
    pub link: LinkId,
    /// The chance of a right answer to the whole question.
    pub right: f64,
    /// How likely the link holds as its curve says, rather than being unknown.
    pub known: f64,
    pub before: Option<Curve>,
    pub if_right: Option<Curve>,
    pub share_right: f64,
    pub if_wrong: Option<Curve>,
    pub share_wrong: f64,
}

pub(crate) struct Proof {
    /// How much of a whole answer about this link it amounts to.
    pub share: f64,
    pub miss: f64,
    /// How much of a miss was to be expected here.
    pub expected: f64,
}

impl State {
    pub fn trial_chance(&self, trial: &Trial, manages: &impl Fn(LinkId) -> f64) -> f64 {
        sane(self.right(&trial.tree, trial.options, manages))
    }

    /// The chance of a right answer if one link were certainly managed, or certainly not.
    pub fn with(&self, trial: &Trial, views: &[(LinkId, View)], link: LinkId, is: f64) -> f64 {
        self.right(&trial.tree, trial.options, &|other| {
            if other == link {
                is
            } else {
                known(views, other, LINKED)
            }
        })
    }

    /// What the answer says about one of its links. A miss falls mostly on the shakiest one.
    pub fn proof(
        &self,
        trial: &Trial,
        views: &[(LinkId, View)],
        link: LinkId,
        view: &View,
    ) -> Proof {
        let manages = view.manages(LINKED);
        let total = sane(self.with(trial, views, link, manages));
        let sure = self.with(trial, views, link, 1.0);
        let expected = ((1.0 - total) - manages * (1.0 - sure)).max(0.0);
        let when_right = (manages * sure / total).min(1.0);
        let when_wrong = (manages * (1.0 - sure) / (1.0 - total)).min(1.0);
        let remembered = view.remembers / manages;
        let recalled = match trial.way {
            Some(Way::Worked | Way::Lucky) => 0.0,
            Some(Way::Recalled) | None => when_right * remembered,
        };
        if trial.right >= 1.0 {
            Proof {
                share: recalled,
                miss: 0.0,
                expected,
            }
        } else {
            let blame = (1.0 - when_wrong) * (1.0 - trial.right);
            Proof {
                share: blame,
                miss: blame,
                expected,
            }
        }
    }

    /// What asking this now would probably change.
    pub fn outlook(&self, index: &Index, tree: &Tree, options: u32, now: i64) -> Vec<Outlook> {
        let views = self.views(index, tree, now);
        let asked = |grade, right| Trial {
            tree: tree.clone(),
            grade,
            right,
            judge: Judge::Check,
            way: None,
            options,
            took: None,
        };
        let (good, miss) = (asked(Grade::Good, 1.0), asked(Grade::Miss, 0.0));
        let right = self.trial_chance(&good, &|link| known(&views, link, LINKED));
        let each = views.iter().map(|(link, view)| {
            let own = self.record(*link);
            let next = |grade| match own.filter(|own| own.weight > 0.0) {
                Some(own) => {
                    let elapsed = self.pauses.between(own.last, now).average();
                    own.curve.answered(grade, elapsed)
                }
                None => Curve::first(grade),
            };
            Outlook {
                link: *link,
                right,
                known: own.map_or(0.0, |own| own.weight.min(1.0)),
                before: own.map(|own| own.curve),
                if_right: Some(next(Grade::Good)),
                share_right: self.proof(&good, &views, *link, view).share.min(1.0),
                if_wrong: Some(next(Grade::Miss)),
                share_wrong: self.proof(&miss, &views, *link, view).share.min(1.0),
            }
        });
        each.collect()
    }
}
