//! Log loss and Brier score, compared with a reference on the same answers.
use super::{
    Checked, Entrant, MATTERS,
    table::{mean, mean_and_error, table},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    pub world: String,
    /// "all": every learner of that world together.
    pub learner: String,
    pub entrant: String,
    pub log: f64,
    pub brier: f64,
    /// Own minus reference, and the standard error over seeds.
    pub log_gap: (f64, f64),
    pub brier_gap: (f64, f64),
}

impl Quality {
    pub fn is_better(&self) -> bool {
        self.log_gap.0 < -2.0 * self.log_gap.1
    }

    pub fn is_worse(&self) -> bool {
        self.log_gap.0 > (2.0 * self.log_gap.1).max(MATTERS)
    }
}

fn log_loss(chance: f64, right: bool) -> f64 {
    let chance = chance.clamp(0.001, 0.999);
    -(if right { chance } else { 1.0 - chance }).ln()
}

fn brier(chance: f64, right: bool) -> f64 {
    (chance - f64::from(u8::from(right))).powi(2)
}

pub fn quality(checks: &[Checked], entrants: &[Entrant], reference: &str) -> Vec<Quality> {
    let mut names = entrants.iter().map(|entrant| &entrant.name);
    let base = names.position(|name| name == reference);
    let base = base.expect("the reference is one of the entrants");
    let mut groups: BTreeSet<(&str, &str)> = BTreeSet::new();
    for check in checks {
        groups.insert((&check.world, &check.learner));
        groups.insert((&check.world, "all"));
    }
    let mut found = Vec::new();
    for (world, learner) in groups {
        let mut seeds: BTreeMap<u64, Vec<&Checked>> = BTreeMap::new();
        for check in checks {
            if check.world == world && (learner == "all" || check.learner == learner) {
                seeds.entry(check.seed).or_default().push(check);
            }
        }
        // The mean score of each seed.
        let scores = |entrant: usize, score: fn(f64, bool) -> f64| -> Vec<f64> {
            let of_seed = |checks: &Vec<&Checked>| {
                let each = checks.iter();
                let each = each.map(|check| score(check.forecasts[entrant], check.right));
                mean(&each.collect::<Vec<_>>())
            };
            seeds.values().map(of_seed).collect()
        };
        for (at, entrant) in entrants.iter().enumerate() {
            let against = |score| {
                let own = scores(at, score);
                let pairs = own.iter().zip(scores(base, score));
                let gaps: Vec<f64> = pairs.map(|(own, base)| own - base).collect();
                (mean(&own), mean_and_error(&gaps))
            };
            let (log, log_gap) = against(log_loss);
            let (brier, brier_gap) = against(brier);
            found.push(Quality {
                world: world.to_owned(),
                learner: learner.to_owned(),
                entrant: entrant.name.clone(),
                log,
                brier,
                log_gap,
                brier_gap,
            });
        }
    }
    found
}

pub fn quality_table(rows: &[Quality]) -> String {
    let gap = |(gap, error): (f64, f64)| format!("{gap:+.4} se {error:.4}");
    let row = |row: &Quality| {
        vec![
            row.world.clone(),
            row.learner.clone(),
            row.entrant.clone(),
            format!("{:.4}", row.log),
            gap(row.log_gap),
            format!("{:.4}", row.brier),
            gap(row.brier_gap),
        ]
    };
    let rows: Vec<_> = rows.iter().map(row).collect();
    let head = [
        "world",
        "learner",
        "entrant",
        "log loss",
        "to reference",
        "brier",
        "to reference",
    ];
    table(&head, &rows)
}
