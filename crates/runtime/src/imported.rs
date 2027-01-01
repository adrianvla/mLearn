//! Cards from elsewhere. Nothing in here knows a source: a reader for each of them makes rows of cells,
//! and only the contents of the cells decide what becomes of them.
pub(crate) mod layouts;
pub(crate) mod questions;
pub(crate) mod recognize;
#[cfg(test)]
mod tests;
pub(crate) mod work;
