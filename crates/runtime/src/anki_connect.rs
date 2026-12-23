//! A live Anki peer reached through the AnkiConnect add-on's local HTTP API (version 6).
use base64::Engine;
use mlearn_core::{AnkiPeer, AnkiSettings, ImportedReview};
use mlearn_storage::{anki_collection::AnkiNote, anki_front};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

const RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const MEDIA_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum PeerError {
    NotConfigured,
    /// A loopback endpoint on a phone names the phone itself, not a desktop running Anki.
    UnavailableHere,
    NotRunning,
    Rejected,
}

impl PeerError {
    pub fn reason(&self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::UnavailableHere => "unavailable_here",
            Self::NotRunning => "not_running",
            Self::Rejected => "rejected",
        }
    }
}

pub(crate) struct Peer {
    client: reqwest::Client,
    url: reqwest::Url,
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

    fn call(&self, action: &str, params: Value) -> Result<Value, PeerError> {
        let request = self
            .client
            .post(self.url.clone())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(json!({ "action": action, "version": 6, "params": params }).to_string());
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
        let mut reply: Value =
            serde_json::from_slice(&body).map_err(|_| PeerError::Rejected)?;
        match reply.get("error") {
            None | Some(Value::Null) => Ok(reply["result"].take()),
            Some(_) => Err(PeerError::Rejected),
        }
    }

    pub fn status(&self) -> Result<AnkiPeer, PeerError> {
        let version = self.call("version", json!({}))?.as_i64().unwrap_or(0);
        if version < 6 {
            return Err(PeerError::Rejected);
        }
        let names = |value: Value| -> Vec<String> {
            value.as_array().map(|list| list.iter().take(1000).filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default()
        };
        Ok(AnkiPeer::Connected {
            decks: names(self.call("deckNames", json!({}))?),
            note_types: names(self.call("modelNames", json!({}))?),
        })
    }

    pub fn note_ids(&self, deck: &str) -> Result<Vec<i64>, PeerError> {
        let query = format!("deck:\"{}\"", deck.replace('\\', "\\\\").replace('"', "\\\""));
        let mut ids: Vec<i64> = self
            .call("findNotes", json!({ "query": query }))?
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn notes(&self, ids: &[i64]) -> Result<Vec<AnkiNote>, PeerError> {
        let infos = self.call("notesInfo", json!({ "notes": ids }))?;
        let mut notes = Vec::new();
        let mut cards: BTreeMap<i64, usize> = BTreeMap::new();
        for info in infos.as_array().into_iter().flatten() {
            let Some(id) = info["noteId"].as_i64() else { continue };
            let mut fields: Vec<(i64, String, String)> = info["fields"]
                .as_object()
                .map(|fields| {
                    fields.iter().take(256).map(|(name, field)| {
                        (field["order"].as_i64().unwrap_or(0), name.clone(), field["value"].as_str().unwrap_or_default().chars().take(262_144).collect())
                    }).collect()
                })
                .unwrap_or_default();
            fields.sort();
            for card in info["cards"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
                cards.insert(card, notes.len());
            }
            notes.push(AnkiNote {
                id,
                guid: String::new(),
                note_type: info["modelName"].as_str().unwrap_or_default().chars().take(128).collect(),
                fields: fields.into_iter().map(|(_, name, value)| (name, value)).collect(),
                tags: info["tags"].as_array().map(|t| t.iter().take(64).filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
                modified: info["mod"].as_i64().unwrap_or(0),
                reviews: Vec::new(),
            });
        }
        if cards.is_empty() {
            return Ok(notes);
        }
        let reviews = self.call("getReviewsOfCards", json!({ "cards": cards.keys().map(i64::to_string).collect::<Vec<_>>() }))?;
        // Without this answer nobody knows what the fronts showed.
        let infos = self.call("cardsInfo", json!({ "cards": cards.keys().collect::<Vec<_>>() })).unwrap_or_default();
        let fronts: BTreeMap<i64, _> = infos
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|card| Some((card["cardId"].as_i64()?, anki_front::shown(card["question"].as_str()?))))
            .collect();
        for (card, entries) in reviews.as_object().into_iter().flatten() {
            let Ok(card) = card.parse::<i64>() else { continue };
            let Some(&note) = cards.get(&card) else { continue };
            for entry in entries.as_array().into_iter().flatten().take(100_000) {
                let (Some(id), Some(ease @ 1..=4)) = (entry["id"].as_i64(), entry["ease"].as_i64()) else { continue };
                notes[note].reviews.push((id, ImportedReview {
                    answered_at_ms: id,
                    rating: ease as u8,
                    interval_days: entry["ivl"].as_i64().unwrap_or(0).max(0),
                    duration_ms: entry["time"].as_i64().unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32,
                    card: Some(card),
                    front: fronts.get(&card).cloned(),
                }));
            }
        }
        Ok(notes)
    }

    pub fn media(&self, name: &str) -> Result<Option<Vec<u8>>, PeerError> {
        let Some(data) = self.call("retrieveMediaFile", json!({ "filename": name }))?.as_str().map(str::to_owned) else {
            return Ok(None);
        };
        if data.len() > MEDIA_BYTES / 3 * 4 + 4 {
            return Ok(None);
        }
        Ok(base64::engine::general_purpose::STANDARD.decode(data).ok())
    }

    pub fn add(&self, settings: &AnkiSettings, fields: BTreeMap<String, String>) -> Result<i64, PeerError> {
        self.call("addNote", json!({ "note": {
            "deckName": settings.deck, "modelName": settings.note_type, "fields": fields, "tags": ["mlearn"],
            "options": { "allowDuplicate": false, "duplicateScope": "deck" },
        }}))?
        .as_i64()
        .ok_or(PeerError::Rejected)
    }
}
