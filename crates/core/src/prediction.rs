//! Two-state retrieval model. Parameters are engineering priors, not fitted language effects.
//! For the measurement/transition distinction see Corbett & Anderson, DOI 10.1007/BF01099821.
use serde::{Deserialize, Serialize};

pub const PREDICTOR_VERSION: u32 = 1;
const DAY_SECONDS: u32 = 86_400;
const RETENTION_HALF_LIFE_DAYS: f64 = 30.0;
const VALIDATED_EMISSIONS: (f64, f64) = (0.90, 0.15);
const SELF_REPORT_EMISSIONS: (f64, f64) = (0.80, 0.25);

#[derive(Clone, Copy)]
pub struct RetrievalObservation {
    pub at: i64,
    pub fluent: bool,
    pub validated: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum PredictionHistory {
    RetainedReplay,
    CompatibleCheckpoint,
    RecentOnly,
}

/// One checkpoint belongs to exactly one package revision, key and direction.
/// The projection owner must verify that corrections did not invalidate its prefix.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RetrievalCheckpoint {
    version: u32,
    at: i64,
    retained: [f64; 3],
    measurements: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct RetrievalPrediction {
    pub chance: f64,
    /// Prior sensitivity band, not a calibrated confidence interval.
    pub lower: f64,
    pub upper: f64,
    pub measurements: u32,
    pub history: PredictionHistory,
}

fn decay(from: i64, to: i64) -> f64 {
    let elapsed = u32::try_from(to.saturating_sub(from).max(0)).unwrap_or(u32::MAX);
    2f64.powf(-f64::from(elapsed) / f64::from(DAY_SECONDS) / RETENTION_HALF_LIFE_DAYS)
}

fn posterior(retained: f64, fluent: bool, emissions: (f64, f64)) -> f64 {
    let (known, novel) = if fluent { emissions } else { (1.0 - emissions.0, 1.0 - emissions.1) };
    let evidence = retained * known;
    // The learner can change outside recorded work. Never make either state
    // mathematically impossible after a long streak of identical responses.
    (evidence / (evidence + (1.0 - retained) * novel)).clamp(1e-6, 1.0 - 1e-6)
}

/// Pure chronological replay. Missing, assisted and retracted rows do not enter
/// this kernel. No observed result is itself a transition caused by instruction.
pub fn retrieval_checkpoint(
    recent: &[RetrievalObservation],
    previous: Option<RetrievalCheckpoint>,
    older_unavailable: bool,
) -> Option<(RetrievalCheckpoint, PredictionHistory)> {
    let compatible = previous.filter(|state| {
        state.version == PREDICTOR_VERSION
            && state.retained.iter().all(|p| (0.0..=1.0).contains(p))
            && state.retained.windows(2).all(|pair| pair[0] <= pair[1])
            && state.measurements > 0
            && recent.first().is_none_or(|row| row.at >= state.at)
    });
    let (mut state, history) = match compatible {
        Some(state) => (state, PredictionHistory::CompatibleCheckpoint),
        None => {
            let at = recent.first()?.at;
            let incomplete = older_unavailable || previous.is_some();
            let (retained, history) = if incomplete {
                ([0.05, 0.50, 0.95], PredictionHistory::RecentOnly)
            } else {
                ([0.20, 0.50, 0.80], PredictionHistory::RetainedReplay)
            };
            (RetrievalCheckpoint { version: PREDICTOR_VERSION, at, retained, measurements: 0 }, history)
        }
    };
    for observation in recent {
        let emissions = if observation.validated { VALIDATED_EMISSIONS } else { SELF_REPORT_EMISSIONS };
        let retention = decay(state.at, observation.at);
        state.retained = state.retained.map(|p| posterior(p * retention, observation.fluent, emissions));
        // A corrected wall clock cannot move the model backwards.
        state.at = state.at.max(observation.at);
        state.measurements = state.measurements.saturating_add(1);
    }
    Some((state, history))
}

impl RetrievalCheckpoint {
    /// Whether an answer given at this time belongs before the last one counted here.
    pub fn is_past(&self, at: i64) -> bool {
        at < self.at
    }

    pub fn prediction(self, at: i64, history: PredictionHistory) -> RetrievalPrediction {
        let [lower, chance, upper] = self.retained.map(|p| {
            let (known, novel) = SELF_REPORT_EMISSIONS;
            novel + (known - novel) * p * decay(self.at, at)
        });
        RetrievalPrediction { chance, lower, upper, measurements: self.measurements, history }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_continuation_agrees_with_replay_and_rejects_unknown_parameters() {
        let rows = [
            RetrievalObservation { at: 10, fluent: true, validated: false },
            RetrievalObservation { at: 500, fluent: false, validated: true },
        ];
        let (prefix, _) = retrieval_checkpoint(&rows[..1], None, false).unwrap();
        let (full, _) = retrieval_checkpoint(&rows, None, false).unwrap();
        let (resumed, history) = retrieval_checkpoint(&rows[1..], Some(prefix), true).unwrap();
        assert_eq!(history, PredictionHistory::CompatibleCheckpoint);
        assert!((full.prediction(800, history).chance - resumed.prediction(800, history).chance).abs() < 1e-12);

        let previous = RetrievalCheckpoint { version: 0, ..prefix };
        let (approx, history) = retrieval_checkpoint(&rows[1..], Some(previous), true).unwrap();
        assert_eq!(history, PredictionHistory::RecentOnly);
        assert_eq!(approx.prediction(800, history).measurements, 1);
        assert!(retrieval_checkpoint(&[], Some(previous), true).is_none());
    }

    #[test]
    fn chronological_holdout_reports_brier_against_last_result() {
        // Frozen scenario traces, not human data or generated by the model. The
        // first four rows initialize; each tail prediction precedes its outcome.
        let histories = [
            [(0, false), (1, false), (2, true), (3, true), (4, true), (5, false), (6, true), (45, false)],
            [(0, true), (1, true), (2, true), (3, false), (4, true), (5, true), (25, false), (26, true)],
            [(0, false), (1, false), (2, false), (3, true), (4, false), (5, false), (8, false), (9, true)],
        ];
        let mut model = 0.0;
        let mut baseline = 0.0;
        let mut early_rate = 0.0;
        let mut n = 0;
        for history in histories {
            let rows = history.map(|(day, fluent)| RetrievalObservation {
                at: day * i64::from(DAY_SECONDS), fluent, validated: false,
            });
            let initial = rows[..4].iter().filter(|row| row.fluent).fold(1.0, |n, _| n + 1.0) / 6.0;
            for (index, held_out) in rows.iter().enumerate().skip(4) {
                let (state, basis) = retrieval_checkpoint(&rows[..index], None, false).unwrap();
                let estimate = state.prediction(held_out.at, basis).chance;
                let last = if rows[index - 1].fluent { 0.80 } else { 0.25 };
                let actual = if held_out.fluent { 1.0 } else { 0.0 };
                model += (estimate - actual).powi(2);
                baseline += (last - actual).powi(2);
                early_rate += (initial - actual).powi(2);
                n += 1;
            }
        }
        println!("chronological fixture n={n}; Brier predictor={:.4}, last-result={:.4}, early-rate={:.4}",
            model / f64::from(n), baseline / f64::from(n), early_rate / f64::from(n));
        assert_eq!(n, 12);
        assert!(model < baseline);
    }
}
