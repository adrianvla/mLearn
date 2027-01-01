//! Why a command of the desktop did not work, as the screen can word it.
use mlearn_core::{Failure, Response};
use serde::{Serialize, Serializer};
use serde_json::Value;

#[derive(Debug)]
pub(crate) struct Told(pub(crate) Failure);

impl From<Failure> for Told {
    fn from(failure: Failure) -> Self {
        Self(failure)
    }
}
/// Nobody can act on a sentence, so it goes into the log and the screen gets its number.
impl From<String> for Told {
    fn from(sentence: String) -> Self {
        Self(mlearn_runtime::logged("desktop", &sentence))
    }
}
impl From<std::io::Error> for Told {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind::{PermissionDenied, QuotaExceeded, StorageFull};
        match error.kind() {
            StorageFull | QuotaExceeded => Failure::NoSpace.into(),
            PermissionDenied => Failure::NoPermission.into(),
            _ => error.to_string().into(),
        }
    }
}
impl From<&str> for Told {
    fn from(sentence: &str) -> Self {
        sentence.to_owned().into()
    }
}
/// For the tools that print it.
impl From<Told> for String {
    fn from(told: Told) -> Self {
        told.to_string()
    }
}
impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}
impl Serialize for Told {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let failure = self.0.clone();
        Response::Error { failure }.serialize(serializer)
    }
}

/// What another program printed. It names films, files and what was read, so it never gets into the log.
pub(crate) fn overheard(printed: &[u8]) {
    if cfg!(debug_assertions) && !printed.is_empty() {
        eprintln!("{}", String::from_utf8_lossy(printed));
    }
}

/// What the runtime answered, or why it did not answer that.
pub(crate) fn answer(raw: &str, expected: &str) -> Result<Value, Told> {
    let value: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if value["type"] == expected {
        return Ok(value);
    }
    Err(
        match serde_json::from_value::<Failure>(value["failure"].clone()) {
            Ok(failure) => failure.into(),
            Err(_) => format!("The runtime did not answer with {expected}").into(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_of_the_runtime_keeps_its_kind_up_to_the_screen() {
        let busy = r#"{"type":"error","failure":{"kind":"busy"}}"#;
        let refused = answer(busy, "ocr_page").unwrap_err();
        assert_eq!(serde_json::to_string(&refused).unwrap(), busy);
        assert!(answer(r#"{"type":"ocr_page"}"#, "ocr_page").is_ok());
        for strange in ["no answer", r#"{"type":"snapshot"}"#] {
            let refused = answer(strange, "ocr_page").unwrap_err();
            assert!(matches!(refused.0, Failure::Bug { .. }), "{refused}");
        }
    }
}
