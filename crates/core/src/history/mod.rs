//! What happened to the learner, once and unchanged, and the rules that read it.
//!
//! An [`Event`] is saved and never rewritten. Everything shown is worked out from
//! events by [`statements`] and [`Standing`]; no conclusion is stored as a fact.
//! See `docs/architecture/learner-history.md`.
mod check;
mod event;
mod lineage;
mod names;
mod need;
mod reader;
mod scaffold;
mod standing;

pub use event::*;
pub use lineage::Lineage;
pub use names::{Dot, End, EventId, Link, LinkEnd, LinkUse, Place, WritingTag};
pub use need::{All, Any, Need};
pub use reader::{
    Finding, LinkResult, Meetings, Outcome, PartNow, Record, Settled, Statement, meetings, settled,
    statements,
};
pub use scaffold::{Scaffold, ScaffoldKind, Share, ShownScaffold, given_away};
pub use standing::{KnowledgeState, Mark, Standing};

/// One event, as text.
pub const MAX_EVENT_BYTES: usize = 1024 * 1024;
/// How deep the alternatives of one judged part may nest.
pub const MAX_NEED_DEPTH: usize = 32;
/// The first moment that is no longer a plausible date, in milliseconds.
pub const END_OF_TIME: i64 = 253_402_300_800_000;

/// Why something is not a readable event. Storage keeps such a record and passes it on.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum Refused {
    #[error("not a name: {0:?}")]
    Name(String),
    #[error("not a link with its asked end: {0:?}")]
    LinkEnd(String),
    #[error("not an event id: {0:?}")]
    EventId(String),
    #[error("larger than {MAX_EVENT_BYTES} bytes")]
    TooLarge,
    #[error("a need is nested deeper than {MAX_NEED_DEPTH}")]
    TooDeep,
    #[error("null is not used")]
    Null,
    #[error("not an event: {0}")]
    Malformed(String),
    #[error("{0}")]
    Rule(&'static str),
}
