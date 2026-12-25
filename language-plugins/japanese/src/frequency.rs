//! How often a word is met. JMdict gives the most frequent 24,000 words of a newspaper a class of
//! 500 words each, "nf01" to "nf48", and no count. The dictionary of this package has the class only
//! where it is about the whole word (`news_class` in `tools/prepare-japanese.py`): verbs, adjectives
//! and words usually written in kana have none, and that does not mean that they are rare.

/// Times per million words of running text, for each class from the first. This is the median word
/// of the class in the list the classes come from: 60.5 million words of the Mainichi Shimbun, four
/// years of the 1990s, counted by Alexandre Girardi (public domain). Eight of ten words of a class
/// are within a factor of two and a half of it. `tools/measure-japanese-frequency.py` computes them.
const PER_MILLION: [f64; 48] = [
    180.0, 79.0, 48.3, 33.2, 24.1, 18.4, 14.9, 11.9, 9.9, 8.4, 7.16, 6.22, 5.31, 4.65, 4.13, 3.65,
    3.27, 2.94, 2.66, 2.4, 2.15, 1.94, 1.77, 1.6, 1.45, 1.34, 1.22, 1.12, 1.04, 0.96, 0.88, 0.81,
    0.76, 0.71, 0.64, 0.61, 0.56, 0.53, 0.48, 0.45, 0.41, 0.38, 0.36, 0.33, 0.31, 0.28, 0.26, 0.26,
];

pub(super) fn per_million(class: usize) -> Option<f64> {
    PER_MILLION.get(class.checked_sub(1)?).copied()
}
