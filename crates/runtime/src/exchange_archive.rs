//! The versioned mLearn Material archive: `mlearn-exchange.json` plus `media/<file>` entries.
//! It keeps Material identities, full content, origins, imported history and imported word
//! knowledge for a round trip.
use crate::{
    exchange_source::{Issues, Source, StagedItem, StagedKnowledge, StagedMedia, io, rejected},
    execution::Failure,
};
use mlearn_core::{
    EXCHANGE_ITEMS, ExchangeFormat, ExchangeIssueReason, ImportedReview, MaterialContent, MaterialMediaKind,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(crate) const MANIFEST: &str = "mlearn-exchange.json";
pub(crate) const FORMAT: &str = "mlearn-exchange";
pub(crate) const VERSION: u32 = 1;
const MANIFEST_BYTES: u64 = 256 * 1024 * 1024;
const MEDIA_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveMedia {
    pub file: String,
    pub kind: MaterialMediaKind,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveOrigin {
    pub origin: String,
    pub format: ExchangeFormat,
    pub payload: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveReview {
    pub origin: String,
    pub id: String,
    pub review: ImportedReview,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveItem {
    pub id: String,
    pub content: MaterialContent,
    pub media: Vec<ArchiveMedia>,
    pub origins: Vec<ArchiveOrigin>,
    pub reviews: Vec<ArchiveReview>,
}

#[derive(Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    items: Vec<ArchiveItem>,
    #[serde(default)]
    knowledge: Vec<mlearn_storage::KnowledgeImport>,
}

pub(crate) fn is_archive(source: &mut Source) -> bool {
    source.contains(MANIFEST)
}

fn safe_file(file: &str) -> bool {
    !file.is_empty()
        && file.len() <= 160
        && file.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !file.starts_with('.')
}

pub(crate) fn read(
    source: &mut Source,
    staging: &Path,
    issues: &mut Issues,
) -> Result<(Vec<StagedItem>, Vec<StagedKnowledge>), Failure> {
    let manifest = source
        .text(MANIFEST, staging, MANIFEST_BYTES)?
        .ok_or_else(|| rejected("This file is not a supported export"))?;
    let manifest: Manifest = serde_json::from_str(&manifest).map_err(|_| rejected("The archive's contents can't be read"))?;
    if manifest.format != FORMAT {
        return Err(rejected("This file is not a supported export"));
    }
    if manifest.version != VERSION {
        return Err(rejected("This archive was made by a newer version of mLearn"));
    }
    if manifest.items.len() > EXCHANGE_ITEMS || manifest.knowledge.len() > EXCHANGE_ITEMS {
        return Err(rejected("The archive holds more items than one import accepts"));
    }
    let directory = staging.join("media");
    std::fs::create_dir_all(&directory).map_err(io)?;
    let mut items = Vec::new();
    for (index, item) in manifest.items.into_iter().enumerate() {
        if item.id.is_empty() || item.id.len() > 512 || item.content.phrase.trim().is_empty() || item.media.len() > 8 {
            issues.add(ExchangeIssueReason::Invalid, "item");
            continue;
        }
        if item.content.attachments.iter().any(|attachment| attachment.segment.is_some()) {
            issues.add(ExchangeIssueReason::Unmapped, "media source position");
        }
        let mut media = Vec::new();
        for (position, file) in item.media.into_iter().enumerate() {
            let path = directory.join(format!("{index}-{position}"));
            let present = safe_file(&file.file) && source.extract(&format!("media/{}", file.file), &path, MEDIA_BYTES)?;
            let name = file.name.chars().take(256).collect();
            match if present { StagedMedia::supported(path, file.kind, name)? } else { None } {
                Some(supported) => media.push(supported),
                None => issues.add(ExchangeIssueReason::MissingMedia, &file.name),
            }
        }
        let origin = format!("mlearn:material:{}", item.id);
        let linked: Vec<_> = item
            .origins
            .into_iter()
            .filter(|linked| linked.origin != origin && linked.origin.len() <= 256)
            .take(16)
            .map(|linked| (linked.origin, linked.format, linked.payload))
            .collect();
        let reviews = item
            .reviews
            .into_iter()
            .filter(|review| review.origin == origin || linked.iter().any(|(known, _, _)| *known == review.origin))
            .map(|review| (review.origin, review.id, review.review))
            .collect();
        let mut full = item.content;
        full.attachments.clear();
        items.push(StagedItem {
            origin,
            language: None,
            package_id: Some(full.package_id.clone()),
            material_id: Some(item.id),
            text: mlearn_storage::ExchangeText {
                phrase: full.phrase.clone(),
                reading: Some(full.reading.clone()),
                meaning: Some(full.meaning.clone()),
                context: Some(full.context.clone()),
                notes: Some(full.notes.clone()),
                examples: Some(full.examples.clone()),
            },
            full: Some(full),
            media,
            reviews,
            payload: serde_json::json!({}),
            linked,
            peer_modified: None,
        });
    }
    let knowledge = manifest
        .knowledge
        .into_iter()
        .map(|record| StagedKnowledge {
            origin: record.origin,
            format: record.format,
            language: None,
            package_id: Some(record.package_id),
            word: record.word,
            kind: record.kind,
            status: record.status,
            at_ms: record.at_ms,
            seen: record.seen,
            resolved: Some((record.language, record.capability, record.targets)),
            payload: record.payload,
        })
        .collect();
    Ok((items, knowledge))
}
