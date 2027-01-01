//! Asking again on the same day: what each rule holds over half a year, world by world.
//!
//! `cargo run --release -p mlearn-brain --example again -- [first seed] [last seed] [world or all] [rule,rule]`
#[path = "../tests/bench/mod.rs"]
mod bench;
#[path = "../tests/judge/mod.rs"]
mod judge;
#[path = "../tests/learners/mod.rs"]
mod learners;

use bench::models::Study;
use bench::rules::{Back, Loop, Ruled};
use judge::{Aim, Desk, Held, Planner, held, helps, insight, mean, mean_and_error};
use learners::{Again, World};
use mlearn_core::history::LinkEnd;

fn ruled(name: &str, again: Again, rule: fn(f64) -> Back) -> Planner {
    Planner::new(name, move |map| {
        let (study, map) = (Study::new(map), map.clone());
        let rule = move |link: &LinkEnd, now| rule(helps(&map, again, link, now));
        Desk {
            chooser: Box::new(Ruled::new(Box::new(study), Box::new(rule))),
            right: None,
        }
    })
}

/// The fixed rules, two that know where it helps, the loop, which is for a list only, and the yardstick
/// that reads every memory.
fn planners(again: Again, aim: Aim) -> Vec<Planner> {
    vec![
        ruled("never", again, |_| Back::Never),
        ruled("once", again, |_| Back::Once),
        ruled("until-right", again, |_| Back::UntilRight),
        ruled("everything", again, |_| Back::Everything),
        ruled("knows-missed", again, |helps| {
            if helps > 0.0 {
                Back::UntilRight
            } else {
                Back::Never
            }
        }),
        ruled("knows-all", again, |helps| {
            if helps > 0.0 {
                Back::Everything
            } else {
                Back::Never
            }
        }),
        Planner::new("chooser", |map| Desk {
            chooser: Box::new(Study::new(map)),
            right: None,
        }),
        Planner::new("loop", |_| Desk {
            chooser: Box::new(Loop::default()),
            right: None,
        }),
        insight(aim),
    ]
}

/// Whether it can be the best policy of a world. The others are measured against that.
fn is_rule(name: &str) -> bool {
    !matches!(name, "chooser" | "loop" | "insight")
}

fn show(runs: &[Held], names: &[String]) {
    let share = |name: &String| -> Vec<f64> {
        let own = runs.iter().filter(|held| held.planner == *name);
        own.map(|held| 100.0 * held.share).collect()
    };
    let shares: Vec<Vec<f64>> = names.iter().map(share).collect();
    let best = (0..names.len())
        .filter(|at| is_rule(&names[*at]))
        .max_by(|one, other| mean(&shares[*one]).total_cmp(&mean(&shares[*other])))
        .unwrap_or(0);
    println!(
        "\n{}, {}: best {}",
        runs[0].world,
        runs[0].aim.name(),
        names[best]
    );
    for (name, own) in names.iter().zip(&shares) {
        let gaps: Vec<f64> = shares[best]
            .iter()
            .zip(own)
            .map(|(best, own)| best - own)
            .collect();
        let (regret, error) = mean_and_error(&gaps);
        let mine: Vec<&Held> = runs.iter().filter(|held| held.planner == *name).collect();
        let over = |of: &dyn Fn(&Held) -> &Vec<f64>, scale: f64| -> String {
            let stretches = 0..of(mine[0]).len();
            let each = stretches.map(|at| {
                let values: Vec<f64> = mine.iter().map(|held| of(held)[at]).collect();
                format!("{:3.0}", scale * mean(&values))
            });
            each.collect::<Vec<_>>().join(" ")
        };
        let minutes: Vec<f64> = mine.iter().map(|held| held.minutes).collect();
        println!(
            "  {name:<13} holds {:5.1}  regret {regret:5.1} ± {error:3.1}  {:4.0} min  by month {}  asked again {}  right ones repeated {:.0}",
            mean(own),
            mean(&minutes),
            over(&|held| &held.stretches, 100.0),
            over(&|held| &held.back, 100.0),
            100.0 * mean(&mine.iter().map(|held| held.repeats).collect::<Vec<_>>()),
        );
        let learned = (0..mine[0].learned.len()).map(|at| {
            let of = |kind: usize, part: fn((f64, f64)) -> f64| {
                let each = mine.iter().map(|held| part(held.learned[at][kind]));
                mean(&each.collect::<Vec<_>>())
            };
            let one = |kind| {
                format!(
                    "{:+.2}±{:.2}",
                    of(kind, |soon| soon.0),
                    of(kind, |soon| soon.1)
                )
            };
            format!("{} {}", one(0), one(1))
        });
        let learned: Vec<String> = learned.collect();
        if !learned.is_empty() && name == "chooser" {
            println!(
                "                learned, heard and read, month by month: {}",
                learned.join(" | ")
            );
        }
    }
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize, usual: u64| {
        words
            .get(at)
            .map_or(usual, |word| word.parse().expect("a seed"))
    };
    let seeds: Vec<u64> = (number(0, 1)..=number(1, 4)).collect();
    let is_wanted = |again: &Again| {
        let world = words.get(2).map_or("all", String::as_str);
        world == "all" || World::Spaced(*again).name() == world
    };
    let rules: Option<Vec<&str>> = words.get(3).map(|names| names.split(',').collect());
    let planners = |again: Again, aim: Aim| -> Vec<Planner> {
        let all = planners(again, aim).into_iter();
        let is_asked = |name: &str| rules.as_ref().is_none_or(|rules| rules.contains(&name));
        all.filter(|planner| is_asked(&planner.name)).collect()
    };
    let worlds: Vec<Again> = Again::ALL.into_iter().filter(is_wanted).collect();
    let names: Vec<String> = planners(Again::Flint, Aim::Test)
        .into_iter()
        .map(|planner| planner.name)
        .collect();
    let groups: Vec<(Again, Aim)> = worlds
        .iter()
        .flat_map(|&again| Aim::ALL.map(|aim| (again, aim)))
        .collect();
    let each = names.len() * seeds.len();
    let runs = bench::spread(
        groups.len() * each,
        || (),
        |at, ()| {
            let (again, aim) = groups[at / each];
            let (planner, seed) = (at % names.len(), at % each / names.len());
            held(&planners(again, aim)[planner], again, aim, seeds[seed])
        },
    );
    println!("seeds {seeds:?}");
    for runs in runs.chunks(each) {
        show(runs, &names);
    }
}
