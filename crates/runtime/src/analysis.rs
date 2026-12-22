use crate::{
    execution::{Cancellation, Failure},
    Runtime,
};
use mlearn_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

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
        slices: Vec<DocumentSlice>,
    },
}
pub(super) struct DocumentSlice {
    pub block: DocumentBlock,
    pub start: usize,
    pub end: usize,
}
pub(super) struct AnalysisInput {
    pub source: AnalysisSource,
    pub cache_key: String,
    pub cached: Option<Vec<Vec<AnalyzedToken>>>,
}
/// Source bytes in one analysed document passage. A passage of ordinary prose stays
/// within one Knowledge batch even for analyzers that offer several alternatives per
/// word (about 0.5 distinct targets per source byte measured on English prose).
const PASSAGE_BYTES: usize = 256;
/// Source bytes in one guest call. Every call has its own fuel allowance; the costliest
/// bundled analyzer measured up to about 0.35M fuel per source byte against 64M.
const SPAN_BYTES: usize = 96;
/// Knowledge targets in one store read (the store's own bound).
const KNOWLEDGE_BATCH: usize = 256;

/// Guest spans of one passage. A span ends after a space or punctuation where the text
/// offers one, so splitting rarely cuts a word the analyzer would read whole.
fn spans(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut from = start;
    while end - from > SPAN_BYTES {
        let mut limit = from + SPAN_BYTES;
        while !text.is_char_boundary(limit) {
            limit -= 1;
        }
        let cut = text[from..limit]
            .char_indices()
            .filter(|(_, c)| c.is_whitespace() || !(c.is_alphanumeric() || c.is_control()))
            .map(|(index, c)| from + index + c.len_utf8())
            .last()
            .unwrap_or(limit);
        spans.push((from, cut));
        from = cut;
    }
    spans.push((from, end));
    spans
}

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
            AnalysisSource::Document { slices, .. } => slices
                .iter()
                .map(|slice| &slice.block.text[slice.start..slice.end])
                .collect(),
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
        &self,
        id: &str,
        position: Option<&DocumentPosition>,
    ) -> Result<AnalysisInput, Failure> {
        let window = self
            .store
            .document_window(id, position)
            .map_err(|error| Failure::Operation(error.to_string()))?;
        let position = position.or(window.source.position.as_ref()).cloned();
        let mut slices = Vec::new();
        for block in window
            .blocks
            .into_iter()
            .filter(|block| block.image.is_none() && !block.text.is_empty())
            // Admission follows the visible source passage. A prefetched block
            // in another language must not reject this passage's valid analysis.
            .take(1)
        {
            let offset = position
                .as_ref()
                .filter(|value| value.resource == block.resource && value.block_id == block.id)
                .map_or(0, |value| value.offset as usize)
                .min(block.text.len() - 1);
            // A viewport moves among stable source chunks, not one fresh analysis per pixel.
            let boundary = |nominal: usize| {
                let mut byte = nominal.min(block.text.len());
                while !block.text.is_char_boundary(byte) {
                    byte -= 1;
                }
                byte
            };
            let nominal = offset / PASSAGE_BYTES * PASSAGE_BYTES;
            let mut start = boundary(nominal);
            let mut end = boundary(nominal + PASSAGE_BYTES);
            // A scalar crossing the nominal boundary belongs wholly to the next chunk.
            if offset >= end {
                start = end;
                end = boundary(nominal + 2 * PASSAGE_BYTES);
            }
            for (start, end) in spans(&block.text, start, end) {
                slices.push(DocumentSlice {
                    block: block.clone(),
                    start,
                    end,
                });
            }
        }
        let source = window.source;
        let key = format!(
            "{}|{}|{}|{}|{}|{:?}",
            source.id,
            source.content_revision,
            source.parser_revision,
            source.package_id,
            source.package_version,
            slices
                .iter()
                .map(|slice| (
                    &slice.block.resource,
                    &slice.block.id,
                    slice.start,
                    slice.end
                ))
                .collect::<Vec<_>>()
        );
        self.analysis_input(AnalysisSource::Document { source, slices }, key)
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
            .find(|(key, _)| key == &cache_key)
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
            (None, Some(tokens)) => validate(&input.texts(), tokens, input.package_id())?,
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
            AnalysisSource::Document { source, slices } => {
                let mut blocks = Vec::new();
                let mut annotations = Vec::new();
                for ((slice, mut tokens), statuses) in slices.iter().zip(analyses).zip(statuses) {
                    let start = u32::try_from(slice.start)
                        .map_err(|error| Failure::Operation(error.to_string()))?;
                    for (token, status) in tokens.iter_mut().zip(statuses) {
                        token.start += start;
                        token.end += start;
                        annotations.push(DocumentOccurrenceKnowledge {
                            resource: slice.block.resource.clone(),
                            block_id: slice.block.id.clone(),
                            token_start: token.start,
                            status,
                        });
                    }
                    blocks.push(DocumentAnalyzedBlock {
                        resource: slice.block.resource.clone(),
                        block_id: slice.block.id.clone(),
                        start,
                        text: slice.block.text[slice.start..slice.end].into(),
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

fn validate(
    texts: &[&str],
    batches: &[Vec<AnalyzedToken>],
    package: &str,
) -> Result<Vec<Vec<AnalyzedToken>>, Failure> {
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
    Ok(batches.to_vec())
}
