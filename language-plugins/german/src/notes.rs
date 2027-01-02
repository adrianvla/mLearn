//! Somebody else's notes: what a field of them could be, and which word one is about.
use crate::{
    analyses::{self, How},
    lexicon::{Lexicon, Line, fold, is_article},
    links::{self, Met},
    words::{self, Kind},
};
use mlearn_core::{
    history::{Dot, End},
    package::{MatchPage, MatchRequest, NoteMatch, NoteText, SamplePage, SampleRequest},
};
use mlearn_language_sdk::notes::{fits, pieces};
use std::rc::Rc;

/// So many words of a value show whether it is German.
const LOOKED_AT: usize = 5;
/// So many words of a sentence are looked up, to find one form of a word in it.
const LOOKS: usize = 40;
/// So many words with one spelling are compared by what they mean.
const SAME: usize = 6;

/// A word as people write it on a card: *der Tisch, -e*, *Tisch, der*, *sich freuen*.
pub struct Written<'a> {
    /// All of it up to the first note about its forms.
    pub whole: &'a str,
    /// The same without the article or *sich*.
    pub bare: &'a str,
    pub article: Option<String>,
}

pub fn written(text: &str) -> Written<'_> {
    let text = text.trim();
    let (whole, rest) = text.split_once([',', ';', '(']).unwrap_or((text, ""));
    let whole = whole.trim_end();
    let article = |word: &str| Some(fold(word)).filter(|word| is_gender(word));
    let (bare, leading) = match whole.split_once(' ') {
        Some((first, bare)) if is_article(&fold(first)) || fold(first) == "sich" => {
            (bare.trim_start(), article(first))
        }
        _ => (whole, None),
    };
    let mut after = rest.split(|sign: char| !sign.is_alphabetic());
    let after = after.find(|word| !word.is_empty());
    Written {
        whole,
        bare,
        article: leading.or_else(|| after.and_then(article)),
    }
}

fn is_gender(word: &str) -> bool {
    matches!(word, "der" | "die" | "das")
}

/// What a written form can be.
enum Entry {
    Word(Rc<Line>),
    Expression(Dot),
}

impl Entry {
    fn item(&self) -> Result<Dot, String> {
        match self {
            Self::Word(line) => Ok(line.names()?.item.clone()),
            Self::Expression(item) => Ok(item.clone()),
        }
    }
}

/// The words with this form: those that are called so, and only without any those that have it as one of
/// their other forms.
fn words_of(form: &str, lexicon: &Lexicon<'_>) -> Result<Vec<Rc<Line>>, String> {
    let readings = analyses::find(lexicon, form)?;
    let called = |exact: bool| {
        let all = readings
            .iter()
            .filter(move |one| !exact || one.how == How::Exact);
        all.filter(|one| one.line.folded_lemma() == fold(form))
    };
    let mut lines: Vec<_> = called(true).map(|one| one.line.clone()).collect();
    if lines.is_empty() {
        lines.extend(called(false).map(|one| one.line.clone()));
    }
    if lines.is_empty() {
        lines.extend(readings.iter().map(|one| one.line.clone()));
    }
    if lines.is_empty() {
        let known = lexicon.known(&fold(form))?;
        let names = known.names.iter().filter(|name| name.spelling == form);
        lines.extend(names.cloned());
    }
    let mut seen = std::collections::BTreeSet::new();
    lines.retain(|line| seen.insert(line.id.clone()));
    Ok(lines)
}

fn entries(form: &Written<'_>, lexicon: &Lexicon<'_>) -> Result<Vec<Entry>, String> {
    if form.whole.is_empty() || form.whole.len() > 200 {
        return Ok(Vec::new());
    }
    let mut lines = words_of(form.whole, lexicon)?;
    if lines.is_empty() && links::has_expression(form.whole, lexicon)? {
        return Ok(vec![Entry::Expression(links::expression_dot(form.whole)?)]);
    }
    if lines.is_empty() && form.bare != form.whole && !form.bare.is_empty() {
        lines = words_of(form.bare, lexicon)?;
    }
    // The article tells *der See* from *die See*. The plural of every word has *die*.
    if let Some(article) = &form.article {
        let has = |line: &Rc<Line>| line.mark() == Some(article.as_str());
        if lines.iter().any(has) {
            lines.retain(has);
        }
    }
    Ok(lines.into_iter().map(Entry::Word).collect())
}

/// Phonetic signs, without what one dictionary writes and another leaves out.
fn phonetic(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['/', '[', ']']);
    let is_sign = |letter: char| "ʃʒŋəɐɪʊɛɔʏøːʁʀʔˈ".contains(letter);
    let extra = |letter: &char| !"ˈˌ.ː‿ \u{32f}\u{361}\u{329}".contains(*letter);
    let is_one = text.chars().any(is_sign) && !text.contains(' ');
    is_one.then(|| text.chars().filter(extra).collect())
}

/// Whether hardly any other language would write a word so.
fn is_own(word: &str) -> bool {
    let word = word.to_lowercase();
    let own = ["ä", "ö", "ü", "ß", "sch", "cht", "pf", "tz", "ung"];
    own.iter().any(|own| word.contains(own))
}

pub fn sample(request: &SampleRequest, lexicon: &Lexicon<'_>) -> Result<SamplePage, String> {
    request.check().map_err(|error| error.to_string())?;
    let mut page = SamplePage {
        words: 0,
        sounds: 0,
        texts: 0,
        own: 0,
    };
    for value in &request.values {
        page.sounds += u32::from(phonetic(value).is_some());
        let form = written(value);
        if !entries(&form, lexicon)?.is_empty() {
            page.words += 1;
            page.own += u32::from(form.article.is_some() || is_own(form.bare));
            continue;
        }
        let tokens = words::split(value);
        let all: Vec<_> = tokens
            .iter()
            .filter(|token| token.kind == Kind::Word)
            .collect();
        let looked: Vec<_> = all.iter().take(LOOKED_AT).collect();
        let mut found = 0;
        for token in &looked {
            found += usize::from(!lexicon.lines(&fold(&token.text))?.is_empty());
        }
        let is_text = u32::from(all.len() >= 3 && found * 5 >= looked.len() * 4);
        page.texts += is_text;
        page.own += is_text;
    }
    Ok(page)
}

/// The words that lead a meaning and say nothing, in the languages of the dictionaries.
fn idle(lexicon: &Lexicon<'_>) -> Vec<&'static str> {
    let packs = lexicon.packs.given.all_ready();
    let each = packs.flat_map(|pack| match pack.meaning_language.as_str() {
        "en" => &["to", "a", "an", "the", "be"][..],
        "fr" => &["l'", "le", "la", "les", "un", "une", "des", "se"][..],
        _ => &[][..],
    });
    each.copied().collect()
}

/// With an article that is written together with its word apart from it: *l'école*.
fn apart(text: &str) -> String {
    let words = text.replace('’', "'");
    let words = words.split_inclusive(char::is_whitespace);
    let each =
        words.map(
            |word| match word.strip_prefix("l'").or_else(|| word.strip_prefix("L'")) {
                Some(rest) => ["l' ", rest].concat(),
                None => word.to_owned(),
            },
        );
    each.collect()
}

/// Which letters a text has: those of Latin, and any other. A meaning in others says nothing about one in
/// these.
fn letters(text: &str) -> (bool, bool) {
    let mut letters = text.chars().filter(|letter| letter.is_alphabetic());
    let is_latin = |letter: char| letter <= '\u{24f}';
    (
        text.chars()
            .any(|letter| letter.is_alphabetic() && is_latin(letter)),
        letters.any(|letter| !is_latin(letter)),
    )
}

fn is_comparable(one: &str, other: &str) -> bool {
    let (one, other) = (letters(one), letters(other));
    one.0 && other.0 || one.1 && other.1
}

/// What a note's meaning says about an item.
struct Meant {
    /// The meanings it fits, or the only one there is.
    senses: Vec<Dot>,
    /// Missing: the two cannot be compared.
    fits: Option<bool>,
}

fn meant(item: &Dot, meaning: &str, lexicon: &Lexicon<'_>) -> Result<Meant, String> {
    let item = links::inspect(item, Met::default(), lexicon);
    let item = item.map_err(|error| error.to_string())?;
    let idle = idle(lexicon);
    let sense = End::parse("sense").map_err(|error| error.to_string())?;
    let written = item.links.iter().filter(|link| link.kind == "written");
    let all: Vec<_> = written
        .filter_map(|link| {
            let end = link.ends.get(&sense)?;
            Some((end.dot.clone(), apart(&end.shown.first()?.v)))
        })
        .collect();
    let note = pieces(&apart(meaning), &idle);
    let fitting = all
        .iter()
        .filter(|(_, text)| fits(&note, std::slice::from_ref(text), &idle));
    let mut senses: Vec<_> = fitting.map(|(dot, _)| dot.clone()).collect();
    let is_fitting = !senses.is_empty();
    if let (true, false, [(only, _)]) = (senses.is_empty(), item.more, all.as_slice()) {
        senses.push(only.clone());
    }
    let is_comparable = all.iter().any(|(_, text)| is_comparable(meaning, text));
    Ok(Meant {
        senses,
        fits: is_comparable.then_some(is_fitting),
    })
}

/// Whether a text has one of these words in it, in any form, and says more than that. A verb can stand in two
/// pieces: *Sie ruft an*.
fn is_held(
    form: &Written<'_>,
    found: &[Entry],
    text: &str,
    lexicon: &Lexicon<'_>,
) -> Result<bool, String> {
    let tokens = words::split(text);
    let all = tokens.iter().filter(|token| token.kind == Kind::Word);
    let all: Vec<String> = all.map(|token| token.text.clone()).collect();
    let own = words::split(form.whole);
    if all.len() <= own.iter().filter(|token| token.kind == Kind::Word).count() {
        return Ok(false);
    }
    let folded: Vec<String> = all.iter().map(|word| fold(word)).collect();
    let mut wanted = Vec::new();
    for one in found {
        let Entry::Word(line) = one else {
            return Ok(fold(text).contains(&fold(form.whole)));
        };
        wanted.push((line.id.clone(), None));
        if let Some(entry) = lexicon.entry(&line.id)?
            && let (Some(prefix), Some(base), Some(true)) =
                (&entry.prefix, &entry.base, entry.separable)
            && folded.contains(&fold(prefix))
        {
            wanted.push((base.clone(), Some(fold(prefix))));
        }
    }
    if found.is_empty() {
        return Ok(folded.contains(&fold(form.bare)));
    }
    let mut seen = std::collections::BTreeSet::new();
    let each = all.iter().filter(|word| seen.insert(fold(word)));
    for word in each.take(LOOKS) {
        let readings = analyses::find(lexicon, word)?;
        let names = lexicon.known(&fold(word))?;
        let mut lines = readings.iter().map(|one| &one.line).chain(&names.names);
        if lines.any(|line| wanted.iter().any(|(id, _)| *id == line.id)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn note(note: &NoteText, lexicon: &Lexicon<'_>) -> Result<NoteMatch, String> {
    let form = written(&note.form);
    let mut found = entries(&form, lexicon)?;
    let mut out = NoteMatch {
        item: None,
        senses: Vec::new(),
        form: !found.is_empty(),
        sound: None,
        meaning: None,
        held: None,
    };
    if !note.text.trim().is_empty() {
        out.held = Some(is_held(&form, &found, &note.text, lexicon)?);
    }
    // Dictionaries write the same sound in several ways, so one that differs proves nothing.
    if let Some(sound) = phonetic(&note.sound) {
        let mut same = Vec::new();
        for one in &found {
            let Entry::Word(line) = one else { continue };
            let entry = lexicon.entry(&line.id)?;
            let mut ipa = entry.iter().flat_map(|entry| &entry.ipa);
            if ipa.any(|ipa| phonetic(ipa).as_ref() == Some(&sound)) {
                same.push(Entry::Word(line.clone()));
            }
        }
        if !same.is_empty() {
            out.sound = Some(true);
            found = same;
        }
    }
    if found.is_empty() || found.len() > SAME {
        return Ok(out);
    }
    let mut all = Vec::with_capacity(found.len());
    for one in &found {
        let item = one.item()?;
        let meant = meant(&item, &note.meaning, lexicon)?;
        all.push((item, meant));
    }
    let compared = all.iter().filter_map(|(_, meant)| meant.fits);
    out.meaning = compared.reduce(|one, other| one || other);
    if all.len() > 1 {
        all.retain(|(_, meant)| meant.fits == Some(true));
    }
    if let (1, Some((item, meant))) = (all.len(), all.pop()) {
        out.item = Some(item);
        out.senses = meant.senses;
    }
    Ok(out)
}

pub fn matched(request: &MatchRequest, lexicon: &Lexicon<'_>) -> Result<MatchPage, String> {
    request.check().map_err(|error| error.to_string())?;
    let notes = request.notes.iter().map(|one| note(one, lexicon));
    Ok(MatchPage {
        notes: notes.collect::<Result<_, _>>()?,
    })
}
