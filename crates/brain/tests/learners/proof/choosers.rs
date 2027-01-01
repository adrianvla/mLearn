//! The judge of choosers, with choosers too simple to be good.
use super::{find, spread};
use crate::{
    bench::Chooser,
    judge::{
        self, Desk, Planner, cases, compare, deadline, episode, goal, random_chooser, studies_table,
    },
    learners::USUAL,
};
use mlearn_brain::{Counts, Goal, Moment, Probe};
use mlearn_core::history::Record;

/// Asks what a goal needs, one link after the other. `lazy`: never asks.
/// `haunted`: asks something else once it has seen a deadline.
#[derive(Clone, Copy, Default)]
struct Steady {
    turn: usize,
    lazy: bool,
    haunted: bool,
    seen: bool,
}

impl Chooser for Steady {
    fn name(&self) -> &str {
        "steady"
    }
    fn take(&mut self, _record: &Record) {
        self.turn += 1;
    }
    fn choose(&mut self, probes: &[Probe], goals: &[Goal], _: &Moment, _: i64) -> Vec<usize> {
        if self.lazy {
            return Vec::new();
        }
        self.seen |= self.haunted
            && goals
                .iter()
                .any(|goal| matches!(goal.counts, Counts::At(_)));
        let wanted = |probe: &Probe| {
            let uses = probe.ask.need.uses();
            let mut goals = goals.iter();
            goals.any(|goal| uses.iter().all(|link| goal.links.contains(&link.of)))
        };
        let useful = (0..probes.len()).filter(|&at| wanted(&probes[at]));
        let useful: Vec<usize> = useful.collect();
        let turn = self.turn + usize::from(self.seen);
        let next = turn.checked_rem(useful.len()).map(|at| useful[at]);
        next.into_iter().collect()
    }
}

fn steady(name: &str, chooser: Steady) -> Planner {
    Planner::new(name, move |_| Desk {
        chooser: Box::new(chooser),
        right: None,
    })
}

fn lazy() -> Planner {
    let lazy = Steady {
        lazy: true,
        ..Steady::default()
    };
    steady("lazy", lazy)
}

#[test]
fn an_episode_and_a_deadline_are_judged() {
    let cases = cases(USUAL);
    let case = find(&cases, "ember", "heritage");
    let quiet = |planner| episode(&planner, case, 1).quiet();
    assert_eq!((quiet(lazy()), quiet(random_chooser(1))), (1.0, 0.0));
    let left = |planner| deadline(&planner, case, 1).choices_changed;
    assert_eq!(left(random_chooser(1)), 0);
    let haunted = Steady {
        haunted: true,
        ..Steady::default()
    };
    assert!(left(steady("haunted", haunted)) > 0);
    let forgetful = Planner::new("forecasting", |_| Desk {
        chooser: Box::new(Steady::default()),
        right: Some(std::rc::Rc::new(|_, _| 0.5)),
    });
    let result = deadline(&forgetful, case, 1);
    assert_eq!((result.choices_changed, result.forecasts_changed), (0, 0));
}

#[test]
fn a_goal_takes_less_time_when_it_is_what_is_asked() {
    let seeds = [1, 2, 3];
    let studies = spread(seeds.len(), |at| {
        let cases = cases(USUAL);
        let planners = [
            steady("steady", Steady::default()),
            random_chooser(1),
            lazy(),
        ];
        goal(
            &planners,
            find(&cases, "amber", "twin one"),
            &seeds[at..=at],
        )
    });
    let studies: Vec<_> = studies.into_iter().flatten().collect();
    println!("{}", studies_table(&studies));
    for study in &studies {
        assert_eq!(study.reached, study.planner != "lazy");
        assert_eq!(study.minutes == judge::CAP, study.planner == "lazy");
    }
    assert!(compare(&studies, "steady", "random").0 < 0.0);
}
