//! A running Anki, reached through the AnkiConnect add-on's local HTTP API (version 6). It gives the
//! same notes, cards and card layouts as a file, so both are read by the same code.
use crate::execution::Failure;
use base64::Engine;
use mlearn_core::{
    AnkiPeer, AnkiSettings, EXCHANGE_CHUNK, EXCHANGE_ITEMS, Failure as Told, Reach, Service,
};
use mlearn_storage::anki_source::{
    AnkiCard, AnkiKind, AnkiLook, AnkiReview, AnkiSource, FIELD_BYTES, SourceNote, anki_name,
};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    marker::PhantomData,
    time::Duration,
};

const RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const MEDIA_BYTES: usize = 32 * 1024 * 1024;
/// How many reviews of one card are read.
const REVIEWS: usize = 100_000;

#[derive(Debug)]
pub(crate) enum PeerError {
    NotConfigured,
    /// A loopback endpoint on a phone names the phone itself, not a desktop running Anki.
    UnavailableHere,
    NotRunning,
    Rejected,
}

impl From<PeerError> for Failure {
    fn from(error: PeerError) -> Self {
        Self::Told(Told::Unreachable {
            service: Service::Anki,
            why: error.why(),
        })
    }
}

impl PeerError {
    pub const fn why(&self) -> Reach {
        match self {
            Self::NotConfigured => Reach::NoAddress,
            Self::UnavailableHere => Reach::ThisDevice,
            Self::NotRunning => Reach::Silent,
            Self::Rejected => Reach::Refuses,
        }
    }
}

/// Everything that is ever asked of a running Anki. Notes that mLearn did not make are the learner's:
/// the only action that writes adds one.
enum Action<'a> {
    Version,
    DeckNames,
    ModelNames,
    ModelFieldNames(&'a str),
    ModelNamesAndIds,
    DeckNamesAndIds,
    FindNotes(&'a str),
    FindCards(&'a str),
    CardsInfo(&'a [i64]),
    RetrieveMediaFile(&'a str),
    ModelTemplates(&'a str),
    NotesInfo(&'a [i64]),
    GetReviewsOfCards(&'a [String]),
    AddNote {
        settings: &'a AnkiSettings,
        fields: BTreeMap<String, String>,
    },
}

impl Action<'_> {
    fn request(&self) -> Value {
        let (action, params) = match self {
            Self::Version => ("version", json!({})),
            Self::DeckNames => ("deckNames", json!({})),
            Self::ModelNames => ("modelNames", json!({})),
            Self::ModelFieldNames(kind) => ("modelFieldNames", json!({ "modelName": kind })),
            Self::ModelNamesAndIds => ("modelNamesAndIds", json!({})),
            Self::DeckNamesAndIds => ("deckNamesAndIds", json!({})),
            Self::FindNotes(query) => ("findNotes", json!({ "query": query })),
            Self::FindCards(query) => ("findCards", json!({ "query": query })),
            Self::CardsInfo(cards) => ("cardsInfo", json!({ "cards": cards })),
            Self::RetrieveMediaFile(name) => ("retrieveMediaFile", json!({ "filename": name })),
            Self::ModelTemplates(kind) => ("modelTemplates", json!({ "modelName": kind })),
            Self::NotesInfo(notes) => ("notesInfo", json!({ "notes": notes })),
            Self::GetReviewsOfCards(cards) => ("getReviewsOfCards", json!({ "cards": cards })),
            Self::AddNote { settings, fields } => (
                "addNote",
                json!({ "note": {
                    "deckName": settings.deck, "modelName": settings.note_type, "fields": fields, "tags": ["mlearn"],
                    "options": { "allowDuplicate": false, "duplicateScope": "deck" },
                }}),
            ),
        };
        json!({ "action": action, "version": 6, "params": params })
    }
}

#[derive(Clone)]
pub(crate) struct Peer {
    client: reqwest::Client,
    url: reqwest::Url,
}

/// A JSON object in the order it was written. The cards of a note type have no numbers there, only
/// their order.
struct Ordered<T>(Vec<(String, T)>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
            type Value = Ordered<T>;
            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Ordered(entries))
            }
        }
        deserializer.deserialize_map(Entries(PhantomData))
    }
}

#[derive(Deserialize)]
struct Layout {
    #[serde(rename = "Front")]
    front: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Field {
    value: String,
    order: i64,
}

/// A note or a card that was deleted meanwhile comes back as an empty object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    note_id: Option<i64>,
    #[serde(default)]
    model_name: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    fields: BTreeMap<String, Field>,
    #[serde(default, rename = "mod")]
    modified: i64,
    #[serde(default)]
    cards: Vec<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    card_id: Option<i64>,
    #[serde(default)]
    note: i64,
    #[serde(default)]
    ord: i64,
    #[serde(default)]
    deck_name: String,
}

#[derive(Deserialize)]
struct Review {
    id: i64,
    ease: i64,
    #[serde(default)]
    ivl: i64,
    #[serde(default)]
    time: i64,
}

/// The notes of a running Anki that were read so far.
pub(crate) struct Pulling {
    pub peer: Peer,
    pub source: AnkiSource,
    ids: Vec<i64>,
    kinds: BTreeMap<String, i64>,
    decks: BTreeMap<String, i64>,
    /// The home of each card that a filtered deck holds just now.
    homes: BTreeMap<i64, String>,
}

fn quoted(deck: &str) -> String {
    let mut out = String::from("deck:\"");
    for letter in deck.chars() {
        // In a search these stand for something else.
        if matches!(letter, '\\' | '"' | '*' | '_') {
            out.push('\\');
        }
        out.push(letter);
    }
    out.push('"');
    out
}

impl Peer {
    pub fn new(settings: &AnkiSettings, mobile: bool) -> Result<Self, PeerError> {
        if settings.endpoint.is_empty() {
            return Err(PeerError::NotConfigured);
        }
        let url = reqwest::Url::parse(&settings.endpoint).map_err(|_| PeerError::NotConfigured)?;
        let host = url.host_str().ok_or(PeerError::NotConfigured)?;
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
        if mobile && loopback {
            return Err(PeerError::UnavailableHere);
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| PeerError::NotRunning)?;
        Ok(Self { client, url })
    }

    fn call<T: DeserializeOwned>(&self, action: &Action<'_>) -> Result<T, PeerError> {
        let request = self
            .client
            .post(self.url.clone())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(action.request().to_string());
        let body = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| PeerError::NotRunning)?
            .block_on(async move {
                let mut response = request.send().await.map_err(|_| PeerError::NotRunning)?;
                if !response.status().is_success() {
                    return Err(PeerError::Rejected);
                }
                let mut body = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(|_| PeerError::NotRunning)? {
                    if body.len() + chunk.len() > RESPONSE_BYTES {
                        return Err(PeerError::Rejected);
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(body)
            })?;
        #[derive(Deserialize)]
        struct Failed {
            #[serde(default)]
            error: Option<Value>,
        }
        #[derive(Deserialize)]
        struct Reply<T> {
            result: T,
        }
        let failed: Failed = serde_json::from_slice(&body).map_err(|_| PeerError::Rejected)?;
        if failed.error.is_some() {
            return Err(PeerError::Rejected);
        }
        let reply: Reply<T> = serde_json::from_slice(&body).map_err(|_| PeerError::Rejected)?;
        Ok(reply.result)
    }

    pub fn status(&self) -> Result<AnkiPeer, PeerError> {
        if self.call::<i64>(&Action::Version)? < 6 {
            return Err(PeerError::Rejected);
        }
        let names = |action: &Action<'_>| -> Result<Vec<String>, PeerError> {
            let mut names: Vec<String> = self.call(action)?;
            names.truncate(1000);
            Ok(names)
        };
        Ok(AnkiPeer::Connected {
            decks: names(&Action::DeckNames)?,
            note_types: names(&Action::ModelNames)?,
        })
    }

    pub fn field_names(&self, kind: &str) -> Result<Vec<String>, PeerError> {
        self.call(&Action::ModelFieldNames(kind))
    }

    /// Asks what there is. The notes follow a few at a time.
    pub fn pull(self) -> Result<Pulling, PeerError> {
        let kinds: BTreeMap<String, i64> = self.call(&Action::ModelNamesAndIds)?;
        let decks: BTreeMap<String, i64> = self.call(&Action::DeckNamesAndIds)?;
        let mut ids: Vec<i64> = self.call(&Action::FindNotes("deck:*"))?;
        if ids.len() > EXCHANGE_ITEMS {
            return Err(PeerError::Rejected);
        }
        ids.sort_unstable();
        let held: Vec<i64> = self.call(&Action::FindCards("deck:filtered"))?;
        let held: BTreeSet<_> = held.into_iter().collect();
        let mut homes: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        for deck in decks.keys().filter(|_| !held.is_empty()) {
            let query = format!("{} deck:filtered", quoted(deck));
            let found: Vec<i64> = self.call(&Action::FindCards(&query))?;
            for card in found {
                homes.entry(card).or_default().push(deck.clone());
            }
        }
        // The filtered deck finds the card too, and so does every deck above its home.
        let mut home = BTreeMap::new();
        let cards: Vec<_> = held.into_iter().collect();
        for cards in cards.chunks(EXCHANGE_CHUNK as usize) {
            for card in self.cards(cards)? {
                let Some(id) = card.card_id else { continue };
                let decks = homes.remove(&id).unwrap_or_default().into_iter();
                let decks = decks.filter(|deck| *deck != card.deck_name);
                if let Some(deck) = decks.max_by_key(String::len) {
                    home.insert(id, deck);
                }
            }
        }
        Ok(Pulling {
            source: AnkiSource {
                kinds: BTreeMap::new(),
                decks: decks
                    .iter()
                    .map(|(name, id)| (*id, anki_name(name)))
                    .collect(),
                notes: Vec::new(),
            },
            peer: self,
            ids,
            kinds,
            decks,
            homes: home,
        })
    }

    fn cards(&self, ids: &[i64]) -> Result<Vec<Card>, PeerError> {
        self.call(&Action::CardsInfo(ids))
    }

    pub fn media(&self, name: &str) -> Result<Option<Vec<u8>>, PeerError> {
        let found: Value = self.call(&Action::RetrieveMediaFile(name))?;
        let Some(data) = found.as_str() else {
            return Ok(None);
        };
        if data.len() > MEDIA_BYTES / 3 * 4 + 4 {
            return Ok(None);
        }
        Ok(base64::engine::general_purpose::STANDARD.decode(data).ok())
    }

    pub fn add(
        &self,
        settings: &AnkiSettings,
        fields: BTreeMap<String, String>,
    ) -> Result<i64, PeerError> {
        self.call(&Action::AddNote { settings, fields })
    }
}

impl Pulling {
    pub fn total(&self) -> usize {
        self.ids.len()
    }

    fn kind(
        &mut self,
        name: &str,
        fields: &BTreeMap<String, Field>,
    ) -> Result<Option<i64>, PeerError> {
        let Some(id) = self.kinds.get(name).copied() else {
            return Ok(None);
        };
        if let std::collections::btree_map::Entry::Vacant(place) = self.source.kinds.entry(id) {
            let layouts: Ordered<Layout> = self.peer.call(&Action::ModelTemplates(name))?;
            let mut names: Vec<_> = fields
                .iter()
                .map(|(name, field)| (field.order, name))
                .collect();
            names.sort_unstable();
            place.insert(AnkiKind {
                name: anki_name(name),
                look: AnkiLook {
                    fields: names.into_iter().map(|(_, name)| anki_name(name)).collect(),
                    fronts: (0..)
                        .zip(layouts.0)
                        .map(|(ord, (_, card))| (ord, card.front))
                        .collect(),
                },
                ..AnkiKind::default()
            });
        }
        Ok(Some(id))
    }

    /// Reads the next notes, and says up to where it is now.
    pub fn next(&mut self, offset: usize) -> Result<usize, PeerError> {
        let start = offset.min(self.ids.len());
        let end = (start + EXCHANGE_CHUNK as usize).min(self.ids.len());
        // A repeated call reads the same notes again and keeps them once.
        let ids = self.ids[start..end].to_vec();
        let Some(first) = ids.first().copied() else {
            return Ok(end);
        };
        self.source.notes.retain(|note| note.id < first);
        let notes: Vec<Note> = self.peer.call(&Action::NotesInfo(&ids))?;
        let cards: Vec<i64> = notes
            .iter()
            .flat_map(|note| note.cards.iter().copied())
            .collect();
        let mut found: BTreeMap<i64, Vec<AnkiCard>> = BTreeMap::new();
        if !cards.is_empty() {
            let names: Vec<_> = cards.iter().map(i64::to_string).collect();
            let mut reviews: BTreeMap<String, Vec<Review>> =
                self.peer.call(&Action::GetReviewsOfCards(&names))?;
            for card in self.peer.cards(&cards)? {
                let Some(id) = card.card_id else { continue };
                let home = self.homes.get(&id).unwrap_or(&card.deck_name);
                let reviews = reviews.remove(&id.to_string()).unwrap_or_default();
                let reviews = reviews.into_iter().take(REVIEWS);
                let reviews = reviews.filter(|review| (1..=4).contains(&review.ease));
                let reviews = reviews.map(|review| AnkiReview {
                    id: review.id,
                    ease: review.ease as u8,
                    interval_days: review.ivl.max(0),
                    duration_ms: review.time.clamp(0, i64::from(u32::MAX)) as u32,
                    look: None,
                });
                let mut reviews: Vec<_> = reviews.collect();
                reviews.sort_by_key(|review| review.id);
                found.entry(card.note).or_default().push(AnkiCard {
                    id,
                    ord: card.ord,
                    deck: self.decks.get(home).copied().unwrap_or(0),
                    reviews,
                });
            }
        }
        for note in notes {
            let Some(id) = note.note_id else { continue };
            let Some(kind) = self.kind(&note.model_name, &note.fields)? else {
                continue;
            };
            let mut values: Vec<_> = note.fields.into_values().collect();
            values.sort_by_key(|field| field.order);
            if values.iter().any(|field| field.value.len() > FIELD_BYTES) {
                return Err(PeerError::Rejected);
            }
            let mut cards = found.remove(&id).unwrap_or_default();
            cards.sort_by_key(|card| (card.ord, card.id));
            self.source.notes.push(SourceNote {
                id,
                guid: String::new(),
                kind,
                modified: note.modified,
                tags: note.tags.into_iter().take(64).collect(),
                values: values.into_iter().map(|field| field.value).collect(),
                cards,
            });
        }
        Ok(end)
    }
}
