//! Where it says 70%, are 70% right?
use super::{Checked, table::table};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bin {
    pub forecast: f64,
    pub actual: f64,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chances {
    pub bins: [Bin; 10],
    pub gap: f64,
    /// The gap honest forecasts would show by chance alone.
    pub luck: f64,
}

/// For the entrant at that position, over the checks that `only` lets through.
pub fn chances(checks: &[Checked], entrant: usize, only: impl Fn(&Checked) -> bool) -> Chances {
    let mut bins = [Bin::default(); 10];
    for check in checks.iter().filter(|check| only(check)) {
        let forecast = check.forecasts[entrant];
        let bin = &mut bins[((forecast * 10.0) as usize).min(9)];
        bin.forecast += forecast;
        bin.actual += f64::from(u8::from(check.right));
        bin.count += 1;
    }
    let total: usize = bins.iter().map(|bin| bin.count).sum();
    let (mut gap, mut luck) = (0.0, 0.0);
    for bin in bins.iter_mut().filter(|bin| bin.count > 0) {
        let count = bin.count as f64;
        bin.forecast /= count;
        bin.actual /= count;
        let weight = count / total as f64;
        gap += weight * (bin.forecast - bin.actual).abs();
        let spread = bin.forecast * (1.0 - bin.forecast) / count;
        luck += weight * (std::f64::consts::FRAC_2_PI * spread).sqrt();
    }
    Chances { bins, gap, luck }
}

impl Chances {
    pub fn table(&self) -> String {
        let row = |(at, bin): (usize, &Bin)| {
            vec![
                format!("{}-{}%", at * 10, at * 10 + 10),
                format!("{:.3}", bin.forecast),
                format!("{:.3}", bin.actual),
                bin.count.to_string(),
            ]
        };
        let rows: Vec<_> = self.bins.iter().enumerate().map(row).collect();
        let bins = table(&["said", "forecast", "right", "count"], &rows);
        format!("{bins}gap {:.4}, luck alone {:.4}\n", self.gap, self.luck)
    }
}
