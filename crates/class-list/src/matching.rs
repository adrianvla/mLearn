//! Which item of the package a line means. When in doubt it is unsure: a wrong line that is
//! called certain is the worst result.
use crate::{
    Result,
    language::{Asked, Language, Piece, Word},
    pack::{Fit, Pack, Spoken, Wanted},
    text::{brackets, fold, has_letters, near, same_spelling, short_form, without_number},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, rc::Rc};

const MAX_CANDIDATES: usize = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Certain,
    Unsure,
    NotFound,
}

/// Why a line has its state. The app says it in its own language.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    WordAndMeaning,
    SomeMeanings,
    OnlyWord,
    OnlyMeaning,
    Phrase,
    Teacher,
    SeveralWords,
    SeveralMeanings,
    MeaningSpelling,
    WordSpelling,
    FormDiffers,
    NotUnderstood,
    MeaningElsewhere,
    MeaningMissing,
    WordMissing,
    PerhapsHeading,
    SameWordTwice,
    PhraseOpen,
    ChoiceGone,
    ChoiceUnclear,
    NotInPackage,
}

impl Reason {
    pub fn text(self) -> &'static str {
        match self {
            Self::WordAndMeaning => "The word and its meaning are in the dictionary.",
            Self::SomeMeanings => {
                "The word is in the dictionary. Some of its meanings come only from the list."
            }
            Self::OnlyWord => {
                "Only one word is written like this. The dictionary does not give it this meaning, so the meaning comes from the list."
            }
            Self::OnlyMeaning => "Only one word is written like this, and it has one meaning.",
            Self::Phrase => {
                "A phrase that the dictionary does not have. Its meaning comes from the list, and the meanings of its words speak for it."
            }
            Self::Teacher => "The teacher decided.",
            Self::SeveralWords => "Several words fit.",
            Self::SeveralMeanings => "The list does not say which meaning is meant.",
            Self::MeaningSpelling => "The meaning is written almost like one in the dictionary.",
            Self::WordSpelling => "The word is written almost like one in the dictionary.",
            Self::FormDiffers => {
                "The dictionary has another article or another form for this word."
            }
            Self::NotUnderstood => "A part of the line was not understood.",
            Self::MeaningElsewhere => {
                "In the dictionary another word has this meaning, or one like it."
            }
            Self::MeaningMissing => "There is no meaning beside it.",
            Self::WordMissing => "There is no word beside the meaning.",
            Self::PerhapsHeading => "This may be the heading of the table.",
            Self::SameWordTwice => {
                "The list has this word with two meanings, and no dictionary tells them apart."
            }
            Self::PhraseOpen => {
                "A phrase that the dictionary does not have, and the meanings of its words do not speak for the meaning beside it."
            }
            Self::ChoiceGone => {
                "The word or the meaning that the teacher chose is no longer in the dictionary."
            }
            Self::ChoiceUnclear => {
                "The teacher decided about a line like this, and it is not clear whether it was this one."
            }
            Self::NotInPackage => "The dictionary does not have this word.",
        }
    }
}

/// Something the teacher can choose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Candidate {
    pub item: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    /// Only to choose by: the word and its meaning as the package and the pack show them.
    pub shown: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// The word or phrase without an article, forms and remarks.
    pub title: String,
    pub state: State,
    pub reason: Reason,
    pub item: Option<String>,
    /// Names of meanings in the pack. Empty for a certain item: the meaning is the list's.
    pub meanings: Vec<String>,
    /// Beside `meanings`: the parts of the cell that only the list has.
    pub own_meanings: Vec<String>,
    /// The items that the words of a phrase can be.
    pub words: Vec<Vec<String>>,
    pub candidates: Vec<Candidate>,
}

impl Verdict {
    fn new(state: State, reason: Reason) -> Self {
        Self {
            title: String::new(),
            state,
            reason,
            item: None,
            meanings: Vec::new(),
            own_meanings: Vec::new(),
            words: Vec::new(),
            candidates: Vec::new(),
        }
    }
    pub fn unsure(reason: Reason) -> Self {
        Self::new(State::Unsure, reason)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub word: String,
    pub meaning: String,
    /// What stands in other columns about the word: an article, a plural.
    pub forms: Vec<String>,
}

#[derive(Clone, Debug)]
struct Token {
    text: String,
    from: usize,
    to: usize,
    items: Vec<String>,
    content: bool,
}

/// Something the line says about its word: a form, or a remark in brackets.
struct Claim {
    text: String,
}

struct Head {
    text: String,
    claims: Vec<Claim>,
}

/// One word the line can mean.
struct Choice {
    word: Rc<Word>,
    fit: Fit,
    /// The package itself names it for this text.
    named: bool,
    /// The package names it for its own title.
    usual: bool,
    /// How much of what the line says the package lists for it.
    confirmed: usize,
    /// Small words beside it that the package does not connect with it.
    strange: usize,
    wrong: Option<Reason>,
}

/// What a text beside a word says about it.
#[derive(Clone, Copy, PartialEq)]
enum Told {
    /// It is a form of the word.
    Form,
    /// It speaks against the word, such as a form of another one.
    Other,
    /// Only what may stand beside this word, such as a preposition that it asks for.
    Aside,
    /// A part of it is not accounted for.
    Unknown,
}

pub struct Matcher<'a> {
    pub asked: Asked<'a>,
    pub pack: Option<&'a Pack>,
}

fn head(cell: &str) -> Head {
    let (outside, inside) = brackets(without_number(cell));
    let signs = |c| matches!(c, ',' | ';' | '/');
    let mut segments = outside
        .split(signs)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut text = segments.next().unwrap_or_default().to_owned();
    let claim = |text: &str| Claim {
        text: text.trim().to_owned(),
    };
    let mut claims: Vec<Claim> = segments.map(claim).collect();
    while let Some((before, last)) = text.rsplit_once(' ') {
        if short_form("", last).is_none() {
            break;
        }
        claims.push(claim(last));
        text = before.trim().to_owned();
    }
    let inside = inside.iter().flat_map(|one| one.split(signs));
    claims.extend(inside.filter(|one| !one.trim().is_empty()).map(claim));
    Head { text, claims }
}

/// The word of a cell, without what is said about it.
fn title(cell: &str) -> String {
    head(cell).text
}

impl<'a> Matcher<'a> {
    pub fn new(language: &'a dyn Language, pack: Option<&'a Pack>) -> Self {
        Self {
            asked: Asked::new(language),
            pack,
        }
    }

    /// The parts of a text that stand beside each other. What covers others, such as an
    /// expression or a rule, counts only if it is written exactly like its title.
    fn tokens(&self, text: &str) -> Result<Vec<Token>> {
        let pieces = self.asked.read(text)?;
        let mut left_out: BTreeSet<usize> = pieces.iter().flat_map(|p| p.of.clone()).collect();
        let inside = |a: usize, b: usize| {
            let holds = |(from, to): &(usize, usize)| {
                pieces[a].places.iter().any(|(x, y)| x <= from && to <= y)
            };
            a != b && pieces[b].places.iter().all(holds)
        };
        let mut tokens = Vec::new();
        let mut whole = Vec::new();
        for (at, piece) in pieces.iter().enumerate() {
            let (Some(&(from, _)), Some(&(_, to))) = (piece.places.first(), piece.places.last())
            else {
                continue;
            };
            let covers: Vec<usize> = (0..pieces.len())
                .filter(|other| inside(at, *other) && !(inside(*other, at) && *other < at))
                .collect();
            if covers.is_empty() || !piece.of.is_empty() {
                continue;
            }
            let title = fold(&text[from..to]);
            let words = self.asked.words(&piece.items)?;
            let same: Vec<_> = words.iter().filter(|w| fold(&w.title) == title).collect();
            left_out.insert(at);
            if !same.is_empty() {
                left_out.extend(covers);
                let items = same.iter().map(|word| word.item.clone()).collect();
                whole.push(Token {
                    text: text[from..to].into(),
                    from,
                    to,
                    items,
                    content: true,
                });
            }
        }
        for (at, piece) in pieces.iter().enumerate() {
            if left_out.contains(&at) {
                continue;
            }
            let texts: Vec<_> = piece
                .places
                .iter()
                .map(|&(from, to)| &text[from..to])
                .collect();
            if !texts.iter().any(|one| has_letters(one)) {
                continue;
            }
            tokens.push(Token {
                text: texts.join(" "),
                from: piece.places[0].0,
                to: piece.places[piece.places.len() - 1].1,
                items: piece.items.clone(),
                content: piece.content || piece.items.is_empty(),
            });
        }
        tokens.extend(whole);
        self.add_unread(text, &pieces, &mut tokens);
        Ok(tokens)
    }

    /// Letters that the package says nothing about. If they touch a word, all of it is unknown.
    fn add_unread(&self, text: &str, pieces: &[Piece], tokens: &mut Vec<Token>) {
        let read = |at: usize| {
            let mut places = pieces.iter().flat_map(|piece| &piece.places);
            places.any(|&(from, to)| from <= at && at < to)
        };
        let unread = text
            .char_indices()
            .filter(|(at, c)| c.is_alphanumeric() && !read(*at));
        for (at, c) in unread {
            let to = at + c.len_utf8();
            tokens.push(Token {
                text: c.into(),
                from: at,
                to,
                items: Vec::new(),
                content: true,
            });
        }
        tokens.sort_by_key(|token| (token.from, token.to));
        let mut joined: Vec<Token> = Vec::new();
        for token in tokens.drain(..) {
            match joined.last_mut() {
                Some(last) if last.to == token.from && (last.items.is_empty()) => {
                    last.to = token.to;
                    last.text = text[last.from..last.to].into();
                    last.items.clear();
                    last.content = true;
                }
                _ => joined.push(token),
            }
        }
        *tokens = joined;
    }

    /// Whether the package knows every word of a cell.
    pub fn knows(&self, cell: &str) -> bool {
        let tokens = self.tokens(&head(cell).text).unwrap_or_default();
        !tokens.is_empty() && tokens.iter().all(|token| !token.items.is_empty())
    }

    /// Whether the one cell can be the word and the other its meaning, and whether the word is
    /// written like its title.
    pub fn belong_together(&self, word: &str, meaning: &str) -> Result<(bool, bool)> {
        let Some(pack) = self.pack else {
            return Ok((false, false));
        };
        let wanted = pack.wanted(meaning);
        let text = head(word).text;
        let mut tokens = self.tokens(&text).unwrap_or_default();
        tokens.retain(|token| token.content);
        // A sentence with the word is an example, not the word.
        if let [token] = &tokens[..] {
            let fits = |item: &&String| matches!(pack.fit(item, &wanted), Fit::Yes { .. });
            let items: Vec<String> = token.items.iter().filter(fits).cloned().collect();
            if !items.is_empty() {
                let words = self.asked.words(&items)?;
                let title = words
                    .iter()
                    .any(|word| fold(&word.title) == fold(&token.text));
                return Ok((true, title));
            }
        }
        Ok((false, false))
    }

    /// Whether a cell says only something about this word, and is not a sentence with it.
    pub fn is_about(&self, cell: &str, word: &str) -> bool {
        if short_form("", cell).is_some() {
            return true;
        }
        let content = |text: &str| -> Vec<Token> {
            let tokens = self.tokens(text).unwrap_or_default();
            tokens.into_iter().filter(|token| token.content).collect()
        };
        let (cell, word) = (content(cell), content(&head(word).text));
        let shares = |a: &Token| {
            word.iter()
                .any(|b| b.items.iter().any(|i| a.items.contains(i)))
        };
        cell.len() <= 1
            && cell
                .iter()
                .all(|token| token.items.is_empty() || shares(token))
    }

    /// Whether a cell is the name of the language of the meanings.
    pub fn names_language(&self, cell: &str) -> bool {
        let Some(pack) = self.pack else {
            return false;
        };
        let tokens = self.tokens(cell).unwrap_or_default();
        fold(cell) == fold(&pack.meaning_language_name)
            || matches!(&tokens[..], [one] if one.items.iter().any(|i| pack.names_its_language(i)))
    }

    pub fn verdict(&self, line: &Line) -> Result<Verdict> {
        let mut verdict = self.judge(line)?;
        if verdict.title.is_empty() {
            verdict.title = title(&line.word);
        }
        Ok(verdict)
    }

    fn judge(&self, line: &Line) -> Result<Verdict> {
        if !has_letters(&line.word) {
            return Ok(Verdict::unsure(Reason::WordMissing));
        }
        let mut head = head(&line.word);
        let Ok(mut tokens) = self.tokens(&head.text) else {
            return Ok(Verdict::unsure(Reason::NotUnderstood));
        };
        let mut beside = Vec::new();
        for cell in line
            .forms
            .iter()
            .filter(|cell| has_letters(cell) || short_form("", cell).is_some())
        {
            let small = self.tokens(cell).unwrap_or_default();
            if small.is_empty() || small.iter().any(|token| token.content) {
                head.claims.push(Claim { text: cell.clone() });
            } else {
                beside.extend(small.into_iter().map(|token| token.text));
            }
        }
        let wanted = self
            .pack
            .map(|pack| pack.wanted(&line.meaning))
            .unwrap_or_default();
        let has_meaning = has_letters(&brackets(&line.meaning).0);
        let of_meaning = match self.pack {
            Some(pack) => self.asked.words(&pack.items_with(&wanted))?,
            None => Vec::new(),
        };

        let is_mark = |token: &Token| self.pack.is_some_and(|pack| pack.is_mark(&token.text));
        if !tokens.iter().all(is_mark) {
            tokens.retain(|token| !is_mark(token));
        }

        // A whole line can be one item, even if the package reads its words one by one.
        let whole = fold(&head.text);
        let same_title = of_meaning.iter().filter(|word| fold(&word.title) == whole);
        let same_title: Vec<String> = same_title.map(|word| word.item.clone()).collect();
        if tokens.len() > 1 && !same_title.is_empty() {
            let to = head.text.len();
            tokens = vec![Token {
                text: head.text.clone(),
                from: 0,
                to,
                items: same_title,
                content: true,
            }];
        }

        if let Some((word, rest)) = self.named_by_meaning(&head.text, &tokens, &of_meaning)? {
            tokens = vec![word];
            beside.extend(rest);
        }

        let all = tokens.clone();
        let mut content: Vec<Token> = Vec::new();
        for token in tokens {
            if token.content {
                content.push(token);
            } else {
                beside.push(token.text.clone());
                if head.text.trim() == token.text {
                    beside.pop();
                    content.push(token);
                }
            }
        }
        let (known, unknown): (Vec<_>, Vec<_>) =
            content.into_iter().partition(|t| !t.items.is_empty());
        let said = Said {
            head: &head,
            beside: &beside,
            all: &all,
            unread: !unknown.is_empty(),
            meaning: &line.meaning,
            has_meaning,
            wanted: &wanted,
        };
        match (&known[..], &unknown[..]) {
            ([word], _) => {
                let mut verdict = self.word(word, &said, &of_meaning)?;
                if !matches!(verdict.reason, Reason::Phrase | Reason::PhraseOpen) {
                    verdict.title = word.text.clone();
                }
                Ok(verdict)
            }
            ([], []) => self.phrase(&known, &said),
            ([], _) => {
                let texts: Vec<_> = unknown.iter().map(|token| token.text.as_str()).collect();
                let text = texts.join(" ");
                let mut verdict = self.unknown(&text, &head, &wanted, &of_meaning)?;
                verdict.title = text;
                Ok(verdict)
            }
            (_, []) => self.phrase(&known, &said),
            _ => Ok(Verdict::unsure(Reason::NotUnderstood)),
        }
    }

    /// The package has no item for the whole of it. The line keeps the phrase, and nothing is
    /// said about which word it is.
    fn phrase(&self, words: &[Token], said: &Said) -> Result<Verdict> {
        let mut spoken = Vec::new();
        for token in said.all {
            let words = self.asked.words(&token.items)?;
            let text = fold(&token.text);
            spoken.push(Spoken {
                text: token.text.clone(),
                items: token.items.clone(),
                is_title: words.iter().any(|word| fold(&word.title) == text),
            });
        }
        let is_mark = |token: &Token| self.pack.is_some_and(|pack| pack.is_mark(&token.text));
        // Nothing says which word of a phrase a form or a remark is about.
        let about = |claim: &Claim| {
            let tokens = self.tokens(&claim.text);
            tokens.is_ok_and(|tokens| tokens.iter().all(is_mark))
        };
        let mut verdict = if !said.has_meaning {
            Verdict::unsure(Reason::MeaningMissing)
        } else if !said.head.claims.iter().all(about) {
            Verdict::unsure(Reason::NotUnderstood)
        } else if self
            .pack
            .is_some_and(|pack| pack.supports(&spoken, said.meaning))
        {
            Verdict::new(State::Certain, Reason::Phrase)
        } else {
            Verdict::unsure(Reason::PhraseOpen)
        };
        verdict.words = words.iter().map(|token| token.items.clone()).collect();
        if verdict.state == State::Unsure {
            let items: Vec<String> = said.all.iter().flat_map(|t| t.items.clone()).collect();
            let words = self.asked.words(&items)?;
            verdict.candidates = self.candidates(words.iter(), said.wanted);
        }
        Ok(verdict)
    }

    /// The one word of a text that has the meaning, if the package lists all the others for it,
    /// such as a preposition that it asks for. Only for a word that was not read by itself.
    fn named_by_meaning(
        &self,
        text: &str,
        tokens: &[Token],
        of_meaning: &[Rc<Word>],
    ) -> Result<Option<(Token, Vec<String>)>> {
        let says =
            |part: &&str| has_letters(part) && !self.pack.is_some_and(|pack| pack.is_mark(part));
        let parts: Vec<&str> = text.split_whitespace().filter(says).collect();
        if parts.len() < 2 {
            return Ok(None);
        }
        for (at, part) in parts.iter().enumerate() {
            if tokens.iter().any(|token| token.text == *part) {
                continue;
            }
            let titled = of_meaning
                .iter()
                .filter(|word| fold(&word.title) == fold(part));
            let mut items = Vec::new();
            for word in titled {
                let mut others = parts.iter().enumerate().filter(|(other, _)| *other != at);
                if others.try_fold(true, |all, (_, small)| {
                    Ok::<_, String>(all && self.mark(word, small)? == Some(true))
                })? {
                    items.push(word.item.clone());
                }
            }
            if !items.is_empty() {
                let rest = parts.iter().enumerate().filter(|(other, _)| *other != at);
                let rest = rest.map(|(_, small)| (*small).to_owned()).collect();
                let token = Token {
                    text: (*part).into(),
                    from: 0,
                    to: part.len(),
                    items,
                    content: true,
                };
                return Ok(Some((token, rest)));
            }
        }
        Ok(None)
    }

    /// Words with this meaning, or with one of these forms, whose title is nearly this text or,
    /// with `inside`, one word of it.
    fn slips(
        &self,
        text: &str,
        inside: bool,
        claims: &[Claim],
        of_meaning: &[Rc<Word>],
    ) -> Result<Vec<Rc<Word>>> {
        let mut all = of_meaning.to_vec();
        for claim in claims {
            let tokens = self.tokens(&claim.text).unwrap_or_default();
            let items: Vec<String> = tokens.into_iter().flat_map(|token| token.items).collect();
            all.extend(self.asked.words(&items)?);
        }
        let mut found: Vec<Rc<Word>> = Vec::new();
        for word in all {
            let title = fold(&word.title);
            let inside = || inside && text.split_whitespace().any(|one| fold(one) == title);
            if (near(&title, &fold(text)) || inside()) && !found.contains(&word) {
                found.push(word);
            }
        }
        Ok(found)
    }

    fn unknown(
        &self,
        text: &str,
        head: &Head,
        wanted: &Wanted,
        of_meaning: &[Rc<Word>],
    ) -> Result<Verdict> {
        let slips = self.slips(text, true, &head.claims, of_meaning)?;
        if slips.is_empty() {
            return Ok(Verdict::new(State::NotFound, Reason::NotInPackage));
        }
        let mut verdict = Verdict::unsure(Reason::WordSpelling);
        verdict.candidates = self.candidates(slips.iter(), wanted);
        Ok(verdict)
    }

    fn word(&self, token: &Token, said: &Said, of_meaning: &[Rc<Word>]) -> Result<Verdict> {
        let text = fold(&token.text);
        let mut words = self.asked.words(&token.items)?;
        // The package names only the likeliest words, so every other way to one is used too.
        let mut others: Vec<Rc<Word>> = of_meaning.to_vec();
        for claim in &said.head.claims {
            let tokens = self.tokens(&claim.text).unwrap_or_default();
            let items: Vec<String> = tokens.into_iter().flat_map(|token| token.items).collect();
            others.extend(self.asked.words(&items)?);
        }
        let titled = |word: &Rc<Word>| fold(&word.title) == text;
        add(&mut words, others.into_iter().filter(titled));
        let is_title = words
            .iter()
            .any(|word| titled(word) && !respelled(word, token));
        if is_title {
            words.retain(titled);
        }
        let mut choices = self.choices(token, &words, said, is_title)?;
        let fits = |choice: &Choice| matches!(choice.fit, Fit::Yes { .. });
        if is_title && !choices.iter().any(fits) {
            for word in words.clone() {
                add(&mut words, self.asked.written_alike(&word)?.into_iter());
            }
            choices = self.choices(token, &words, said, is_title)?;
        }
        if choices.iter().any(fits) {
            return self.by_meaning(&choices, &token.text, said);
        }

        let unsure = |reason, first: &dyn Fn(&Choice) -> bool| {
            let mut verdict = Verdict::unsure(reason);
            let (before, after): (Vec<_>, Vec<_>) =
                choices.iter().partition(|choice| first(choice));
            let order = before.into_iter().chain(after).map(|choice| &choice.word);
            verdict.candidates = self.candidates(order, said.wanted);
            verdict
        };
        let right = |choice: &Choice| choice.wrong.is_none();
        let good: Vec<&Choice> = choices.iter().filter(|choice| right(choice)).collect();
        let is_near = |choice: &Choice| matches!(choice.fit, Fit::Near(_));
        if choices.iter().any(is_near) {
            return Ok(unsure(Reason::MeaningSpelling, &is_near));
        }
        let slips = self.slips(&token.text, !is_title, &said.head.claims, of_meaning)?;
        if !slips.is_empty() {
            let mut verdict = Verdict::unsure(Reason::WordSpelling);
            let order = slips
                .iter()
                .chain(choices.iter().map(|choice| &choice.word));
            verdict.candidates = self.candidates(order, said.wanted);
            return Ok(verdict);
        }
        let first = good.first().copied();
        if said.unread {
            return Ok(unsure(Reason::NotUnderstood, &right));
        }
        let Some(first) = first else {
            let reason = choices.first().and_then(|choice| choice.wrong);
            return Ok(unsure(reason.unwrap_or(Reason::NotUnderstood), &right));
        };
        if first.strange > 0 {
            return self.phrase(std::slice::from_ref(token), said);
        }
        let elsewhere = |choice: &Choice| !right(choice) && matches!(choice.fit, Fit::Part(_));
        if choices.iter().any(elsewhere) {
            return Ok(unsure(Reason::MeaningElsewhere, &elsewhere));
        }
        // A word that differs from its title only in capital letters may be another word.
        let title = &first.word.title;
        let capitals = *title != token.text && title.to_lowercase() == token.text.to_lowercase();
        let inflected = !is_title && self.pack.is_some();
        if good.len() > 1 || first.confirmed == 0 && (capitals || inflected) {
            return Ok(unsure(Reason::SeveralWords, &right));
        }
        let meanings = self
            .pack
            .map_or(&[][..], |pack| pack.meanings(&first.word.item));
        if !said.has_meaning && meanings.len() != 1 {
            let reason = if meanings.is_empty() {
                Reason::MeaningMissing
            } else {
                Reason::SeveralMeanings
            };
            return Ok(unsure(reason, &right));
        }
        if let Some(pack) = self.pack {
            let mut parts = said.wanted.parts();
            if parts.any(|part| pack.is_elsewhere(&first.word.item, said.wanted, part)) {
                let mut verdict = Verdict::unsure(Reason::MeaningElsewhere);
                let mut offers = self.offers(&first.word, &Wanted::default());
                offers.extend(of_meaning.iter().flat_map(|w| self.offers(w, said.wanted)));
                verdict.candidates = limited(offers);
                return Ok(verdict);
            }
        }
        let reason = if said.has_meaning {
            Reason::OnlyWord
        } else {
            Reason::OnlyMeaning
        };
        let mut verdict = Verdict::new(State::Certain, reason);
        verdict.item = Some(first.word.item.clone());
        if !said.has_meaning {
            verdict.meanings = meanings
                .iter()
                .map(|meaning| meaning.name.clone())
                .collect();
        }
        Ok(verdict)
    }

    /// The meaning beside the word chooses, and everything else in the line must agree.
    fn by_meaning(&self, choices: &[Choice], text: &str, said: &Said) -> Result<Verdict> {
        let wanted = said.wanted;
        let fits = |choice: &Choice| matches!(choice.fit, Fit::Yes { .. });
        let is_read = |choice: &Choice| choice.strange == 0 && !said.unread;
        let mut left: Vec<&Choice> = choices
            .iter()
            .filter(|c| fits(c) && c.wrong.is_none() && is_read(c))
            .collect();
        let narrow = |left: &mut Vec<&Choice>, test: &dyn Fn(&Choice) -> bool| {
            if left.len() > 1 && left.iter().any(|choice| test(choice)) {
                left.retain(|choice| test(choice));
            }
        };
        narrow(&mut left, &|choice| {
            matches!(choice.fit, Fit::Yes { article: true, .. })
        });
        narrow(&mut left, &|choice| choice.named);
        narrow(&mut left, &|choice| choice.usual);
        // Capital letters may choose. Between two spellings nothing does.
        let small = |choice: &Choice| choice.word.title.to_lowercase();
        if left.windows(2).all(|two| small(two[0]) == small(two[1])) {
            narrow(&mut left, &|choice| choice.word.title == text);
        }
        // Another word that is written exactly like this can be meant, with a wrong meaning beside it.
        let written = |choice: &Choice| choice.word.title == text;
        let spelled = |choice: &Choice| same_spelling(&choice.word.title, text);
        let doubt = |choice: &Choice| {
            !written(choice)
                && !choice.named
                && choice.confirmed == 0
                && choices.iter().any(written)
                || fold(&choice.word.title) == fold(text)
                    && !spelled(choice)
                    && choices.iter().any(|other| other.usual && spelled(other))
        };
        if let ([choice], Some(pack)) = (&left[..], self.pack)
            && !doubt(choice)
            && let Fit::Yes {
                meanings, missing, ..
            } = &choice.fit
        {
            let item = &choice.word.item;
            let mut parts = missing.iter();
            let against = parts.find_map(|&part| {
                if pack.is_slip(item, wanted, part) {
                    Some(Reason::MeaningSpelling)
                } else {
                    // The pack knows what this word means, and this is not a part of it.
                    pack.is_only_at_others(item, wanted, part)
                        .then_some(Reason::MeaningElsewhere)
                }
            });
            if let Some(reason) = against {
                let others = self.asked.words(&pack.items_with(wanted))?;
                let mut verdict = Verdict::unsure(reason);
                let words = std::iter::once(&choice.word).chain(&others);
                verdict.candidates = self.candidates(words, wanted);
                return Ok(verdict);
            }
            let reason = if missing.is_empty() {
                Reason::WordAndMeaning
            } else {
                Reason::SomeMeanings
            };
            let mut verdict = Verdict::new(State::Certain, reason);
            let all = pack.meanings(item);
            verdict.item = Some(item.clone());
            verdict.meanings = meanings.iter().map(|&at| all[at].name.clone()).collect();
            verdict.own_meanings = missing.iter().map(|&at| wanted.text(at).into()).collect();
            return Ok(verdict);
        }
        let wrong = choices
            .iter()
            .filter(|choice| fits(choice))
            .find_map(|choice| choice.wrong)
            .or(Some(Reason::NotUnderstood));
        let reason = if left.is_empty() { wrong } else { None };
        let mut verdict = Verdict::unsure(reason.unwrap_or(Reason::SeveralWords));
        let (before, after): (Vec<_>, Vec<_>) = choices.iter().partition(|choice| fits(choice));
        let order = before.into_iter().chain(after).map(|choice| &choice.word);
        verdict.candidates = self.candidates(order, wanted);
        Ok(verdict)
    }

    fn candidates<'w>(
        &self,
        words: impl Iterator<Item = &'w Rc<Word>>,
        wanted: &Wanted,
    ) -> Vec<Candidate> {
        limited(words.flat_map(|word| self.offers(word, wanted)).collect())
    }

    /// With a meaning beside the word an item stands once, else once for each meaning.
    fn offers(&self, word: &Word, wanted: &Wanted) -> Vec<Candidate> {
        let meanings = self.pack.map_or(&[][..], |pack| pack.meanings(&word.item));
        let fit = self
            .pack
            .map_or(Fit::Not, |pack| pack.fit(&word.item, wanted));
        let chosen: Vec<usize> = match fit {
            Fit::Yes { meanings, .. } => meanings,
            Fit::Near(at) | Fit::Part(at) => vec![at],
            Fit::Not if wanted.is_empty() => (0..meanings.len()).collect(),
            Fit::Not => (0..meanings.len().min(1)).collect(),
        };
        let name = |shown: &str| {
            let listed: Vec<&str> = word.listed.iter().take(3).map(String::as_str).collect();
            let listed = listed.join(", ");
            let listed = if listed.is_empty() {
                listed
            } else {
                format!(" ({listed})")
            };
            format!("{}{listed}: {shown}", word.title)
        };
        if chosen.is_empty() {
            return vec![Candidate {
                item: word.item.clone(),
                meaning: None,
                shown: name("?"),
            }];
        }
        let offer = |at: usize| Candidate {
            item: word.item.clone(),
            meaning: Some(meanings[at].name.clone()),
            shown: name(&meanings[at].shown),
        };
        chosen.into_iter().map(offer).collect()
    }

    fn choices(
        &self,
        token: &Token,
        words: &[Rc<Word>],
        said: &Said,
        is_title: bool,
    ) -> Result<Vec<Choice>> {
        let mut choices = Vec::new();
        for word in words {
            let fit = self
                .pack
                .map_or(Fit::Not, |pack| pack.fit(&word.item, said.wanted));
            let mut choice = Choice {
                word: word.clone(),
                fit,
                named: token.items.contains(&word.item),
                usual: self.reads_as_itself(word),
                confirmed: 0,
                strange: 0,
                wrong: respelled(word, token).then_some(Reason::WordSpelling),
            };
            for small in said.beside {
                let mut mark = self.mark(word, small)?;
                if mark.is_none() && self.is_article_for(word, small, &token.text, said.wanted) {
                    mark = Some(true);
                }
                let agrees = if is_title {
                    mark != Some(false)
                } else {
                    mark.is_none() || self.stands_before(word, small, &token.text)
                };
                if !agrees {
                    choice.wrong = Some(Reason::FormDiffers);
                }
                choice.confirmed += usize::from(agrees && mark == Some(true));
                choice.strange += usize::from(mark.is_none());
            }
            for claim in &said.head.claims {
                match self.claim(word, words, claim)? {
                    Told::Form => choice.confirmed += 1,
                    Told::Other => choice.wrong = Some(Reason::FormDiffers),
                    Told::Aside => {}
                    Told::Unknown => {
                        choice.wrong = choice.wrong.or(Some(Reason::NotUnderstood));
                    }
                }
            }
            choices.push(choice);
        }
        Ok(choices)
    }

    /// A side entry, such as a regional spelling, is read as the usual word and not as itself.
    fn reads_as_itself(&self, word: &Word) -> bool {
        let tokens = self.tokens(&word.title).unwrap_or_default();
        tokens.iter().any(|token| token.items.contains(&word.item))
    }

    /// A small word beside the word, such as an article. True: the package lists it. False: it
    /// lists another form of the same small word. None: it has nothing to do with it.
    fn mark(&self, word: &Word, small: &str) -> Result<Option<bool>> {
        let folded = fold(small);
        let listed = || word.listed.iter().map(|one| fold(one));
        if listed().any(|one| one.split(' ').any(|part| part == folded)) {
            return Ok(Some(true));
        }
        Ok((!self.related(word, small).is_empty()).then_some(false))
    }

    /// The small words that the package lists for this word and that are the same item as this
    /// one, such as every article.
    fn related<'w>(&self, word: &'w Word, small: &str) -> Vec<&'w str> {
        let items = |text: &str| -> Option<Vec<String>> {
            match &self.tokens(text).ok()?[..] {
                [one] if !one.content => Some(one.items.clone()),
                _ => None,
            }
        };
        let Some(mine) = items(small) else {
            return Vec::new();
        };
        let same = |one: &str| items(one).is_some_and(|all| all.iter().any(|i| mine.contains(i)));
        let listed = word.listed.iter().map(String::as_str);
        listed.filter(|one| same(one)).collect()
    }

    /// Whether a small word can stand before a form that is not the title. The package must read
    /// it as the same item that it reads before the title, and no construction of the two.
    fn stands_before(&self, word: &Word, small: &str, form: &str) -> bool {
        let listed = self.related(word, small);
        if listed.is_empty() {
            // It is only a part of what the package lists, such as a preposition.
            return true;
        }
        let (here, tied) = self.read_before(small, form);
        let mut usual = listed
            .iter()
            .flat_map(|one| self.read_before(one, &word.title).0);
        !tied && usual.any(|item| here.contains(&item))
    }

    /// What the package reads a small word as before a text, and whether it sees a construction
    /// of the two, such as a case.
    fn read_before(&self, small: &str, text: &str) -> (Vec<String>, bool) {
        let pieces = self.asked.read(&format!("{small} {text}"));
        let pieces = pieces.unwrap_or_default();
        let starts = |piece: &&Piece| piece.places.first().is_some_and(|place| place.0 == 0);
        let (alone, tied): (Vec<_>, Vec<_>) = pieces
            .iter()
            .filter(starts)
            .partition(|piece| piece.places == [(0, small.len())]);
        let items = alone.into_iter().flat_map(|piece| piece.items.clone());
        (items.collect(), !tied.is_empty())
    }

    /// Whether a small word is the article of a word for which the package lists none, such as a
    /// noun that is always plural: the pack translates it by an article, as the list does.
    fn is_article_for(&self, word: &Word, small: &str, text: &str, wanted: &Wanted) -> bool {
        let is_small = |one: &String| {
            let tokens = self.tokens(one).unwrap_or_default();
            matches!(&tokens[..], [one] if !one.content)
        };
        let (items, tied) = self.read_before(small, text);
        !tied
            && !word.listed.iter().any(is_small)
            && wanted.has_article()
            && self.pack.is_some_and(|pack| pack.is_article(&items))
    }

    /// Whether every part of a text that has a form of the word belongs to that form: the package
    /// ties it to the form, lists it for the word, or it may stand before the form.
    fn is_accounted_for(&self, word: &Word, text: &str) -> Result<bool> {
        let pieces = self.asked.read(text)?;
        let meets = |one: &Piece, other: &Piece| {
            let within =
                |&(from, to): &(usize, usize)| one.places.iter().any(|&(x, y)| x < to && from < y);
            other.places.iter().any(within)
        };
        let own: Vec<&Piece> = pieces
            .iter()
            .filter(|p| p.items.contains(&word.item))
            .collect();
        let tied: Vec<&Piece> = pieces
            .iter()
            .filter(|piece| own.iter().any(|one| meets(piece, one)))
            .collect();
        for token in self.tokens(text)? {
            let inside = |piece: &&Piece| {
                let mut places = piece.places.iter();
                places.any(|&(from, to)| from <= token.from && token.from < to)
            };
            let is_mark = self.pack.is_some_and(|pack| pack.is_mark(&token.text));
            if tied.iter().any(inside) || is_mark || self.lists_a_form_of(word, &token)? {
                continue;
            }
            let form = own.first().and_then(|one| one.places.first());
            let stands = form.is_none_or(|&(from, to)| {
                let form = &text[from..to];
                fold(form) == fold(&word.title) || self.stands_before(word, &token.text, form)
            });
            if self.mark(word, &token.text)?.is_none() || !stands {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether a word that carries meaning is a form of one that the package lists for this word,
    /// such as the verb that helps it.
    fn lists_a_form_of(&self, word: &Word, token: &Token) -> Result<bool> {
        let listed = |one: &Rc<Word>| {
            word.listed
                .iter()
                .any(|text| fold(text) == fold(&one.title))
        };
        Ok(token.content && self.asked.words(&token.items)?.iter().any(listed))
    }

    /// What a form or a remark of the line says about this word.
    fn claim(&self, word: &Word, all: &[Rc<Word>], claim: &Claim) -> Result<Told> {
        let told = |good: bool| if good { Told::Form } else { Told::Other };
        let listed: Vec<String> = word.listed.iter().map(|one| fold(one)).collect();
        let nearly = |text: &str| listed.iter().any(|one| near(one, text));
        let reads = |text: &str, item: &str| -> Option<String> {
            let pieces = self.asked.read(text).unwrap_or_default();
            let own = pieces
                .iter()
                .find(|p| p.items.iter().any(|one| one == item))?;
            let places = own.places.iter().map(|&(from, to)| &text[from..to]);
            Some(fold(&places.collect::<Vec<_>>().join(" ")))
        };
        if let Some(forms) = short_form(&word.title, &claim.text) {
            let known = forms.iter().any(|form| listed.contains(&fold(form)));
            let read = || {
                forms
                    .iter()
                    .any(|f| !nearly(&fold(f)) && reads(f, &word.item).is_some())
            };
            return Ok(told(known || read()));
        }
        let text = fold(&claim.text);
        if listed.contains(&text) {
            return Ok(Told::Form);
        }
        if let Some(form) = reads(&claim.text, &word.item) {
            let good = listed.contains(&form) || form == fold(&word.title) || !nearly(&form);
            if good && !self.is_accounted_for(word, &claim.text)? {
                return Ok(Told::Unknown);
            }
            return Ok(told(good));
        }
        let of_another = all
            .iter()
            .any(|one| one.item != word.item && reads(&claim.text, &one.item).is_some());
        if of_another || nearly(&text) {
            return Ok(Told::Other);
        }
        if self.is_accounted_for(word, &claim.text)? {
            return Ok(Told::Aside);
        }
        // The package reads it, but as another word.
        let tokens = self.tokens(&claim.text)?;
        let is_other = tokens.iter().any(|t| t.content && !t.items.is_empty());
        Ok(if is_other { Told::Other } else { Told::Unknown })
    }
}

/// Whether the title is equal to the text only if different letters count as the same, and the
/// package itself does not name it for this text.
fn respelled(word: &Word, token: &Token) -> bool {
    fold(&word.title) == fold(&token.text)
        && !same_spelling(&word.title, &token.text)
        && !token.items.contains(&word.item)
}

/// What a line says beside its word.
struct Said<'a> {
    head: &'a Head,
    beside: &'a [String],
    /// Every word of the text, the small ones as well.
    all: &'a [Token],
    /// Some letters were not read.
    unread: bool,
    meaning: &'a str,
    has_meaning: bool,
    wanted: &'a Wanted,
}

/// Each candidate once, and not too many of them.
fn limited(mut all: Vec<Candidate>) -> Vec<Candidate> {
    let mut seen = BTreeSet::new();
    all.retain(|one| seen.insert((one.item.clone(), one.meaning.clone())));
    // Every word keeps a place before a word gets a second one.
    let mut count = std::collections::BTreeMap::new();
    let mut order: Vec<(usize, Candidate)> = Vec::new();
    for one in all {
        let turn = count.entry(one.item.clone()).or_insert(0);
        order.push((*turn, one));
        *turn += 1;
    }
    if order.len() > MAX_CANDIDATES {
        order.sort_by_key(|(turn, _)| *turn);
        order.truncate(MAX_CANDIDATES);
    }
    order.into_iter().map(|(_, one)| one).collect()
}

fn add(words: &mut Vec<Rc<Word>>, more: impl Iterator<Item = Rc<Word>>) {
    for word in more {
        if !words.iter().any(|one| one.item == word.item) {
            words.push(word);
        }
    }
}
