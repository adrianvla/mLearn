//! What somebody typed: the words it is a form of, or those it may be a slip of.
use crate::{
    analyses::{self, How, Reading},
    lexicon::{Lexicon, Line, fold},
    links,
    notes::written,
    read::named,
};
use mlearn_core::package::{FoundItem, MAX_CLOSE, TypedPage, TypedRequest};
use mlearn_language_sdk::slips::slips;
use std::{cmp::Reverse, rc::Rc};

/// So many spellings are looked up to find the most usual word among them.
const COMPARED: usize = 40;
/// So many vowels of a text can have lost their dots.
const VOWELS: usize = 4;

/// The spellings of a folded text whose vowels lost their dots, as on a keyboard without them.
fn with_dots(text: &str) -> Vec<String> {
    let dots = |letter: char| match letter {
        'a' => Some('ä'),
        'o' => Some('ö'),
        'u' => Some('ü'),
        _ => None,
    };
    let mut all = vec![String::new()];
    let mut vowels = 0;
    for letter in text.chars() {
        let dotted = dots(letter).filter(|_| vowels < VOWELS);
        vowels += usize::from(dotted.is_some());
        let also = dotted.map(|dotted| {
            let each = all.iter();
            each.map(|start| format!("{start}{dotted}")).collect::<Vec<_>>()
        });
        all.iter_mut().for_each(|start| start.push(letter));
        all.extend(also.into_iter().flatten());
    }
    all.retain(|spelled| spelled != text);
    all
}

/// The most usual word first.
fn words(lexicon: &Lexicon<'_>, spelled: &[String]) -> Result<Vec<Rc<Line>>, String> {
    let mut lines = Vec::new();
    for spelled in spelled.iter().take(COMPARED) {
        lines.extend(lexicon.lines(spelled)?.iter().cloned());
    }
    lines.sort_by_key(|line| Reverse(line.weight));
    Ok(lines)
}

/// How often a word is met beside the likeliest one before anybody means it: one time in so many.
/// *Haus* can also be the genitive of *der Hau*. Two words a learner has to tell apart, such as
/// *der See* and *die See*, are far closer to each other.
const RARER: u32 = 50;

/// What a spelling can be, the most usual first.
struct Fit {
    line: Rc<Line>,
    often: u32,
    /// The word itself is written with *ß* or with dots, also if the dictionary lists this spelling.
    is_respelled: bool,
}

fn fits(readings: &[Reading], text: &str, lexicon: &Lexicon<'_>) -> Result<Vec<Fit>, String> {
    let small = text.to_lowercase();
    let mut spelled = lexicon.lines(&fold(text))?.to_vec();
    if let Some(dotted) = analyses::umlauts(text) {
        spelled.extend(lexicon.lines(&fold(&dotted))?.iter().cloned());
    }
    let mut fits: Vec<Fit> = Vec::new();
    for one in readings {
        let line = &one.line;
        if fits.iter().any(|fit| fit.line.id == line.id) {
            continue;
        }
        let same = spelled.iter().filter(|other| other.id == line.id);
        let weights = |is_typed: bool| {
            let each = same.clone();
            let each = each.filter(|other| (other.spelling.to_lowercase() == small) == is_typed);
            each.map(|other| other.weight).sum::<u32>()
        };
        let (typed, other) = (weights(true), weights(false));
        fits.push(Fit {
            line: line.clone(),
            often: typed + other,
            is_respelled: matches!(one.how, How::Sharp | How::Umlaut) || other > typed,
        });
    }
    fits.sort_by_key(|fit| Reverse(fit.often));
    let most = fits.first().map_or(0, |fit| fit.often);
    fits.retain(|fit| fit.often.saturating_mul(RARER) >= most);
    Ok(fits)
}

pub fn typed(request: &TypedRequest, lexicon: &Lexicon<'_>) -> Result<TypedPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let form = written(&request.text);
    let mut page = TypedPage {
        exact: Vec::new(),
        close: Vec::new(),
    };
    if links::has_expression(form.whole, lexicon)? {
        let item = links::expression_dot(form.whole)?;
        page.exact.push(FoundItem {
            dots: vec![item.clone()],
            item,
            hints: Vec::new(),
        });
        return Ok(page);
    }
    let text = if form.article.is_some() { form.bare } else { form.whole };
    let mut readings = analyses::find(lexicon, text)?;
    // The article tells *der See* from *die See*. The plural of every word has *die*.
    if let Some(article) = &form.article {
        analyses::keep(&mut readings, |one| one.line.mark() == Some(article.as_str()));
    }
    // *haus* is *Haus*, and *essen* is two words. But *Strasse* and *schoen* only stand for others,
    // as *schon* and *schön* are two words as well.
    let fits = fits(&readings, text, lexicon)?;
    if !fits.is_empty() && !fits.iter().any(|fit| fit.is_respelled) {
        page.exact = fits.iter().map(|fit| named(&fit.line)).collect::<Result<_, _>>()?;
        return Ok(page);
    }
    let mut near: Vec<_> = fits.into_iter().map(|fit| fit.line).collect();
    let folded = fold(text);
    if near.is_empty() {
        near = words(lexicon, &with_dots(&folded))?;
    }
    if near.is_empty() {
        let keys = |prefix: &str, after: Option<&str>, limit| lexicon.keys(prefix, after, limit);
        near = words(lexicon, &slips("form/", &folded, &keys)?)?;
    }
    // *über* is three words. A learner who wrote *Uber* means the spelling, so the most usual of them
    // stands for it, and there is room for another one.
    let mut spelled: Vec<&str> = Vec::new();
    for line in &near {
        if page.close.len() < MAX_CLOSE && !spelled.contains(&line.lemma()) {
            spelled.push(line.lemma());
            page.close.push(line.names()?.item.clone());
        }
    }
    Ok(page)
}
