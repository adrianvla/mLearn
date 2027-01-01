//! What mLearn believes about the learner, as the screens read it: numbers and what they rest
//! on, never finished sentences. Nothing here is stored.
use crate::{
    ReviewEncounterId,
    history::{Got, LinkEnd, WritingTag},
};
use serde::{Deserialize, Serialize};

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

/// How many links one request may ask about.
pub const MAX_CHANCES: usize = 64;

record!(LinkAsked {
    link: LinkEnd,
    /// The kind of the link, as its item names it.
    kind: String,
});

record!(
    /// Some links of one language.
    LinkChanceQuery {
        package_id: String,
        links: Vec<LinkAsked>,
    }
);

/// What a chance rests on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ChanceBasis {
    /// The learner's own answers about this very link.
    Answers,
    /// It was never asked: what is usual for this learner and this kind of link.
    Usual,
    /// The same, although it was answered: it was worked out each time.
    WorkedOut,
    /// The same, although it was asked: with help, by luck or worked out, or it was passed over.
    Unproven,
}

record!(
    /// The newest answer that proves something about a link, or the learner's own word if that is newer.
    LastAnswer {
        /// In milliseconds since 1970.
        #[cfg_attr(feature = "typescript", ts(type = "number"))]
        at: i64,
        /// What was said to be known is right, and what was said to be unknown is wrong.
        got: Got,
        /// Nobody asked: the learner said so.
        said: bool,
    }
);

record!(
    /// How likely the learner manages a link right now, without help.
    LinkChance {
        link: LinkEnd,
        manages: f64,
        /// Where the chance lies two times out of three.
        #[cfg_attr(feature = "typescript", ts(type = "[number, number]"))]
        between: (f64, f64),
        basis: ChanceBasis,
        /// How many whole answers, and how many misses among them.
        answers: f64,
        misses: f64,
        /// Missing: it was never answered here without help.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        last: Option<LastAnswer>,
        /// How likely it could be worked out from `through`. Neither is part of the chance.
        /// Missing: nobody looked for a way, because nothing asks it or because that takes a
        /// moment longer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        works_out: Option<f64>,
        through: Vec<LinkEnd>,
    }
);

/// What a number about learning says.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum LearningTrait {
    KnownBefore,
    OrderMatters,
    Holds,
    OwnRatingWeaker,
    HasteWeaker,
    RatesHigh,
    PartHelpEnough,
    WorksOut,
}

record!(
    /// A number on the scale of log-odds, and how unsure it is.
    LearningValue {
        value: f64,
        error: f64,
    }
);

record!(LearningPoint {
    #[cfg_attr(feature = "typescript", ts(type = "number"))]
    at: i64,
    value: f64,
    error: f64,
});

record!(
    LearningLine {
        about: LearningTrait,
        /// The language it is about. Missing: all of them together.
        package_id: Option<String>,
        /// The kind of link in the package's own words. Missing: all kinds together.
        label: Option<String>,
        now: LearningValue,
        /// Every four weeks, oldest first.
        before: Vec<LearningPoint>,
        /// Too little data: the number is hardly surer than before the first answer.
        too_little: bool,
    }
);

record!(
    /// The longest pause, and how many of its days counted as forgetting.
    LearningPause {
        #[cfg_attr(feature = "typescript", ts(type = "number"))]
        began: i64,
        days: f64,
        forgotten_days: f64,
    }
);

record!(
    /// How this learner learns, and how that changed.
    LearningReport {
        lines: Vec<LearningLine>,
        pause: Option<LearningPause>,
    }
);

record!(
    MixUpGuess {
        link: LinkEnd,
        shown: String,
        /// How it sounds and what it means, where words that are written the same have to be told
        /// apart.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        sound: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        meaning: Option<String>,
    }
);

/// What the language package made of a text the learner typed. The text itself is saved already.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TypedGuess {
    /// It is a form of this word and of no other, so it counts until the learner takes that back.
    Taken { text: String, guess: MixUpGuess },
    /// It fits several words, or none and is close to these. Only the learner can say which.
    Offered {
        text: String,
        guesses: Vec<MixUpGuess>,
    },
}

record!(
    /// "What did you think it was?", about the part that was missed again.
    MixUpQuestion {
        encounter_id: ReviewEncounterId,
        link: LinkEnd,
        /// What stood on its card.
        cue: String,
        /// What the card showed as the answer, which stays in view beside the guesses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        answer: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<crate::Written>>"))]
        answer_writing: Vec<crate::Written>,
        /// The writing of the cue and of every guess, which are of the same kind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        writing: Option<WritingTag>,
        /// At most four, the likeliest mix-up first.
        guesses: Vec<MixUpGuess>,
        /// The language has a text that something else could be typed in.
        #[serde(default)]
        takes_text: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        typed: Option<TypedGuess>,
    }
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum MixUpAnswer {
    Guess { link: LinkEnd },
    Text { text: String },
    /// What was typed is none of the words it was taken for.
    AsWritten,
    Skip,
}
