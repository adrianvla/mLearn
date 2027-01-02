//! What asking something is worth: how much more will be held on the days that count. Whenever a
//! wanted link is needed and does not come, it costs about as long as the question itself.
use crate::curve::{Curve, Grade};
use crate::habits::{Habits, Number, Pull, USUAL_DOUBT, USUAL_FADED, USUAL_HELP, USUAL_RECORD};
use crate::index::{Index, LinkId, Tree};
use crate::math::{chance, exp, ln, logit, sane};
use crate::pause::Elapsed;
use crate::state::{KEPT, LINKED, Own, State};

/// For how long something is wanted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub days: f64,
    /// Whether only the last of them counts, such as the day of a test.
    pub is_one_day: bool,
    /// Whether nothing counts after them.
    pub is_over: bool,
}

/// How much something is needed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Needed {
    pub this: f64,
    /// What an ordinary link of the same goals is needed, however often this one comes up.
    pub usual: f64,
}

/// How much a link is wanted.
#[derive(Clone, Debug)]
pub(crate) struct Want {
    /// For each goal: for how long, and how often the link is needed in that time.
    pub spans: Vec<(Span, Needed)>,
    /// Drawn by chance, from 0 to 1: below the share of words that are tried again only to find out what
    /// that brings, this is one of them.
    pub draw: f64,
    /// Another try right away that adds less than this is not worth it.
    pub least: f64,
    /// How many days ago it was last shown, by an answer or by anything else.
    pub seen: Option<f64>,
}

/// In questions, each as long as the one that is asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Worth {
    /// Saved by asking now.
    pub saves: f64,
    /// Lost by asking a day later.
    pub waiting: f64,
}

/// What is remembered of one record after any number of ordinary days. The same numbers as
/// `State::remembers`, put together once, because choosing looks at very many days.
struct Forecast {
    curve: Curve,
    base: f64,
    slope: f64,
    fading: f64,
    /// The doubt as a square form of 1, what the record says, and what has faded.
    doubt: [f64; 6],
}

impl Forecast {
    /// `more`: what is taken to come on top of the record, in log-odds.
    fn new(habits: &Habits, kind: usize, own: &Own, more: f64) -> Self {
        let at = |number| habits.at(number);
        let fixed: Pull = vec![
            (at(Number::Memory(kind)), 1.0),
            (at(Number::AllMemory), 1.0),
            (at(Number::OwnWord), -own.said),
            (at(Number::Haste), -own.haste),
        ];
        let record: Pull = vec![(at(Number::Slope(kind)), 1.0)];
        let faded: Pull = vec![
            (at(Number::Fading(kind)), -1.0),
            (at(Number::AllFading), -1.0),
        ];
        let both = |one: &Pull, other: &Pull| habits.shared(one, other);
        Self {
            curve: own.curve,
            base: habits.sum(&fixed) + USUAL_RECORD + own.tried(habits, kind) + more,
            slope: habits.sum(&record),
            fading: habits.sum(&faded),
            doubt: [
                both(&fixed, &fixed),
                both(&record, &record),
                both(&faded, &faded),
                2.0 * both(&fixed, &record),
                2.0 * both(&fixed, &faded),
                2.0 * both(&record, &faded),
            ],
        }
    }

    fn after(&self, days: f64) -> f64 {
        let record = logit(self.curve.after(days)) - USUAL_RECORD;
        let faded = ln(1.0 + days) - USUAL_FADED;
        let [one, records, fades, record_too, fades_too, both] = self.doubt;
        let doubt = one
            + record * (record_too + record * records + faded * both)
            + faded * (fades_too + faded * fades);
        let soften = libm::sqrt(1.0 + std::f64::consts::PI * doubt.max(0.0) / 8.0);
        sane(chance(
            (self.base + self.slope * record + self.fading * faded) / soften,
        ))
    }
}

impl Own {
    /// This link after one more answer. Who will judge it is not known, so it is taken to be judged
    /// like the ones before: otherwise a learner who rates themselves would seem to gain from any
    /// question, only because a checked answer says more.
    fn after(own: Option<&Self>, grade: Grade, elapsed: f64) -> Self {
        let Some(own) = own.filter(|own| own.weight > 0.0) else {
            return Self {
                weight: 1.0,
                ..Self::first(grade, 0, 0.0, 0.0)
            };
        };
        let (soon, sitting) = own.sat(grade, elapsed);
        Self {
            curve: own.curve.spaced(grade, elapsed),
            weight: own.weight + 1.0,
            soon,
            sitting,
            missed: own.began_missed(grade, elapsed),
            ..*own
        }
    }
}

/// How much better the chooser would do on average if it knew for sure whether something helps, when it
/// believes `helps` with this standard error and does what it believes. Close to 0 once it is sure. So often
/// it is worth finding out.
fn could_change(helps: f64, unsure: f64) -> f64 {
    if unsure <= 0.0 {
        return 0.0;
    }
    let far = helps.abs() / unsure;
    let here = exp(-far * far / 2.0) / libm::sqrt(std::f64::consts::TAU);
    let beyond = libm::erfc(far / std::f64::consts::SQRT_2) / 2.0;
    unsure * (here - far * beyond)
}

/// The answers that follow this one in a short plan, by the days between them. What is hard pays only
/// after a few of them.
const PLAN: [f64; 2] = [1.0, 3.0];

/// Nobody gains anything from less than one chance in a thousand, so it is not asked.
const CRUMB: f64 = 0.001;

/// The time until the end in four stretches: the middle of each, and its share.
const STRETCHES: [(f64, f64); 4] = [(0.025, 0.05), (0.125, 0.15), (0.35, 0.3), (0.75, 0.5)];

/// How many days from now so many answers of the plan take.
fn offset(steps: usize) -> f64 {
    PLAN[..steps].iter().sum()
}

impl Span {
    /// Whether so many answers of the plan come before nothing counts any more.
    fn has_room(self, steps: usize) -> bool {
        !self.is_over || offset(steps) < self.days
    }

    /// What of the plan has happened by a day, and how many days the day comes after that. For what goes on
    /// without an end the days are counted from the last answer, wherever that lies.
    fn by(self, steps: usize, day: f64) -> (usize, f64) {
        if !self.is_over {
            return (steps, day);
        }
        let done = (0..=steps)
            .rev()
            .find(|steps| offset(*steps) < day)
            .unwrap_or(0);
        (done, day - offset(done))
    }

    /// The days that count, each with its share.
    fn parts(self) -> Vec<(f64, f64)> {
        if self.is_one_day {
            return vec![(self.days, 1.0)];
        }
        STRETCHES
            .map(|(middle, share)| (middle * self.days, share))
            .to_vec()
    }
}

impl State {
    /// For each link of a question that is wanted. The same learner is compared with and without the
    /// question. What they manage now, it only makes last longer. What they do not manage would not
    /// have come back by itself, so the answer is all they get. Something hard pays only after a few
    /// answers, so a question is worth the best average of the short plan it starts.
    ///
    /// An answer can only gain what is not there. As long as that is less than what the question is worth
    /// by the curve, waiting makes it worth more. What was answered a moment ago has nothing to gain
    /// that way: it is worth asking again as far as another try right away helps this learner.
    pub fn worth(
        &self,
        index: &Index,
        tree: &Tree,
        now: i64,
        want: &dyn Fn(LinkId) -> Option<Want>,
    ) -> Vec<(LinkId, Worth)> {
        let views = self.views(index, tree, now);
        let each = views.iter().filter_map(|(link, view)| {
            let want = want(*link)?;
            let own = self.record(*link);
            let kind = index.links.get(*link).map_or(0, |info| info.kind);
            let elapsed = own.map(|own| self.pauses.between(own.last, now));
            let since = elapsed.as_ref().map_or(0.0, Elapsed::average);
            // What was shown yesterday is still partly there, so it is not gained again by asking once more.
            let fresh = own.map_or(0.0, |_| exp(-since));
            let forecast = |own: &Own| Forecast::new(&self.habits, kind, own, 0.0);
            // This answer, and the right ones that follow in the plan.
            let [good, miss] = [Grade::Good, Grade::Miss].map(|grade| {
                let mut each = vec![Own::after(own, grade, since)];
                for days in PLAN {
                    let next = Own::after(each.last(), Grade::Good, days);
                    each.push(next);
                }
                each.iter().map(forecast).collect::<Vec<_>>()
            });
            // Links between items count here: what can be worked out needs asking less.
            let manages = view.manages(LINKED);
            let unasked = |days: f64| {
                let later = elapsed.as_ref().map(|elapsed| elapsed.later(days));
                self.remembers(index, *link, own, later).0
            };
            let better = |step: usize, days: f64, without: f64| -> f64 {
                let lasts = (without / view.remembers).min(1.0);
                let right = good[step].after(days) - lasts;
                let wrong = miss[step].after(days) - fresh * without;
                manages * right.max(0.0) + (1.0 - manages) * wrong.max(0.0)
            };
            let missing = own.map_or(1.0, |own| {
                let sat = forecast(own).after(0.0);
                sat - view.remembers + (1.0 - fresh) * (1.0 - sat)
            });
            let mut worth = Worth {
                saves: 0.0,
                waiting: 0.0,
            };
            for (span, needed) in &want.spans {
                let parts = span.parts();
                let after = |step: usize| -> f64 {
                    let each = parts.iter();
                    each.map(|(day, share)| {
                        let (done, days) = span.by(step, *day);
                        share * better(done, days, unasked(*day))
                    })
                    .sum()
                };
                let first = after(0);
                let steps = (1..=PLAN.len()).filter(|step| span.has_room(*step));
                // The later answers of the plan do not need this one if it adds nothing itself.
                let plan = if first > 0.0 {
                    #[expect(clippy::cast_precision_loss, reason = "a few steps")]
                    let each = steps.map(|step| after(step) / (step + 1) as f64);
                    each.fold(first, f64::max)
                } else {
                    0.0
                };
                // What was just seen says nothing when it is asked now, so it is worth more every hour.
                let held = want.seen.map_or(0.0, Own::nearness);
                let is_time = plan <= missing;
                let plan = plan * (1.0 - held);
                let is_some = plan > CRUMB.max(held * want.least);
                let later = if is_time && is_some { plan } else { 0.0 };
                // What was passed over is not asked again until it was answered once more.
                let is_passed = |own: &Own| {
                    let given = self.given(*link);
                    given.is_some_and(|given| given.is_passed && given.until > own.last)
                };
                let again = own.filter(|own| !is_passed(own)).map_or(0.0, |own| {
                    self.again(own, kind, since, &want, (*span, *needed))
                });
                worth.saves += (needed.this * later).max(again);
                let waiting = (1.0 - held) * better(0, 0.5, unasked(0.5));
                worth.waiting += needed.this / span.days.max(1.0) * waiting;
            }
            Some((*link, worth))
        });
        each.collect()
    }

    /// What another try right after the last one adds on the days that count, whether the answers that
    /// follow on other days come or not. Much of it shows only in those, because they build on it.
    fn again(
        &self,
        own: &Own,
        kind: usize,
        since: f64,
        want: &Want,
        (span, needed): (Span, Needed),
    ) -> f64 {
        let parts = &span.parts();
        let (soon, _) = own.sat(Grade::Good, since);
        let more = own.more(soon);
        let (helps, unsure) = self.habits.soon(kind, own.missed);
        // Only after a miss, and once that day. What was right is most of what is asked, so trying it out would
        // cost far more than it could bring, and a second try would say little more.
        let changes = could_change(helps, unsure);
        // A new word that was missed for the first time has the most to gain, and what comes of it says the most.
        // So each of them is tried, less often only once this learner is known better than anybody at first.
        let is_new = own.weight <= 1.0;
        let often = if is_new {
            changes / could_change(USUAL_HELP, USUAL_DOUBT)
        } else {
            changes
        };
        let finds_out = own.missed && own.fresh < 0.5 && want.draw < often.min(0.999);
        let hoped = if finds_out {
            helps + 2.0 * unsure
        } else {
            helps
        };
        // A chance moves by at most a quarter of what is added to its log-odds, here and with every answer of the
        // plan. Most words were asked long ago, so this alone says that another try cannot be worth it.
        #[expect(clippy::cast_precision_loss, reason = "a few steps")]
        let most = (1 + PLAN.len()) as f64 / 4.0 * hoped * more;
        if most <= want.least {
            return 0.0;
        }
        let gain = |helps: f64| {
            let steps = (0..=PLAN.len()).filter(|steps| span.has_room(*steps));
            let gains = steps.map(|steps| {
                let plan = &PLAN[..steps];
                let held =
                    |more: f64| self.held(own, more, (kind, span.is_over), since, plan, parts);
                held(helps * more) - held(0.0)
            });
            gains.fold(0.0, f64::max)
        };
        let most = if hoped > 0.0 { gain(hoped) } else { 0.0 };
        if most <= want.least {
            return 0.0;
        }
        // What is found out is about the learner. So it counts no more for a word that comes up often, or its
        // second try would come before a rarer word was asked at all.
        let believed = needed.this * gain(helps.max(0.0));
        believed.max(needed.this.min(needed.usual) * most)
    }

    /// What is held on the days that count, if the answers of a plan follow as likely right or wrong as
    /// they are.
    fn held(
        &self,
        own: &Own,
        more: f64,
        (kind, is_over): (usize, bool),
        since: f64,
        plan: &[f64],
        parts: &[(f64, f64)],
    ) -> f64 {
        let forecast = Forecast::new(&self.habits, kind, own, more);
        let Some((next, rest)) = plan.split_first() else {
            let each = parts.iter();
            return each
                .map(|(days, share)| share * forecast.after(since + days))
                .sum();
        };
        let right = forecast.after(since + next);
        // Nothing counts after the end, so it comes nearer with every answer.
        let gone = if is_over { *next } else { 0.0 };
        let left = parts
            .iter()
            .map(|(days, share)| ((days - gone).max(0.0), *share));
        let left: Vec<_> = left.collect();
        let [good, miss] = [(Grade::Good, 1.0), (Grade::Miss, KEPT)].map(|(grade, kept)| {
            let own = Own::after(Some(own), grade, since + next);
            self.held(&own, kept * more, (kind, is_over), 0.0, rest, &left)
        });
        right * good + (1.0 - right) * miss
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_out_ends_once_it_is_sure() {
        let share = |unsure: f64| could_change(0.1, unsure);
        assert!(share(0.35) > 0.05 && share(0.35) < 0.15);
        assert!(share(0.1) < share(0.35) / 5.0 && share(0.03) < 1e-4);
        assert!((could_change(0.1, 0.2) - could_change(-0.1, 0.2)).abs() < 1e-12);
    }

    #[test]
    fn nothing_is_forecast_beyond_the_day_of_a_test() {
        let span = |days: f64| Span {
            days,
            is_one_day: true,
            is_over: true,
        };
        assert_eq!(span(2.0).by(1, 2.0), (1, 1.0));
        assert_eq!(span(5.0).by(2, 5.0), (2, 1.0));
        assert_eq!(span(0.04).by(0, 0.04), (0, 0.04));
        assert!(!span(1.0).has_room(1) && span(2.0).has_room(1) && !span(4.0).has_room(2));
        let lasting = Span {
            days: 2.0,
            is_one_day: false,
            is_over: false,
        };
        assert_eq!(lasting.by(2, 0.5), (2, 0.5));
    }

    #[test]
    fn a_forecast_says_the_same_as_the_record_itself() {
        let index = Index::new(&crate::Map::default());
        let state = State::new(&index);
        let own = Own {
            weight: 1.0,
            said: 0.4,
            haste: 0.3,
            soon: [0.0, 1.5],
            ..Own::first(Grade::Good, 0, 0.0, 0.0)
        };
        let forecast = Forecast::new(&state.habits, 0, &own, 0.0);
        for days in [0.01, 1.0, 30.0, 400.0] {
            let known = Some(Elapsed::known(days));
            let (remembers, ..) = state.remembers(&index, 0, Some(&own), known);
            let gap = forecast.after(days) - remembers;
            // Its doubt leaves out that of the soon tries, which moves a chance by very little.
            assert!(gap.abs() < 0.01, "after {days} days: {gap}");
        }
    }
}
