//! Names given out by language packages. The core compares them and never looks inside.
use super::Refused;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fmt, num::NonZeroU32};

const MAX_NAME_BYTES: usize = 512;

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_NAME_BYTES
        && !text.starts_with('@')
        && !text.contains(['>', '#'])
        && !text.chars().any(char::is_control)
}

/// Serde and display through one textual form.
macro_rules! textual {
    ($name:ident) => {
        impl TryFrom<String> for $name {
            type Error = Refused;
            fn try_from(text: String) -> Result<Self, Refused> {
                Self::parse(&text)
            }
        }
        impl From<$name> for String {
            fn from(name: $name) -> Self {
                name.to_string()
            }
        }
    };
}

macro_rules! name {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(type = "string"))]
        pub struct $name(String);

        impl $name {
            pub fn parse(text: &str) -> Result<Self, Refused> {
                if is_name(text) {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(Refused::Name(text.chars().take(80).collect()))
                }
            }
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
        textual!($name);
    };
}

name!(
    /// Anything a package names: a spelling, a sound, a meaning, a rule, a movement.
    Dot
);
name!(
    /// One ability between two or more dots.
    Link
);
name!(
    /// One place of a link, such as the one that was asked for.
    End
);

/// A link with the end that was asked for. This is the only thing knowledge is about.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(type = "string"))]
pub struct LinkEnd {
    pub link: Link,
    pub end: End,
}

impl LinkEnd {
    pub fn parse(text: &str) -> Result<Self, Refused> {
        let refused = || Refused::LinkEnd(text.chars().take(80).collect());
        let (link, end) = text.split_once('>').ok_or_else(refused)?;
        Ok(Self {
            link: Link::parse(link).map_err(|_| refused())?,
            end: End::parse(end).map_err(|_| refused())?,
        })
    }
}

impl fmt::Display for LinkEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}>{}", self.link, self.end)
    }
}
textual!(LinkEnd);

/// One use of a link in an answer. Uses are numbered when an answer needs the link more than once.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LinkUse {
    pub of: LinkEnd,
    pub number: Option<NonZeroU32>,
}

impl LinkUse {
    pub fn parse(text: &str) -> Result<Self, Refused> {
        let Some((of, number)) = text.split_once('#') else {
            return Ok(Self {
                of: LinkEnd::parse(text)?,
                number: None,
            });
        };
        let number = number
            .parse()
            .map_err(|_| Refused::LinkEnd(text.chars().take(80).collect()))?;
        Ok(Self {
            of: LinkEnd::parse(of)?,
            number: Some(number),
        })
    }
}

impl fmt::Display for LinkUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.number {
            Some(number) => write!(f, "{}#{number}", self.of),
            None => self.of.fmt(f),
        }
    }
}
textual!(LinkUse);

/// 128 bits, as 32 lowercase hex digits.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EventId(String);

impl EventId {
    pub fn parse(text: &str) -> Result<Self, Refused> {
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        if text.len() == 32 && text.bytes().all(hex) {
            Ok(Self(text.to_owned()))
        } else {
            Err(Refused::EventId(text.chars().take(80).collect()))
        }
    }

    /// The same origin always gives the same id: a retried command, a review imported
    /// twice or on two devices, and a definition two devices wrote are each one event.
    #[must_use]
    pub fn of(kind: &str, origin: &[&str]) -> Self {
        let mut hash = Sha256::new();
        for part in std::iter::once(&kind).chain(origin) {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        let mut id = format!("{:x}", hash.finalize());
        id.truncate(32);
        Self(id)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
textual!(EventId);

/// Something events are put in order for: a link, or an earlier event that is changed.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Place {
    Link(LinkEnd),
    Event(EventId),
}

impl Place {
    pub fn parse(text: &str) -> Result<Self, Refused> {
        match text.strip_prefix('@') {
            Some(id) => EventId::parse(id).map(Self::Event),
            None => LinkEnd::parse(text).map(Self::Link),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link(link) => link.fmt(f),
            Self::Event(id) => write!(f, "@{id}"),
        }
    }
}
textual!(Place);
