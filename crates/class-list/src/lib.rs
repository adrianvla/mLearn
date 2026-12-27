//! Turns the word list of a class into a curriculum: a file that points at the words of a
//! language package. It knows no language; see the README.
pub mod curriculum;
pub mod language;
pub mod layout;
pub mod matching;
pub mod pack;
pub mod school;
pub mod staged;
pub mod table;
mod text;
mod xlsx;

/// The error is one plain sentence for the teacher.
pub type Result<T> = std::result::Result<T, String>;
