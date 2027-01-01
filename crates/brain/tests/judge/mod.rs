//! Scores forecasters and choosers on made-up learners. Fixed on 25 December 2026, before
//! any result of a model was seen. Lines are not moved afterwards.
//!
//! **Common rules.** A forecaster first takes the whole past. Then the learner gets checks
//! in the environment "check". Each forecast is taken before the answer exists, and the
//! forecaster takes the answer afterwards. Only parts judged by the package count; an answer
//! is right if all its parts are. Every entrant sees the same learner and the same answers.
//! Default: seeds 1 to 10.
//!
//! **Checks** ([`course`]): 120 per learner, 20 on each of days 0, 1, 3, 7, 14 and 30. Four of
//! five are about links asked before. 55% are typed, 20% have four options, 10% come with half
//! a hint, 10% need two links together, 5% can be reached in two ways.
//!
//! **Honest chances** ([`chances`]): ten equal bins. The gap is the count-weighted mean of
//! |mean forecast - share right|. "Luck" is the gap perfectly honest forecasts would show on
//! average with these counts. Pass: gap at most [`HONEST`] overall, at most [`HONEST_WORLD`]
//! in every world alone, and at most [`HONEST_BACK`] on the first 30 checks after the break.
//!
//! **Quality** ([`quality`]): log loss and Brier score, lower is better. Forecasts are clipped
//! to 0.001..0.999 only inside the log. Per seed the mean difference to the reference is
//! taken; its standard error is that of these seed means. Clearly better: below 0 by more than
//! two errors. Clearly worse: above 0 by more than two errors and by more than [`MATTERS`] in
//! log loss. Pass: clearly better than the average, and not clearly worse than the plain
//! curve, in every world.
//!
//! **Break** ([`pause`]): the stopped learner and the one abroad get the same 40 checks at the
//! same times. 60 other links they were asked about before are never checked. A forecast is on
//! the right side if its mean over these 60 is nearer to that learner's real mean than to the
//! other's. The result is the smallest number of checks from which on, up to all 40, this
//! holds for 90% of seeds, for each of the two. Pass: at most [`TOLD_APART`] for both, in
//! every world.
//!
//! **Identical** ([`identical`]): two numbers differ if they are more than two combined
//! standard errors apart. Pass: at most [`INVENTED`] of the shared numbers differ after the past.
//! **Changing** ([`change`]): the same comparison between the turn and the end of the past.
//! Pass: some number moved in at least 80% of seeds, and the share that moved is at least
//! twice that of someone who did not change (a twin in the same world).
//!
//! **Mix-up** ([`mix_ups`]): a miss is an answer with a wrong part that needs a link of the
//! planted pair. After each, the named pairs are read. If the past was not enough, up to 40
//! checks alternate between both links, typed and as a choice that offers the other. Learners
//! without a planted pair get 40 ordinary checks. A named pair is wrong if the learner does
//! not really mix it up; order in a pair does not matter. Pass: found in 90% of seeds, after a
//! median of at most [`FOUND_AFTER`] misses, and on average at most [`FALSE_ALARMS`] wrong
//! pairs per learner.
//!
//! **Episode** ([`episode`]): 24 minutes, 300 moments, one to three possible probes at each,
//! half a minute lost per interruption. Pass: nothing is asked at [`QUIET`] of moments or more.
//! **Deadline** ([`deadline`]): 40 menus are decided without a deadline, with one in a week,
//! and without again, with no answer in between. Pass: the last round equals the first, and
//! equals a chooser that never heard of the deadline, in every choice and every forecast bit.
//!
//! **Goal** ([`goal`]): 40 links whose real chance in a week is below 0.6, drawn at random and
//! filled up with the next weakest if there are fewer. Met from the start: 0 minutes. At noon
//! each day the chooser may use up to [`DAILY`] minutes; asking nothing ends the day. Done when
//! the real mean chance over these links, one week later without study, is [`TARGET`] or more.
//! After [`CAP`] minutes or [`DAYS`] days it counts as not reached, with [`CAP`] minutes. Judged
//! on [`GOAL_LEARNERS`]; others may have no way to reach it. Pass: fewer minutes than each
//! reference in every world, by more than two standard errors over all learners and seeds there.
//!
//! **Again** ([`held`]): the worlds of [`Again`](crate::learners::Again) with three aims each. The same
//! learner studies the same minutes a day under every chooser. What is measured is the real chance of
//! everything that is wanted, at the test or as the mean over [`HALF_YEAR`] days, each before that day's
//! study. The best policy of a world is the best of the rules in `bench/rules.rs`. Two of them know
//! with which links another try on the same day helps at that moment, because in some worlds no single
//! rule is right. What a chooser holds less than the best policy is its regret. No rule is the best
//! there can be, so the regret is also given against [`insight`], which reads every memory as it is. In the month of one
//! kind the study ends before a world turns, so there only the first half of such a world is seen.
#![allow(
    dead_code,
    unused_imports,
    reason = "each test program uses another part of this"
)]
mod again;
mod asks;
mod chances;
mod course;
mod episode;
mod goal;
mod insight;
mod mixed;
mod numbers;
mod pause;
mod quality;
mod seat;
mod simple;
mod table;

pub use again::{Aim, HALF_YEAR, Held, STRETCH, held, helps};
pub use chances::{Chances, chances};
pub use course::{Checked, course};
pub use episode::{Deadline, Episode, deadline, episode};
pub use goal::{Study, compare, goal, studies_table};
pub use insight::insight;
pub use mixed::{MixUp, mix_ups, mix_ups_table};
pub use numbers::{Moved, change, identical};
pub use pause::{Pause, pause, pauses_table};
pub use quality::{Quality, quality, quality_table};
pub use seat::{Case, Desk, Entrant, Planner, Real, Seat, both, cases};
pub use simple::random_chooser;
pub use table::{mean, mean_and_error};

pub const HONEST: f64 = 0.03;
pub const HONEST_WORLD: f64 = 0.06;
pub const HONEST_BACK: f64 = 0.06;
pub const MATTERS: f64 = 0.005;
pub const TOLD_APART: usize = 20;
pub const INVENTED: f64 = 0.1;
pub const FOUND_AFTER: usize = 5;
pub const FALSE_ALARMS: f64 = 0.1;
pub const QUIET: f64 = 0.9;
pub const TARGET: f64 = 0.8;
pub const DAILY: f64 = 10.0;
pub const CAP: f64 = 1200.0;
pub const DAYS: usize = 120;
pub const GOAL_LEARNERS: [&str; 4] = ["twin one", "heritage", "mixed up", "signer"];
pub const SEEDS: [u64; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
