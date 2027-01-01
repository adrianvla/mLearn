//! What a learner probably manages now, what is worth asking, where they keep failing,
//! and how they learn. Worked out from the history alone, and never stored as a fact.
//!
//! The library knows links, kinds of links, needs, help and starting strengths. All of them
//! are named by the language package; nothing here looks inside a name.
mod asked;
mod brain;
mod choose;
mod curve;
mod evidence;
mod given;
mod habits;
mod index;
mod learning;
mod leech;
mod math;
mod meeting;
mod mix_up;
mod pause;
mod proof;
mod sitting;
mod state;
mod view;
mod worth;

pub use brain::{Brain, Chance, Why, order};
pub use choose::{Choice, NOTHING, RULE, Unasked};
pub use given::{AbilityFacts, Ask, Confusion, Goal, Inference, Map, Moment, Probe};
pub use learning::{Habit, Learning, Trait};
pub use leech::{Leech, LeechReason};
pub use mix_up::MixUp;
