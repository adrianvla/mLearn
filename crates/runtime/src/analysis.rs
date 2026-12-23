use crate::{
    Runtime,
    execution::{Cancellation, Failure},
};
use mlearn_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Instant,
};
mod passage;
#[cfg(test)]
pub(crate) mod passage_tests;

pub(super) enum AnalysisSource {
    Conversation {
        conversation: Conversation,
        package_version: String,
        messages: Vec<ConversationMessage>,
        original: Option<SourceAnchor>,
    },
    Ocr {
        source: DocumentRecord,
        page: Box<OcrPage>,
        regions: Vec<OcrRegion>,
        admitted_revision: Option<u32>,
    },
    Video {
        source: SourceRecord,
        cues: Vec<Cue>,
    },
    Document {
        source: DocumentRecord,
        block: Option<DocumentBlock>,
        offset: u32,
        edges: PassageEdges,
    },
}
/// Verified passage ends of one block, ascending and complete from its start. A walk shares
/// them with Runtime, so what it verified survives cancellation; forgetting a block only
/// detaches them, so a walk still running cannot bring them back.
pub(super) type PassageEdges = Arc<Mutex<Vec<u32>>>;
pub(super) struct AnalysisInput {
    pub source: AnalysisSource,
    pub cache_key: String,
    pub cached: Option<Vec<Vec<AnalyzedToken>>>,
}
/// Knowledge targets in one store read (the store's own bound).
const KNOWLEDGE_BATCH: usize = 256;
/// Blocks whose passage edges are remembered.
const EDGE_BLOCKS: usize = 32;

impl AnalysisInput {
    pub fn package_id(&self) -> &str {
        match &self.source {
            AnalysisSource::Conversation {
                conversation,
                original,
                ..
            } => original
                .as_ref()
                .map_or(conversation.package_id.as_str(), |source| {
                    source.package_id.as_str()
                }),
            AnalysisSource::Video { source, .. } => &source.package_id,
            AnalysisSource::Document { source, .. } => &source.package_id,
            AnalysisSource::Ocr { source, .. } => &source.package_id,
        }
    }
    pub fn texts(&self) -> Vec<&str> {
        match &self.source {
            AnalysisSource::Conversation { messages, .. } => messages
                .iter()
                .map(|message| message.text.as_str())
                .collect(),
            AnalysisSource::Video { cues, .. } => {
                cues.iter().map(|cue| cue.text.as_str()).collect()
            }
            AnalysisSource::Document { block, .. } => {
                block.iter().map(|block| block.text.as_str()).collect()
            }
            AnalysisSource::Ocr { regions, .. } => {
                regions.iter().map(|region| region.text.as_str()).collect()
            }
        }
    }
}
impl Runtime {
    pub(super) fn prepare_ocr_analysis(
        &self,
        source_id: &str,
        resource_id: &str,
        revision: u32,
        ids: &[String],
    ) -> Result<AnalysisInput, Failure> {
        if ids.is_empty()
            || ids.len() > 16
            || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
        {
            return Err(Failure::Operation(
                "OCR analysis requires 1–16 distinct visible regions".into(),
            ));
        }
        let source = self.document_record(source_id)?;
        let page = self.required_ocr_page(source_id, resource_id, revision)?;
        let admitted_revision = self
            .current_ocr_page(source_id, resource_id)?
            .as_ref()
            .map(|page| page.ocr_revision);
        let regions = ids
            .iter()
            .map(|id| {
                page.regions
                    .iter()
                    .find(|region| &region.id == id)
                    .cloned()
                    .ok_or_else(|| Failure::Operation("OCR analysis region is unavailable".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if regions
            .iter()
            .map(|region| region.text.len())
            .sum::<usize>()
            > 4096
        {
            return Err(Failure::Operation(
                "OCR analysis range exceeds 4 KiB; select fewer regions".into(),
            ));
        }
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{:?}",
            source.id,
            source.content_revision,
            resource_id,
            revision,
            source.package_id,
            source.package_version,
            ids
        );
        self.analysis_input(
            AnalysisSource::Ocr {
                source,
                page: Box::new(page),
                regions,
                admitted_revision,
            },
            key,
        )
    }
    pub(super) fn prepare_analysis(
        &self,
        id: &str,
        position: u32,
    ) -> Result<AnalysisInput, Failure> {
        let source = self.source_record(id)?;
        let window = self.window(source.clone(), position)?;
        self.video_analysis(source, window.cues)
    }
    pub(super) fn prepare_transcript_analysis(
        &self,
        id: &str,
        after: Option<u32>,
        query: &str,
    ) -> Result<AnalysisInput, Failure> {
        if query.len() > 128 {
            return Err(Failure::Operation(
                "Transcript search exceeds 128 bytes".into(),
            ));
        }
        let source = self.source_record(id)?;
        let (cues, _) = self
            .store
            .transcript_page(id, after, query)
            .map_err(|error| Failure::Operation(error.to_string()))?;
        self.video_analysis(source, cues)
    }
    fn video_analysis(
        &self,
        source: SourceRecord,
        cues: Vec<Cue>,
    ) -> Result<AnalysisInput, Failure> {
        let revision = source.subtitle_revision.as_ref().ok_or_else(|| {
            Failure::Operation("Select an external SRT subtitle file first".into())
        })?;
        let key = format!(
            "{}|{}|{}|{}|{:?}",
            source.id,
            revision,
            source.package_id,
            source.package_version,
            cues.iter().map(|cue| cue.index).collect::<Vec<_>>()
        );
        self.analysis_input(AnalysisSource::Video { source, cues }, key)
    }
    pub(super) fn prepare_document_analysis(
        &mut self,
        id: &str,
        position: Option<&DocumentPosition>,
    ) -> Result<AnalysisInput, Failure> {
        let window = self
            .store
            .document_window(id, position)
            .map_err(|error| Failure::Operation(error.to_string()))?;
        let position = position.or(window.source.position.as_ref());
        let block = window
            .blocks
            .into_iter()
            // Admission follows the visible source passage. A prefetched block
            // in another language must not reject this passage's valid analysis.
            .find(|block| block.image.is_none() && !block.text.is_empty());
        let offset = match (position, &block) {
            (Some(point), Some(block))
                if point.resource == block.resource && point.block_id == block.id =>
            {
                point.offset.min(
                    u32::try_from(block.text.len() - 1)
                        .map_err(|error| Failure::Operation(error.to_string()))?,
                )
            }
            _ => 0,
        };
        let source = window.source;
        let key = format!(
            "{}|{}|{}|{}|{}|{:?}",
            source.id,
            source.content_revision,
            source.parser_revision,
            source.package_id,
            source.package_version,
            block.as_ref().map(|block| (&block.resource, &block.id))
        );
        let mut input = self.analysis_input(
            AnalysisSource::Document {
                source,
                block,
                offset,
                edges: PassageEdges::default(),
            },
            key,
        )?;
        if let AnalysisSource::Document {
            block: Some(_),
            edges,
            ..
        } = &mut input.source
        {
            *edges = self.block_edges(&input.cache_key);
        }
        Ok(input)
    }
    /// The remembered edges of one block, now the most recent. The oldest block makes room.
    fn block_edges(&mut self, key: &str) -> PassageEdges {
        let known = self
            .passage_edges
            .iter()
            .position(|(known, _)| known == key);
        let entry = known
            .and_then(|index| self.passage_edges.remove(index))
            .unwrap_or_else(|| (key.to_owned(), PassageEdges::default()));
        if self.passage_edges.len() >= EDGE_BLOCKS {
            self.passage_edges.pop_front();
        }
        let edges = Arc::clone(&entry.1);
        self.passage_edges.push_back(entry);
        edges
    }
    /// Forgets the analyses of one source: its tokens and its passage edges.
    pub(super) fn forget_analyses(&mut self, source_id: &str) {
        self.analysis_cache
            .retain(|(key, _)| !key.starts_with(source_id));
        self.passage_edges
            .retain(|(key, _)| !key.starts_with(source_id));
    }
    pub(super) fn clear_analyses(&mut self) {
        self.analysis_cache.clear();
        self.passage_edges.clear();
    }
    pub(super) fn analysis_input(
        &self,
        source: AnalysisSource,
        cache_key: String,
    ) -> Result<AnalysisInput, Failure> {
        let (package_id, version) = match &source {
            AnalysisSource::Conversation {
                conversation,
                package_version,
                original,
                ..
            } => (
                original
                    .as_ref()
                    .map_or(&conversation.package_id, |source| &source.package_id),
                package_version,
            ),
            AnalysisSource::Video { source, .. } => (&source.package_id, &source.package_version),
            AnalysisSource::Document { source, .. } => {
                (&source.package_id, &source.package_version)
            }
            AnalysisSource::Ocr { source, .. } => (&source.package_id, &source.package_version),
        };
        let installed = self.installed.get(package_id).ok_or_else(|| {
            Failure::Operation("Language package unavailable; install it and retry".into())
        })?;
        if &installed.manifest.version != version {
            return Err(Failure::Operation("Saved source requires its original package version; reselect the source language explicitly".into()));
        }
        // Package version is not artifact identity. Include the authenticated
        // manifest revision, separately from immutable source/OCR evidence.
        let cache_key = format!("{cache_key}|{}", installed.revision()?);
        let cached = self
            .analysis_cache
            .iter()
            .filter(|(key, _)| key == &cache_key)
            .find(|(_, batches)| {
                // Document tokens are cached in block coordinates, one passage per entry.
                if let AnalysisSource::Document { offset, .. } = &source
                    && let [tokens] = batches.as_slice()
                    && let (Some(first), Some(last)) = (tokens.first(), tokens.last())
                {
                    return first.start <= *offset && *offset < last.end;
                }
                true
            })
            .map(|(_, tokens)| tokens.clone());
        let input = AnalysisInput {
            source,
            cache_key,
            cached,
        };
        if std::env::var_os("MLEARN_PLUGIN_METRICS").is_some() {
            eprintln!(
                "runtime-analysis owner=analysis phase=prepare cache_hit={} cue_count={}",
                input.cached.is_some(),
                input.texts().len()
            );
        }
        Ok(input)
    }
    pub(super) fn validate_analysis_source(&self, input: &AnalysisInput) -> Result<(), Failure> {
        let valid = match &input.source {
            AnalysisSource::Conversation {
                conversation,
                messages,
                original,
                ..
            } => {
                if let Some(original) = original {
                    let (_, frozen) = self.validate_message_anchor(original, false)?;
                    if messages.len() != 1
                        || messages[0].content_revision != frozen.content_revision
                    {
                        return Err(Failure::Cancelled);
                    }
                    return Ok(());
                }
                let current = self
                    .store
                    .read_conversation(&conversation.id)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                if current.discarded || current.package_id != conversation.package_id {
                    false
                } else {
                    let mut unchanged = true;
                    for message in messages {
                        let current = self
                            .store
                            .read_conversation_message(&message.id)
                            .map_err(|error| Failure::Operation(error.to_string()))?;
                        unchanged &= current.revision == message.revision
                            && current.content_revision == message.content_revision
                            && current.status == ConversationContentStatus::Complete;
                    }
                    unchanged
                }
            }
            AnalysisSource::Video { source, .. } => {
                let current = self.source_record(&source.id)?;
                current.media_revision == source.media_revision
                    && current.subtitle_revision == source.subtitle_revision
                    && current.package_id == source.package_id
                    && current.package_version == source.package_version
                    && current.subtitle_offset_ms == source.subtitle_offset_ms
            }
            AnalysisSource::Document { source, .. } => self
                .store
                .document(&source.id)
                .map_err(|error| Failure::Operation(error.to_string()))?
                .is_some_and(|current| {
                    current.content_revision == source.content_revision
                        && current.parser_revision == source.parser_revision
                        && current.package_id == source.package_id
                        && current.package_version == source.package_version
                }),
            AnalysisSource::Ocr {
                source,
                page,
                admitted_revision,
                ..
            } => {
                let current = self.document_record(&source.id)?;
                current.content_revision == source.content_revision
                    && current.package_id == source.package_id
                    && current.package_version == source.package_version
                    && self
                        .current_ocr_page(&source.id, &page.resource_id)?
                        .as_ref()
                        .map(|value| value.ocr_revision)
                        == *admitted_revision
            }
        };
        if valid {
            Ok(())
        } else {
            Err(Failure::Cancelled)
        }
    }
    pub(super) fn complete_analysis(
        &mut self,
        input: &AnalysisInput,
        output: (&Option<Vec<Vec<AnalyzedToken>>>, &LanguageDescription),
        cancellation: &Cancellation,
    ) -> Result<Response, Failure> {
        let (tokens, description) = output;
        let analyses = match (&input.cached, tokens) {
            (Some(cached), None) => cached.clone(),
            (None, Some(tokens)) => tokens.clone(),
            _ => {
                return Err(Failure::Operation(
                    "Analysis result does not match prepared input".into(),
                ));
            }
        };
        let targets = analyses
            .iter()
            .flatten()
            .flat_map(|token| &token.targets)
            .collect::<BTreeSet<_>>();
        let keys = targets
            .into_iter()
            .map(|target| KnowledgeKey {
                package_id: input.package_id().into(),
                target_id: target.clone(),
                capability: description.annotation_capability.clone(),
            })
            .collect::<Vec<_>>();
        let started = std::env::var_os("MLEARN_PLUGIN_METRICS")
            .is_some()
            .then(Instant::now);
        // A window may offer more alternatives than one store read admits: read them in
        // bounded batches rather than failing the whole window.
        let knowledge = keys
            .chunks(KNOWLEDGE_BATCH)
            .map(|batch| self.store.knowledge(batch))
            .collect::<Result<Vec<_>, _>>()
            .map(|batches| batches.into_iter().flatten().collect::<Vec<_>>());
        if let Some(started) = started {
            eprintln!(
                "runtime-analysis owner=analysis phase=knowledge elapsed_us={} key_count={} cache_hit={} cue_count={} success={}",
                started.elapsed().as_micros(),
                keys.len(),
                input.cached.is_some(),
                input.texts().len(),
                knowledge.is_ok()
            );
        }
        let knowledge = knowledge.map_err(|error| Failure::Operation(error.to_string()))?;
        let status_of = knowledge
            .iter()
            .filter(|projection| projection.key.capability == description.annotation_capability)
            .map(|projection| {
                (
                    projection.key.target_id.as_str(),
                    projection.status.as_str(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let statuses = analyses
            .iter()
            .map(|tokens| {
                tokens
                    .iter()
                    .map(|token| {
                        let states = token
                            .targets
                            .iter()
                            .map(|id| status_of.get(id.as_str()).copied().unwrap_or("untracked"))
                            .collect::<BTreeSet<_>>();
                        match states.len() {
                            0 => "unresolved".to_owned(),
                            1 => states.first().copied().unwrap_or("unresolved").to_owned(),
                            _ => "mixed".to_owned(),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        cancellation.check()?;
        if input.cached.is_none() {
            if self.analysis_cache.len() >= 8 {
                self.analysis_cache.pop_front();
            }
            self.analysis_cache
                .push_back((input.cache_key.clone(), analyses.clone()));
        }
        let package_revision = self
            .installed
            .get(input.package_id())
            .ok_or(Failure::Cancelled)?
            .revision()?;
        match &input.source {
            AnalysisSource::Conversation {
                conversation,
                package_version,
                messages,
                ..
            } => {
                let mut annotations = Vec::new();
                let messages = messages
                    .iter()
                    .zip(analyses)
                    .zip(statuses)
                    .map(|((message, tokens), statuses)| {
                        annotations.extend(tokens.iter().zip(statuses).map(|(token, status)| {
                            MessageOccurrenceKnowledge {
                                message_id: message.id.clone(),
                                token_start: token.start,
                                status,
                            }
                        }));
                        MessageAnalysis {
                            message_id: message.id.clone(),
                            message_revision: message.revision,
                            content_revision: message.content_revision.clone(),
                            text: message.text.clone(),
                            tokens,
                        }
                    })
                    .collect();
                Ok(Response::Conversation {
                    result: ConversationResult::Analysis {
                        batch: ConversationAnalysisBatch {
                            conversation_id: conversation.id.clone(),
                            package_id: input.package_id().into(),
                            package_version: package_version.clone(),
                            package_revision,
                            messages,
                            knowledge,
                            annotations,
                        },
                    },
                })
            }
            AnalysisSource::Ocr {
                source,
                page,
                regions,
                ..
            } => {
                let mut annotations = Vec::new();
                let regions = regions
                    .iter()
                    .zip(analyses)
                    .zip(statuses)
                    .map(|((region, tokens), statuses)| {
                        annotations.extend(tokens.iter().zip(statuses).map(|(token, status)| {
                            OcrOccurrenceKnowledge {
                                region_id: region.id.clone(),
                                token_start: token.start,
                                status,
                            }
                        }));
                        OcrAnalyzedRegion {
                            region_id: region.id.clone(),
                            text: region.text.clone(),
                            tokens,
                        }
                    })
                    .collect();
                Ok(Response::OcrAnalysis {
                    batch: OcrAnalysisBatch {
                        source_id: source.id.clone(),
                        content_revision: source.content_revision.clone(),
                        resource_id: page.resource_id.clone(),
                        ocr_revision: page.ocr_revision,
                        package_id: source.package_id.clone(),
                        package_version: source.package_version.clone(),
                        package_revision,
                        regions,
                        knowledge,
                        annotations,
                    },
                })
            }
            AnalysisSource::Video { source, cues } => {
                let annotations = cues
                    .iter()
                    .zip(&analyses)
                    .zip(&statuses)
                    .flat_map(|((cue, tokens), statuses)| {
                        tokens
                            .iter()
                            .zip(statuses)
                            .map(|(token, status)| OccurrenceKnowledge {
                                cue_index: cue.index,
                                token_start: token.start,
                                status: status.clone(),
                            })
                    })
                    .collect();
                Ok(Response::Analysis {
                    batch: AnalysisBatch {
                        source_id: source.id.clone(),
                        subtitle_revision: source
                            .subtitle_revision
                            .clone()
                            .ok_or(Failure::Cancelled)?,
                        package_id: source.package_id.clone(),
                        package_version: source.package_version.clone(),
                        package_revision,
                        cues: cues
                            .iter()
                            .zip(analyses)
                            .map(|(cue, tokens)| CueAnalysis {
                                cue: cue.clone(),
                                tokens,
                            })
                            .collect(),
                        knowledge,
                        annotations,
                    },
                })
            }
            AnalysisSource::Document { source, block, .. } => {
                let mut blocks = Vec::new();
                let mut annotations = Vec::new();
                for ((block, tokens), statuses) in block.iter().zip(analyses).zip(statuses) {
                    let start = tokens[0].start;
                    let text = tokens.iter().map(|token| token.text.as_str()).collect();
                    for (token, status) in tokens.iter().zip(statuses) {
                        annotations.push(DocumentOccurrenceKnowledge {
                            resource: block.resource.clone(),
                            block_id: block.id.clone(),
                            token_start: token.start,
                            status,
                        });
                    }
                    blocks.push(DocumentAnalyzedBlock {
                        resource: block.resource.clone(),
                        block_id: block.id.clone(),
                        start,
                        text,
                        tokens,
                    });
                }
                Ok(Response::DocumentAnalysis {
                    batch: DocumentAnalysisBatch {
                        source_id: source.id.clone(),
                        content_revision: source.content_revision.clone(),
                        parser_revision: source.parser_revision.clone(),
                        package_id: source.package_id.clone(),
                        package_version: source.package_version.clone(),
                        package_revision,
                        blocks,
                        knowledge,
                        annotations,
                    },
                })
            }
        }
    }
}

fn validate(texts: &[&str], batches: &[Vec<AnalyzedToken>], package: &str) -> Result<(), Failure> {
    if serde_json::to_vec(batches)
        .map_err(|error| Failure::Operation(error.to_string()))?
        .len()
        > 262144
    {
        return Err(Failure::Operation("Analysis batch exceeds 256 KiB".into()));
    }
    if batches.len() != texts.len() {
        return Err(Failure::Operation(
            "Package returned the wrong analysis batch length".into(),
        ));
    }
    let mut presentation_bytes = 0;
    for (text, tokens) in texts.iter().zip(batches) {
        let mut cursor = 0;
        for token in tokens {
            presentation_bytes +=
                crate::linguistic::validate(&token.presentation, &token.text, package)?;
            if presentation_bytes > 131072 {
                return Err(Failure::Operation(
                    "Analysis linguistic presentation exceeds 128 KiB".into(),
                ));
            }
            let start = usize::try_from(token.start)
                .map_err(|error| Failure::Operation(error.to_string()))?;
            let end = usize::try_from(token.end)
                .map_err(|error| Failure::Operation(error.to_string()))?;
            if start != cursor
                || end <= start
                || text.get(cursor..end) != Some(token.text.as_str())
                || token.targets.len() > 128
                || token
                    .targets
                    .iter()
                    .any(|id| id.is_empty() || id.len() > 512)
            {
                return Err(Failure::Operation(
                    "Package returned invalid UTF-8 source spans or targets".into(),
                ));
            }
            cursor = end;
        }
        if cursor != text.len() || tokens.len() > 512 {
            return Err(Failure::Operation(
                "Package analysis did not cover the untouched source text".into(),
            ));
        }
    }
    Ok(())
}
