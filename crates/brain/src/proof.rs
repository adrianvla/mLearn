//! What one answer proves about each of its links.
use crate::evidence::Trial;
use crate::index::LinkId;
use crate::math::sane;
use crate::state::{PERSONAL, State};
use crate::view::{View, known};
use mlearn_core::history::Way;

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
    pub fn with(
        &self,
        trial: &Trial,
        views: &[(LinkId, View)],
        link: LinkId,
        is: f64,
        model: usize,
    ) -> f64 {
        self.right(&trial.tree, trial.options, &|other| {
            if other == link {
                is
            } else {
                known(views, other, model)
            }
        })
    }

    /// What the answer says about one of its links. A miss falls mostly on the shakiest one.
    /// Whether it could have been worked out does not matter here: links stay out of memory.
    pub fn proof(
        &self,
        trial: &Trial,
        views: &[(LinkId, View)],
        link: LinkId,
        view: &View,
    ) -> Proof {
        let manages = view.manages(PERSONAL);
        let total = sane(self.with(trial, views, link, manages, PERSONAL));
        let sure = self.with(trial, views, link, 1.0, PERSONAL);
        let expected = ((1.0 - total) - manages * (1.0 - sure)).max(0.0);
        let when_right = (manages * sure / total).min(1.0);
        let when_wrong = (manages * (1.0 - sure) / (1.0 - total)).min(1.0);
        let recalled = match trial.way {
            Some(Way::WorkedOut | Way::Lucky) => 0.0,
            Some(Way::Remembered) | None => when_right,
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
}
