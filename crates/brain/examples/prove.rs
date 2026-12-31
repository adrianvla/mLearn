//! Judges the library on made-up learners and prints the numbers of the report.
//!
//! `cargo run --release -p mlearn-brain --example prove -- [section] [world]`
//!
//! Sections: chances, break, numbers, mix-ups, episode, goal, speed. Without one: all.
#[path = "../tests/bench/mod.rs"]
mod bench;
#[path = "../tests/judge/mod.rs"]
mod judge;
#[path = "../tests/learners/mod.rs"]
mod learners;

use bench::models::{Average, LastAnswer, Model, Overdue, Part, Study};
use judge::*;
use mlearn_brain::Brain;
use mlearn_core::Environment;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const THREADS: usize = 4;
const MODELS: [&str; 7] = [
    "average",
    "last answer",
    "plain curve",
    "without links",
    "with links",
    "library",
    "oracle",
];
const CURVE: usize = 2;
const LIBRARY: usize = 5;

fn entrants() -> Vec<Entrant> {
    let part = |name, part| Entrant::new(name, move |map| Box::new(Model::new(map, part)));
    vec![
        Entrant::new(MODELS[0], |map| Box::new(Average::new(map))),
        Entrant::new(MODELS[1], |map| Box::new(LastAnswer::new(map))),
        part(MODELS[CURVE], Part::Curve),
        part(MODELS[3], Part::Personal),
        part(MODELS[4], Part::Linked),
        part(MODELS[LIBRARY], Part::Whole),
        Entrant::oracle(),
    ]
}

fn planners() -> Vec<Planner> {
    let library = Planner::new("library", |map| {
        let study = Study::new(map);
        let right = study.right();
        Desk {
            chooser: Box::new(study),
            right: Some(right),
        }
    });
    let overdue = Planner::new("overdue", |map| Desk {
        chooser: Box::new(Overdue::new(map)),
        right: None,
    });
    vec![library, overdue, random_chooser(1)]
}

/// Runs one job for every number below `count`, on a few threads, in a fixed order.
fn spread<T: Send>(count: usize, job: impl Fn(usize, &[Case]) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, T)> = std::thread::scope(|scope| {
        let work = || {
            let cases = cases(learners::USUAL);
            let mut own = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    return own;
                }
                own.push((at, job(at, &cases)));
            }
        };
        let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(work)).collect();
        let done = threads.into_iter().map(|thread| thread.join());
        done.flat_map(|own| own.expect("a job failed")).collect()
    });
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, result)| result).collect()
}

/// The positions of the cases that are wanted.
fn wanted(world: Option<&str>, learner: Option<&str>) -> Vec<usize> {
    let all = cases(learners::USUAL);
    let is_wanted = |case: &Case| {
        world.is_none_or(|world| case.world == world)
            && learner.is_none_or(|learner| case.learner == learner)
    };
    (0..all.len()).filter(|at| is_wanted(&all[*at])).collect()
}

fn verdict(is_passed: bool) -> &'static str {
    if is_passed { "PASS" } else { "FAIL" }
}

fn show_chances(world: Option<&str>) {
    let cases = wanted(world, None);
    let runs = cases.len() * SEEDS.len();
    let checks: Vec<Checked> = spread(runs, |at, all| {
        let case = &all[cases[at / SEEDS.len()]];
        course(
            &entrants(),
            std::slice::from_ref(case),
            &[SEEDS[at % SEEDS.len()]],
        )
    })
    .concat();
    println!("\n## 1. Honest chances: the library");
    let all = chances(&checks, LIBRARY, |_| true);
    print!("{}", all.table());
    println!("{} at most {HONEST}", verdict(all.gap <= HONEST));
    let back = chances(&checks, LIBRARY, |check| check.back);
    println!("\nFirst answers after the six months:\n{}", back.table());
    println!("{} at most {HONEST_BACK}", verdict(back.gap <= HONEST_BACK));
    let mut worlds: Vec<&str> = checks.iter().map(|check| check.world.as_str()).collect();
    worlds.dedup();
    worlds.sort_unstable();
    worlds.dedup();
    for world in &worlds {
        print!("{world}:");
        for (at, name) in MODELS.iter().enumerate() {
            let gap = chances(&checks, at, |check| check.world == *world).gap;
            print!("  {name} {gap:.3}");
            if at == LIBRARY {
                print!(" {}", verdict(gap <= HONEST_WORLD));
            }
        }
        println!();
    }
    println!("\n## 2. Quality against the plain curve");
    let entrants = entrants();
    let rows = quality(&checks, &entrants, MODELS[CURVE]);
    let whole: Vec<Quality> = rows
        .iter()
        .filter(|row| row.learner == "all")
        .cloned()
        .collect();
    print!("{}", quality_table(&whole));
    let average = quality(&checks, &entrants, MODELS[0]);
    for row in average
        .iter()
        .filter(|row| row.learner == "all" && row.entrant == "library")
    {
        println!(
            "{} better than the average in {}",
            verdict(row.is_better()),
            row.world
        );
    }
    for row in whole.iter().filter(|row| row.entrant == "library") {
        println!(
            "{} no worse than the curve in {}",
            verdict(!row.is_worse()),
            row.world
        );
    }
    for row in rows
        .iter()
        .filter(|row| row.entrant == "library" && row.is_worse())
    {
        println!(
            "worse for {} in {}: {:+.4}",
            row.learner, row.world, row.log_gap.0
        );
    }
    println!("\nWith links against without:");
    let links = quality(&checks, &entrants, MODELS[3]);
    let links: Vec<Quality> = links
        .into_iter()
        .filter(|row| row.learner == "all" && row.entrant == "with links")
        .collect();
    print!("{}", quality_table(&links));
}

fn show_break(world: Option<&str>) {
    let stopped = wanted(world, Some("stopped"));
    let rows = spread(stopped.len(), |at, all| {
        let stopped = &all[stopped[at]];
        let same = |case: &&Case| case.learner == "abroad" && case.world == stopped.world;
        let abroad = all.iter().find(same).expect("both are in every world");
        pause(&entrants(), stopped, abroad, &SEEDS)
    })
    .concat();
    println!(
        "\n## 3. Told apart after the break\n{}",
        pauses_table(&rows)
    );
    for row in rows.iter().filter(|row| row.entrant == "library") {
        let soon = |needed: &Option<usize>| needed.is_some_and(|checks| checks <= TOLD_APART);
        println!("{} {}", verdict(row.needed.iter().all(soon)), row.world);
    }
}

fn show_numbers(world: Option<&str>) {
    println!("\n## 4. Identical learners, and one who changes");
    let library = || entrants().swap_remove(LIBRARY);
    let ones = wanted(world, Some("twin one"));
    let twins = spread(ones.len(), |at, all| {
        let one = &all[ones[at]];
        let same = |case: &&Case| case.learner == "twin other" && case.world == one.world;
        let other = all.iter().find(same).expect("twins share their worlds");
        (
            one.world.clone(),
            identical(&library(), one, other, &SEEDS),
            change(&library(), one, &SEEDS),
        )
    });
    for (world, moved, _) in &twins {
        let share = moved.share().unwrap_or(1.0);
        println!(
            "{} twins in {world}: {share:.3} differ",
            verdict(share <= INVENTED)
        );
    }
    let changing = wanted(world, Some("changing"));
    let changes = spread(changing.len(), |at, all| {
        let case = &all[changing[at]];
        (case.world.clone(), change(&library(), case, &SEEDS))
    });
    for (world, moved) in &changes {
        let twin = twins.iter().find(|(twin, ..)| twin == world);
        let calm = twin.and_then(|(_, _, moved)| moved.share()).unwrap_or(0.0);
        let share = moved.share().unwrap_or(0.0);
        let seeds = moved.seeds_differing as f64 / moved.seeds as f64;
        let is_passed = seeds >= 0.8 && share >= 2.0 * calm;
        println!(
            "{} changing in {world}: {share:.3} moved, twin {calm:.3}, in {seeds:.1} of seeds",
            verdict(is_passed)
        );
    }
}

fn show_mix_ups(world: Option<&str>) {
    let cases = wanted(world, None);
    let rows = spread(cases.len(), |at, all| {
        mix_ups(&entrants().swap_remove(LIBRARY), &all[cases[at]], &SEEDS)
    });
    println!("\n## 5. Mix-ups\n{}", mix_ups_table(&rows));
    for row in rows.iter().filter(|row| !row.misses.is_empty()) {
        let soon = row.median().is_some_and(|misses| misses <= FOUND_AFTER);
        println!(
            "{} found in {}",
            verdict(row.found() >= 0.9 && soon),
            row.world
        );
    }
    let wrong = rows.iter().map(|row| row.wrong).sum::<f64>() / rows.len() as f64;
    println!(
        "{} wrong pairs per learner: {wrong:.3}",
        verdict(wrong <= FALSE_ALARMS)
    );
}

fn show_episode(world: Option<&str>) {
    let cases = wanted(world, None);
    println!("\n## 6. An episode, and a deadline that goes away");
    let rows = spread(cases.len(), |at, all| {
        let (case, library) = (&all[cases[at]], planners().swap_remove(0));
        let evenings = SEEDS[..3]
            .iter()
            .map(|seed| episode(&library, case, *seed).quiet());
        let evenings: Vec<f64> = evenings.collect();
        let gone = deadline(&library, case, 1);
        (case.world.clone(), case.learner.clone(), evenings, gone)
    });
    let all: Vec<f64> = rows
        .iter()
        .flat_map(|(_, _, quiet, _)| quiet.clone())
        .collect();
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    let least = all.iter().copied().fold(1.0, f64::min);
    let low = all.iter().filter(|quiet| **quiet < QUIET).count();
    println!(
        "{} quiet {mean:.3}, least {least:.3}, below {QUIET}: {low} of {}",
        verdict(low == 0),
        all.len()
    );
    let left: usize = rows
        .iter()
        .map(|(.., gone)| gone.choices_changed + gone.forecasts_changed)
        .sum();
    let moved: usize = rows.iter().map(|(.., gone)| gone.choices_moved).sum();
    println!(
        "{} left behind by the deadline: {left}; choices it moved: {moved}",
        verdict(left == 0)
    );
}

fn show_goal(world: Option<&str>) {
    let cases: Vec<usize> = GOAL_LEARNERS
        .iter()
        .flat_map(|learner| wanted(world, Some(learner)))
        .collect();
    let runs = cases.len() * SEEDS.len();
    let studies = spread(runs, |at, all| {
        goal(
            &planners(),
            &all[cases[at / SEEDS.len()]],
            &[SEEDS[at % SEEDS.len()]],
        )
    })
    .concat();
    println!("\n## 7. Study minutes to the goal");
    let mut worlds: Vec<&String> = studies.iter().map(|study| &study.world).collect();
    worlds.sort_unstable();
    worlds.dedup();
    for world in worlds {
        let here: Vec<_> = studies
            .iter()
            .filter(|study| study.world == *world)
            .cloned()
            .collect();
        for planner in ["library", "overdue", "random"] {
            let own: Vec<_> = here
                .iter()
                .filter(|study| study.planner == planner)
                .collect();
            let minutes = own.iter().map(|study| study.minutes).sum::<f64>() / own.len() as f64;
            let reached = own.iter().filter(|study| study.reached).count();
            print!(
                "{world} {planner}: {minutes:.0} min, reached {reached}/{}",
                own.len()
            );
            if planner != "library" {
                let (gap, error) = compare(&here, "library", planner);
                print!(
                    "; library {gap:+.0} se {error:.0} {}",
                    verdict(gap < -2.0 * error)
                );
            }
            println!();
        }
    }
}

fn show_speed() {
    let (map, records) = learners::big(1);
    let (last, before) = records.split_last().expect("a long history");
    let mut brain = Brain::new(&map);
    let start = Instant::now();
    brain.take_all(before);
    let all = start.elapsed();
    let start = Instant::now();
    brain.take(last);
    let one = start.elapsed();
    println!(
        "\n## 8. Speed with {} events, {} links",
        records.len(),
        map.links.len()
    );
    println!(
        "{} everything again: {all:.2?}",
        verdict(all.as_secs_f64() < 10.0)
    );
    println!(
        "{} one more answer: {one:.2?}",
        verdict(one.as_secs_f64() < 0.005)
    );
    let mut late = Brain::new(&map);
    let at = records.len() - 1_000;
    late.take_all(records[..at].iter().chain(&records[at + 1..]));
    let start = Instant::now();
    late.take(&records[at]);
    println!(
        "     one that arrives 1,000 events late: {:.2?}",
        start.elapsed()
    );
    let now = last.event.moment(|_| false) + learners::DAY;
    let probes: Vec<_> = map
        .links
        .keys()
        .take(2_000)
        .map(|link| learners::probes::typed(&map, link))
        .collect();
    let review = mlearn_brain::Moment {
        environment: Environment::Review,
        interruption: 0.0,
    };
    let mut slowest = 0.0_f64;
    for seed in 0..20 {
        let start = Instant::now();
        std::hint::black_box(brain.next(&probes, &[], &review, now, seed));
        slowest = slowest.max(start.elapsed().as_secs_f64());
    }
    println!(
        "{} one choice among {}: {:.1} ms at most",
        verdict(slowest < 0.05),
        probes.len(),
        slowest * 1000.0
    );
}

fn main() {
    let mut words = std::env::args().skip(1);
    let (section, world) = (
        words.next().unwrap_or_else(|| "all".to_owned()),
        words.next(),
    );
    let world = world.as_deref();
    let start = Instant::now();
    let is = |name: &str| section == name || section == "all";
    if is("chances") {
        show_chances(world);
    }
    if is("break") {
        show_break(world);
    }
    if is("numbers") {
        show_numbers(world);
    }
    if is("mix-ups") {
        show_mix_ups(world);
    }
    if is("episode") {
        show_episode(world);
    }
    if is("goal") {
        show_goal(world);
    }
    if is("speed") {
        show_speed();
    }
    eprintln!("{section}: {:.0?}", start.elapsed());
}
