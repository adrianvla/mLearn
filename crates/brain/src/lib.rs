//! What a learner probably manages now, what is worth asking, where they keep failing,
//! and how they learn. Worked out from the history alone, and never stored as a fact.
//!
//! The library knows links, kinds of links, needs, help and starting strengths. All of them
//! are named by the language package; nothing here looks inside a name.
mod given;

pub use given::{Ability, Ask, Goal, Map, Pair, Probe, Route, Setting};
