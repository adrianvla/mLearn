//! Proves the made-up learners and the judge, with entrants too simple to be models.
mod bench;
mod judge;
#[path = "learners/mod.rs"]
mod learners;

#[path = "learners/proof/choosers.rs"]
mod choosers;
#[path = "learners/proof/lives.rs"]
mod lives;
#[path = "learners/proof/people.rs"]
mod people;
#[path = "learners/proof/scores.rs"]
mod scores;

use bench::Learner;
use judge::Case;
use learners::Player;
use mlearn_core::history::LinkEnd;

const WORKERS: usize = 4;

/// Runs the work for every position, a few at a time, and keeps the order.
fn spread<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let worker = |first: usize| {
            let work = &work;
            scope.spawn(move || {
                let mine = (first..count).step_by(WORKERS);
                mine.map(|at| (at, work(at))).collect::<Vec<_>>()
            })
        };
        let workers: Vec<_> = (0..WORKERS).map(worker).collect();
        let each = workers.into_iter();
        each.flat_map(|worker| worker.join().expect("a worker failed"))
            .collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

fn find<'a>(cases: &'a [Case], world: &str, learner: &str) -> &'a Case {
    let is_it = |case: &&Case| case.world == world && case.learner == learner;
    cases.iter().find(is_it).expect("there is such a case")
}

fn mean(values: impl IntoIterator<Item = f64>) -> f64 {
    let values: Vec<f64> = values.into_iter().collect();
    values.iter().sum::<f64>() / values.len() as f64
}

fn of_kind(player: &Player, kinds: &[&str]) -> Vec<LinkEnd> {
    let links = player.map().links.iter();
    let mine = links.filter(|(_, ability)| kinds.contains(&ability.kind.as_str()));
    mine.map(|(link, _)| link.clone()).collect()
}
