//! What a language package tells the app, through eight calls. The core compares the names in
//! it and never looks inside them: no script, no kind of link and no idea of a "word" is built in.
//!
//! | Call | Question | Input | Output |
//! |---|---|---|---|
//! | `describe` | How does this language work? | nothing | [`Description`] |
//! | `links` | What belongs to these items? | [`LinksRequest`] | [`LinksPage`] |
//! | `read` | What is in this content? | [`ReadRequest`] | [`ReadPage`] |
//! | `ask` | How can these links be tested? | [`AskRequest`] | [`AskPage`] |
//! | `check` | Was this answer right? | [`CheckRequest`] | [`CheckResult`] |
//! | `sample` | What could these values be? | [`SampleRequest`] | [`SamplePage`] |
//! | `match` | Which item is this note about? | [`MatchRequest`] | [`MatchPage`] |
//! | `typed` | Which words could somebody have meant by this? | [`TypedRequest`] | [`TypedPage`] |
//!
//! Every output has a `check` that the host runs before anything else sees it.
use crate::{
    CollectionDescription, CollectionLevelMembership, LevelScale, LinguisticPresentation, Meaning,
    ResponseSpec, TextColoring,
    history::{
        Def, Dot, End, EndMeaning, Event, Got, Link, LinkEnd, Need, Refused, Response, Scaffold,
        ScaffoldKind, Share, Shown, WritingTag, given_away,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ITEMS: usize = 64;
pub const MAX_LINKS: usize = 256;
pub const MAX_GROUPS: usize = 5;
pub const MAX_FACTS: usize = 16;
pub const MAX_QUESTIONS: usize = 32;
/// The bounds of a sample and of the notes that are matched in one call.
pub const MAX_SAMPLE: usize = 24;
pub const MAX_NOTES: usize = 8;
pub const MAX_NOTE_BYTES: usize = 512;
pub const MAX_SAMPLE_BYTES: usize = 6_144;
/// So many close words are offered for a text that is no word.
pub const MAX_CLOSE: usize = 3;

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

/// Why a package has no answer although nothing is broken. Somebody can act on each of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoAnswer {
    /// The text is not in the language of this package.
    OtherLanguage,
    /// The dictionary that is in use has no such word.
    NoEntry,
}

/// What an answer to a question does not show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum QuestionLimit {
    /// The dictionary says it so, one sentence may mean it otherwise, and the learner is the judge.
    DictionaryFacts,
    /// Recognizing one of a few is easier than recalling it.
    FewOptions,
    /// A rule is asked with one example of it.
    OneExample,
}

fn rule(holds: bool, broken: &'static str) -> Result<(), Refused> {
    holds.then_some(()).ok_or(Refused::Rule(broken))
}

fn distinct<T: Ord>(values: impl IntoIterator<Item = T>) -> bool {
    let mut seen = BTreeSet::new();
    values.into_iter().all(|value| seen.insert(value))
}

// describe

/// What a place on a channel counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Unit {
    /// UTF-8 bytes of the content.
    Text,
    /// Milliseconds.
    Time,
}
/// What stands on a channel for somebody who wants to hear an item.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Heard {
    /// Its usual writing, which a voice can read aloud.
    Written,
    /// How it sounds, written so that a voice can read it aloud.
    Reading,
    /// How it sounds, in signs for the eye alone, such as phonetic ones.
    Notation,
    /// The sound itself, with nothing written for it.
    Sound,
}
record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Channel {
        id: String,
        label: String,
        unit: Unit,
        /// Missing: it says nothing about how an item sounds, no voice is given it, and a film that
        /// plays gives nothing of it away.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        heard: Option<Heard>,
    }
);
record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    EndKind {
        end: End,
        label: String,
    }
);
record!(
    /// One sort of link, such as from a form to a sound, with the ends it has.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    LinkKind {
        id: String,
        label: String,
        ends: Vec<EndKind>,
    }
);
record!(
    /// What a list calls an ability: one kind of link, asked from the same end for every item. What
    /// a learner has of one item is the link itself, with its end.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Ability {
        id: String,
        label: String,
        kind: String,
        end: End,
    }
);
record!(
    /// What an activity takes. The ways are alternatives, and one way needs all of its
    /// abilities. A situation is never stored as knowledge.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Situation {
        id: String,
        label: String,
        ways: Vec<Vec<String>>,
    }
);
record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Description {
    language: String,
    label: String,
    attribution: String,
    /// The writing of its texts, so that they are drawn in the right letter shapes. Missing: it
    /// claims none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    writing: Option<WritingTag>,
    channels: Vec<Channel>,
    kinds: Vec<LinkKind>,
    /// The first one colours content.
    abilities: Vec<Ability>,
    situations: Vec<Situation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bridges: Vec<BridgeKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    level_scales: Option<Vec<LevelScale>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text_coloring: Option<TextColoring>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    catalog: Option<CollectionDescription>,
});

impl Description {
    fn heard(&self, shown: &Shown) -> Option<Heard> {
        let mut channels = self.channels.iter();
        channels.find(|channel| channel.id == shown.ch)?.heard
    }

    /// Whether somebody who sees this sees how an item sounds.
    #[must_use]
    pub fn is_reading(&self, shown: &Shown) -> bool {
        matches!(self.heard(shown), Some(Heard::Reading | Heard::Notation))
    }

    /// Whether somebody who hears an item has this.
    #[must_use]
    pub fn is_sound(&self, shown: &Shown) -> bool {
        match self.heard(shown) {
            Some(Heard::Reading | Heard::Notation | Heard::Sound) => true,
            Some(Heard::Written) | None => false,
        }
    }

    fn kind(&self, id: &str) -> Option<&LinkKind> {
        self.kinds.iter().find(|kind| kind.id == id)
    }

    pub fn check(&self) -> Result<(), Refused> {
        rule(!self.channels.is_empty(), "a language has a channel")?;
        rule(!self.abilities.is_empty(), "a language has an ability")?;
        rule(
            distinct(self.channels.iter().map(|channel| &channel.id))
                && distinct(self.kinds.iter().map(|kind| &kind.id))
                && distinct(self.abilities.iter().map(|ability| &ability.id))
                && distinct(self.situations.iter().map(|situation| &situation.id))
                && distinct(self.bridges.iter().map(|bridge| &bridge.id)),
            "every name in a description is given once",
        )?;
        for kind in &self.kinds {
            rule(kind.ends.len() >= 2, "a link has two ends or more")?;
            rule(
                distinct(kind.ends.iter().map(|end| &end.end)),
                "the ends of a link differ",
            )?;
        }
        for ability in &self.abilities {
            let kind = self.kind(&ability.kind);
            rule(
                kind.is_some_and(|kind| kind.ends.iter().any(|end| end.end == ability.end)),
                "an ability is an end of a declared kind",
            )?;
        }
        let known = |id: &String| self.abilities.iter().any(|ability| ability.id == *id);
        rule(
            self.situations.iter().all(|situation| {
                let mut ways = situation.ways.iter();
                !situation.ways.is_empty()
                    && ways.all(|way| !way.is_empty() && way.iter().all(known))
            }),
            "a situation needs declared abilities",
        )
    }
}

// links

/// Which items to return.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case", deny_unknown_fields)]
pub enum LinksRequest {
    /// These items, also under older names. `seen` decides the main links: the form that was
    /// just read comes before the usual one. `hints` are the package's own, from `read`.
    Items {
        items: Vec<Dot>,
        seen: Vec<Dot>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hints: Vec<String>,
    },
    /// The next items of the whole package, for lists.
    Page { after: Option<String>, limit: u32 },
    /// The items connected to this one.
    Around { item: Dot, after: Option<String> },
}

record!(
    /// A link of an item, with what its ends mean in this release.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    ItemLink {
        link: Link,
        kind: String,
        ends: BTreeMap<End, EndMeaning>,
        /// The display group its meaning belongs to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        /// Where it holds, if that is limited: a region, a politeness, a period.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<String>,
        /// Older names with exactly the same meaning. The history under them counts fully.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        same_as: Vec<Link>,
        /// The link this one was split from. That one keeps its own state; this one starts
        /// untracked.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        split_from: Vec<Link>,
    }
);

impl ItemLink {
    /// Whether it fits its language, and can be kept with an answer or a tap about it.
    fn check(&self, language: &Description) -> Result<(), Refused> {
        let kind = language
            .kind(&self.kind)
            .ok_or(Refused::Rule("a link has a declared kind"))?;
        rule(
            kind.ends.len() == self.ends.len()
                && kind.ends.iter().all(|end| self.ends.contains_key(&end.end)),
            "a link has exactly the ends of its kind",
        )?;
        rule(
            !self.same_as.contains(&self.link) && !self.split_from.contains(&self.link),
            "a link is not its own older name",
        )?;
        self.definition("package", "release").check()
    }

    /// The event that keeps what the link meant when it was used.
    #[must_use]
    pub fn definition(&self, package: &str, release: &str) -> Event {
        Event::Def(Def {
            pkg: package.to_owned(),
            rel: release.to_owned(),
            link: self.link.clone(),
            kind: self.kind.clone(),
            ends: self.ends.clone(),
            place: self.place.clone(),
        })
    }
}

record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Listed {
    kind: String,
    scopes: Vec<String>,
    levels: Vec<CollectionLevelMembership>,
    /// Abilities it has that can never be asked fairly, such as a word that stands in its meaning.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unasked: Vec<String>,
});
record!(
    /// Something the package tells about an item that nobody is tested on.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Fact { label: String, values: Vec<String>, attribution: String }
);
record!(
    /// Something a learner can look up, with everything that can be known about it.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Item {
        item: Dot,
        /// What sort of thing it is, in the package's own words.
        label: String,
        /// Its title, and after it how it sounds if the title does not say so. What a voice can read
        /// aloud follows from the channel of each.
        shown: Vec<Shown>,
        links: Vec<ItemLink>,
        /// Where lists put it, in the names of the catalog.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        listed: Option<Listed>,
        /// The link that stands for each ability in lists and colours.
        main: BTreeMap<String, LinkEnd>,
        /// Some links were left out, such as rare forms. They come when `seen` names them.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        senses: Vec<Meaning>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        presentation: Option<LinguisticPresentation>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        facts: Vec<Fact>,
        /// It is nothing to study by itself, such as an ending. A text still shows it and it can be
        /// looked up, but no list, count, goal or question is about it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        not_studied: bool,
        /// How often it is met: times per million words of running text. Missing: not known, and no
        /// guess belongs here. Word Sync then asks what the learner met, saved or has on a goal
        /// first, after that items with more links and meanings before those with fewer, and mixes
        /// what is equal, the same way each time for the same learner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        per_million: Option<f64>,
        attribution: String,
    }
);
record!(
    /// How an item sounds, by what its package says about its channels.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    Sounds {
        /// For the eye, where the title does not say it.
        shown: Option<String>,
        /// The same, only if a voice can read it aloud. A saved word keeps it.
        reading: Option<String>,
        /// What a voice reads aloud. Missing: nothing here can be said.
        spoken: Option<String>,
    }
);

impl Item {
    #[must_use]
    pub fn sounds(&self, language: &Description) -> Sounds {
        let first = |is: &dyn Fn(&Shown) -> bool| {
            let mut shown = self.shown.iter();
            shown.find(|shown| is(shown)).map(|shown| shown.v.clone())
        };
        let on = |heard| move |shown: &Shown| language.heard(shown) == Some(heard);
        let reading = first(&on(Heard::Reading));
        Sounds {
            shown: first(&|shown| language.is_reading(shown)),
            spoken: reading.clone().or_else(|| first(&on(Heard::Written))),
            reading,
        }
    }
}

record!(
    /// A way in which two links are near each other.
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    BridgeKind { id: String, label: String }
);
record!(
    /// Two links that can help or confuse each other. It is never knowledge.
    Bridge {
        kind: String,
        from: LinkEnd,
        to: LinkEnd,
        /// Missing: not measured, which counts as nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        helps: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confuses: Option<f64>,
    }
);
record!(LinksPage {
    items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bridges: Vec<Bridge>,
    /// Set if something was left out.
    next: Option<String>,
    /// How many items the whole list has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total: Option<u32>,
});

impl LinksPage {
    /// The request says whether these are entries of the whole list, never the answer.
    pub fn check(&self, language: &Description, in_list: bool) -> Result<(), Refused> {
        rule(self.items.len() <= MAX_ITEMS, "too many items on a page")?;
        for item in &self.items {
            item.check(language, in_list)?;
        }
        let fraction = |value: &Option<f64>| value.is_none_or(|value| (0.0..=1.0).contains(&value));
        rule(
            self.bridges
                .iter()
                .all(|bridge| fraction(&bridge.helps) && fraction(&bridge.confuses)),
            "a bridge has a strength from 0 to 1",
        )?;
        let kinds: BTreeSet<_> = language.bridges.iter().map(|kind| &kind.id).collect();
        let links = self.items.iter().flat_map(|item| &item.links);
        let links: BTreeSet<_> = links.map(|link| &link.link).collect();
        rule(
            self.bridges
                .iter()
                .all(|bridge| kinds.contains(&bridge.kind) && links.contains(&bridge.to.link)),
            "a bridge has a declared kind and leads to an item on its page",
        )
    }
}

impl Item {
    /// The link that stands for each ability if this meaning is the one that is meant. A link that
    /// names no meaning, such as how a form is read, holds for all of them. One that names another
    /// meaning is never taken, so an ability can have none.
    #[must_use]
    pub fn meant_by(&self, meaning: &Dot, language: &Description) -> BTreeMap<String, LinkEnd> {
        let meanings: BTreeSet<&Dot> = self.senses.iter().map(|sense| &sense.dot).collect();
        let names = |link: &ItemLink, dot: &Dot| link.ends.values().any(|end| end.dot == *dot);
        let names_other = |link: &ItemLink| {
            let mut dots = link.ends.values().map(|end| &end.dot);
            dots.any(|dot| dot != meaning && meanings.contains(dot))
        };
        let meant = language.abilities.iter().filter_map(|ability| {
            let main = self.main.get(&ability.id)?;
            let main = self.links.iter().find(|link| link.link == main.link)?;
            let fits = self.links.iter().filter(|link| link.kind == ability.kind);
            // The form that was met stays, if this meaning goes with it. Else the first one.
            let met = |link: &ItemLink| {
                let ends = main.ends.values();
                ends.filter(|end| names(link, &end.dot)).count()
            };
            let best = fits.filter(|link| !names_other(link)).rev();
            let best = best.max_by_key(|link| (names(link, meaning), met(link)))?;
            let end = LinkEnd {
                link: best.link.clone(),
                end: ability.end.clone(),
            };
            Some((ability.id.clone(), end))
        });
        meant.collect()
    }

    /// An entry of the whole list may name its main links without explaining them.
    fn check(&self, language: &Description, in_list: bool) -> Result<(), Refused> {
        rule(!self.shown.is_empty(), "an item can be shown")?;
        rule(self.links.len() <= MAX_LINKS, "too many links on an item")?;
        let filled = |fact: &Fact| !fact.label.is_empty() && !fact.values.is_empty();
        rule(
            self.facts.len() <= MAX_FACTS && self.facts.iter().all(filled),
            "an item has a few facts, each with a value",
        )?;
        let possible = |times: f64| times > 0.0 && times <= 1_000_000.0;
        rule(
            self.per_million.is_none_or(possible),
            "an item is met more than never and at most a million times in a million words",
        )?;
        rule(
            distinct(self.links.iter().map(|link| &link.link)),
            "an item has each link once",
        )?;
        let groups: BTreeSet<_> = self
            .links
            .iter()
            .filter_map(|link| link.group.as_ref())
            .collect();
        rule(
            groups.len() <= MAX_GROUPS,
            "an item has at most five groups",
        )?;
        for link in &self.links {
            link.check(language)?;
        }
        for (ability, main) in &self.main {
            let ability = language
                .abilities
                .iter()
                .find(|declared| declared.id == *ability)
                .ok_or(Refused::Rule("a main link has a declared ability"))?;
            let named = self.links.iter().find(|link| link.link == main.link);
            rule(
                main.end == ability.end && named.map_or(in_list, |link| link.kind == ability.kind),
                "a main link belongs to its item and its ability",
            )?;
        }
        Ok(())
    }
}

// read

record!(
    /// Pieces of content, each on one channel.
    ReadRequest { content: Vec<Shown> }
);
record!(
    /// An item with the dots that are really there, such as its form and its sound.
    FoundItem {
        item: Dot,
        dots: Vec<Dot>,
        /// What else the text tells the package about the item. It comes back in `links`, means
        /// nothing to anybody else, and is never kept in the history. One call is about several
        /// items, so each hint names its own.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hints: Vec<String>,
    }
);
record!(
    /// One thing found in a piece. Several places: scattered. A place with no length: invisible.
    Found {
        /// Several if the package is unsure, the likeliest first. Empty: a word it has no entry for,
        /// or only for the parts it is built from. What is no word at all is not named.
        items: Vec<FoundItem>,
        /// In the unit of the channel.
        places: Vec<(u32, u32)>,
        /// The other entries of the same piece this one is built from.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<u32>,
        /// The same content written cleanly, such as without half-width signs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clean: Option<String>,
        /// It carries meaning by itself, so its meaning is worth showing nearby.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        content: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        presentation: Option<LinguisticPresentation>,
    }
);
record!(
    /// What was found in each piece, in the order of the request.
    ReadPage { found: Vec<Vec<Found>> }
);

impl ReadPage {
    pub fn check(&self, language: &Description, request: &ReadRequest) -> Result<(), Refused> {
        rule(
            self.found.len() == request.content.len(),
            "every piece of content has its own result",
        )?;
        for (piece, found) in request.content.iter().zip(&self.found) {
            let channel = language
                .channels
                .iter()
                .find(|channel| channel.id == piece.ch)
                .ok_or(Refused::Rule("content is on a declared channel"))?;
            for (at, entry) in found.iter().enumerate() {
                rule(!entry.places.is_empty(), "a found thing has a place")?;
                let inside = |place: u32| match channel.unit {
                    Unit::Text => piece.v.is_char_boundary(place as usize),
                    Unit::Time => true,
                };
                rule(
                    entry
                        .places
                        .iter()
                        .all(|&(from, to)| from <= to && inside(from) && inside(to)),
                    "a place is a stretch of the content",
                )?;
                rule(
                    entry
                        .of
                        .iter()
                        .all(|&part| part as usize != at && (part as usize) < found.len()),
                    "a found thing is built from other entries",
                )?;
            }
        }
        Ok(())
    }
}

// ask

record!(
    /// The learner's own Material. The package adds no meaning to it.
    OwnContent {
        /// The Material. Its links are named by it, so that an edit keeps the history.
        id: String,
        form: String,
        sound: String,
        meaning: String,
        audio: Option<String>,
    }
);
record!(
    /// Asks for a question with options. The seed fixes their order.
    Options { seed: u32, others: Vec<Dot> }
);
record!(AskRequest {
    item: Option<Dot>,
    own: Option<OwnContent>,
    /// The links to test. Empty: everything that can be asked.
    links: Vec<LinkEnd>,
    options: Option<Options>,
});
record!(
    /// One part of a question that gets its own result.
    AskedPart {
        id: String,
        label: String,
        /// The ability this part stands for, if it stands for one.
        ability: Option<String>,
        need: Need,
    }
);
record!(
    /// A scaffold the app may show, by the package's own name for it.
    OfferedScaffold {
        label: String,
        scaffold: Scaffold,
    }
);
record!(
    /// Everything that can be asked together. What gives another part away is another question.
    Question {
        task: String,
        cue: Vec<Shown>,
        answer: Vec<Shown>,
        parts: Vec<AskedPart>,
        /// The links it asks about and those of its options, as this release explains them.
        links: Vec<ItemLink>,
        /// What the cue itself gives away, and what the solution does for questions that come
        /// later.
        scaffolds: Vec<Scaffold>,
        offered: Vec<OfferedScaffold>,
        response: ResponseSpec,
        /// The link each option belongs to, by the name of the option: what somebody who takes a
        /// wrong one may mix up. An option that belongs to none is missing here.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        stands_for: BTreeMap<String, LinkEnd>,
        attribution: String,
        limit: QuestionLimit,
    }
);
record!(AskPage {
    questions: Vec<Question>,
    /// Links that were asked for and cannot be tested without giving them away.
    left_out: Vec<LinkEnd>,
});

impl AskPage {
    pub fn check(&self, language: &Description, request: &AskRequest) -> Result<(), Refused> {
        rule(self.questions.len() <= MAX_QUESTIONS, "too many questions")?;
        rule(
            distinct(self.questions.iter().map(|question| &question.task)),
            "every question has its own name",
        )?;
        for question in &self.questions {
            question.check(language)?;
        }
        let asked: BTreeSet<_> = self
            .questions
            .iter()
            .flat_map(|question| &question.parts)
            .flat_map(|part| part.need.uses())
            .map(|link| &link.of)
            .collect();
        rule(
            request
                .links
                .iter()
                .all(|link| asked.contains(link) || self.left_out.contains(link)),
            "a link that cannot be asked is named as left out",
        )
    }
}

impl Question {
    /// What its cue or its solution gives away.
    #[must_use]
    pub fn given_away(&self, by: &ScaffoldKind) -> BTreeMap<LinkEnd, Share> {
        let shown = self
            .scaffolds
            .iter()
            .filter(|scaffold| scaffold.kind == *by);
        let given = given_away(shown).into_iter();
        given.map(|(link, share)| (link.clone(), share)).collect()
    }

    fn check(&self, language: &Description) -> Result<(), Refused> {
        rule(!self.cue.is_empty(), "a question shows or plays something")?;
        let mut cue = self.cue.iter().map(|shown| &shown.writing);
        let first = cue.next();
        rule(
            cue.all(|writing| Some(writing) == first),
            "a question is in one writing",
        )?;
        rule(!self.parts.is_empty(), "a question asks something")?;
        rule(
            distinct(self.parts.iter().map(|part| &part.id)),
            "every part has its own name",
        )?;
        rule(
            self.links.len() <= MAX_LINKS
                && self.parts.iter().all(|part| {
                    let known = |link: &LinkEnd| self.links.iter().any(|one| one.link == link.link);
                    part.need.left(&|link| known(&link.of)).is_empty()
                }),
            "a question says what its links mean",
        )?;
        for link in &self.links {
            link.check(language)?;
        }
        self.response
            .validate()
            .map_err(|_| Refused::Rule("a question can be answered"))?;
        rule(
            self.stands_for.iter().all(|(option, of)| {
                let mut links = self.links.iter();
                self.response.has_option(option)
                    && links.any(|one| one.link == of.link && one.ends.contains_key(&of.end))
            }),
            "what an option stands for is a link the question explains",
        )?;
        rule(
            self.scaffolds
                .iter()
                .all(|shown| matches!(shown.kind, ScaffoldKind::Cue | ScaffoldKind::Solution)),
            "a question shows its cue and its solution",
        )?;
        rule(
            self.offered.iter().all(|offered| {
                matches!(&offered.scaffold.kind, ScaffoldKind::Package(name) if !name.is_empty())
            }),
            "an offered scaffold has the package's name",
        )?;
        let cue = self.given_away(&ScaffoldKind::Cue);
        rule(
            self.parts.iter().all(|part| {
                let given = |link: &LinkEnd| cue.get(link) == Some(&Share::All);
                !part.need.left(&|link| given(&link.of)).is_empty()
            }),
            "a question does not give away what it asks",
        )
    }
}

// check

record!(CheckRequest {
    task: String,
    response: Response,
});
record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    CheckedPart {
        id: String,
        got: Got,
    }
);
record!(
    #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
    CheckResult { parts: Vec<CheckedPart> });

impl CheckResult {
    /// `asked` are the names of the parts of the question.
    pub fn check<'a>(&self, asked: impl IntoIterator<Item = &'a str>) -> Result<(), Refused> {
        let asked: BTreeSet<_> = asked.into_iter().collect();
        let checked: BTreeSet<_> = self.parts.iter().map(|part| part.id.as_str()).collect();
        rule(
            checked == asked && self.parts.len() == asked.len(),
            "every asked part is judged once",
        )
    }
}

// sample

record!(
    /// Values of one field of somebody else's notes, as plain text. Nobody knows what they are.
    SampleRequest { values: Vec<String> }
);
record!(
    /// How many of the values can be read in this language, and as what. One value can count as
    /// several things.
    SamplePage {
        /// A word or a fixed expression and nothing else, in a form the package lists.
        words: u32,
        /// Only how something sounds, in the way this language writes that.
        sounds: u32,
        /// Running text.
        texts: u32,
        /// Those of the words and the texts that are written as hardly any other language would
        /// write them. Words that two languages share prove neither of them.
        own: u32,
    }
);

impl SampleRequest {
    pub fn check(&self) -> Result<(), Refused> {
        let is_short = |value: &String| value.len() <= MAX_NOTE_BYTES;
        rule(
            self.values.len() <= MAX_SAMPLE && self.values.iter().all(is_short),
            "a sample is small",
        )?;
        let bytes: usize = self.values.iter().map(String::len).sum();
        rule(bytes <= MAX_SAMPLE_BYTES, "a sample is small")
    }
}

impl SamplePage {
    pub fn check(&self, request: &SampleRequest) -> Result<(), Refused> {
        let most = request.values.len();
        let counts = [self.words, self.sounds, self.texts];
        rule(
            counts.iter().all(|count| *count as usize <= most)
                && self.own <= self.words + self.texts,
            "no more values are read than there were",
        )
    }
}

// match

record!(
    /// What a note says about a word. An empty sound, meaning or text: it says nothing about that.
    NoteText {
        form: String,
        sound: String,
        meaning: String,
        /// Something that may have the word in it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
    }
);
record!(MatchRequest {
    notes: Vec<NoteText>
});
record!(
    NoteMatch {
        /// The one item the note is about. Missing unless that is certain: the package has the form
        /// with this sound, and where several items share both, the meaning fits exactly one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<Dot>,
        /// The meanings of the item that the meaning of the note fits. Empty: nobody can tell which
        /// of its meanings the note is about.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        senses: Vec<Dot>,
        /// The package has the form.
        form: bool,
        /// Whether the sound belongs to the form, and the meaning to an item with both. Missing: the
        /// note says nothing about it, or it is written in a way the package cannot compare.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sound: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meaning: Option<bool>,
        /// Whether the text has the word in it, in any of its forms, and says more than that.
        /// Missing: the note has no text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<bool>,
    }
);
record!(MatchPage {
    notes: Vec<NoteMatch>
});

impl MatchRequest {
    pub fn check(&self) -> Result<(), Refused> {
        let is_short = |note: &NoteText| {
            let parts = [&note.form, &note.sound, &note.meaning, &note.text];
            parts.iter().all(|part| part.len() <= MAX_NOTE_BYTES)
        };
        rule(
            self.notes.len() <= MAX_NOTES && self.notes.iter().all(is_short),
            "a few short notes are matched at once",
        )
    }
}

impl MatchPage {
    pub fn check(&self, request: &MatchRequest) -> Result<(), Refused> {
        rule(
            self.notes.len() == request.notes.len(),
            "every note has its own result",
        )?;
        rule(
            self.notes.iter().all(|note| {
                let is_certain = note.form && note.sound != Some(false);
                (note.item.is_none() || is_certain)
                    && (note.item.is_some() || note.senses.is_empty())
            }),
            "only a note with a known form and sound is certain",
        )
    }
}

// typed

record!(
    /// What somebody typed. It may be no word, or none of this language.
    TypedRequest { text: String }
);
record!(TypedPage {
    /// Every item the whole text is a form of, the likeliest first. If several fit, all are here:
    /// nobody may choose between them in silence.
    exact: Vec<FoundItem>,
    /// Only if there is none: what the text may be a slip of, the likeliest first.
    close: Vec<Dot>,
});

impl TypedRequest {
    pub fn check(&self) -> Result<(), Refused> {
        rule(
            !self.text.trim().is_empty() && self.text.len() <= MAX_NOTE_BYTES,
            "a typed text is short",
        )
    }
}

impl TypedPage {
    pub fn check(&self) -> Result<(), Refused> {
        rule(self.exact.len() <= MAX_ITEMS, "too many items for a text")?;
        rule(
            distinct(self.exact.iter().map(|found| &found.item)) && distinct(&self.close),
            "an item is named once for a text",
        )?;
        rule(
            self.close.len() <= MAX_CLOSE && (self.exact.is_empty() || self.close.is_empty()),
            "a few close items are named, and only for a text that is none",
        )
    }
}
