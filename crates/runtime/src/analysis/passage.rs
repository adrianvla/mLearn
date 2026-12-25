use super::{AnalysisInput, AnalysisSource, PassageEdges, validate};
use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::AnalyzedToken;

// Keep calls below the measured 64M fuel budget (~0.35M/byte). Growing
// the probe for long words can also exceed the host's resource key limit.
const SPAN: u32 = 96;
const PROBE: usize = 128;
const PASSAGE: usize = 256;

fn boundary(text: &str, limit: usize) -> usize {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// The last verified edge at or before the offset, or the block start.
fn edge_before(edges: &PassageEdges, offset: u32) -> Result<u32, Failure> {
    let edges = edges
        .lock()
        .map_err(|_| Failure::Operation("Passage edges lock poisoned".into()))?;
    let count = edges.partition_point(|edge| *edge <= offset);
    Ok(edges[..count].last().copied().unwrap_or(0))
}
fn remember_edge(edges: &PassageEdges, edge: u32) -> Result<(), Failure> {
    let mut edges = edges
        .lock()
        .map_err(|_| Failure::Operation("Passage edges lock poisoned".into()))?;
    if edges.last().is_none_or(|last| *last < edge) {
        edges.push(edge);
    }
    Ok(())
}

impl AnalysisInput {
    pub(crate) fn analyze(
        &self,
        work: &LanguageWork,
    ) -> Result<Option<Vec<Vec<AnalyzedToken>>>, Failure> {
        if self.cached.is_some() {
            return Ok(None);
        }
        if let AnalysisSource::Document {
            block: Some(block),
            offset,
            edges,
            ..
        } = &self.source
        {
            // A cold jump follows the same boundaries as sequential reading. Never
            // initialize the tokenizer at an arbitrary byte in the middle of a word.
            let mut start = edge_before(edges, *offset)?;
            loop {
                let from = usize::try_from(start).map_err(|e| Failure::Operation(e.to_string()))?;
                let mut tokens = work.passage(&block.text[from..])?;
                for token in &mut tokens {
                    // Both offsets are bounded by the validated 64 KiB source block.
                    token.start += start;
                    token.end += start;
                }
                start = tokens
                    .last()
                    .ok_or_else(|| {
                        Failure::Operation("Empty analysis for nonempty passage".into())
                    })?
                    .end;
                remember_edge(edges, start)?;
                if start > *offset {
                    let mut analyses = vec![tokens];
                    work.name_links(&mut analyses)?;
                    return Ok(Some(analyses));
                }
            }
        }
        let texts = self.texts();
        let mut analyses = texts
            .iter()
            .map(|text| work.analyze_span(text))
            .collect::<Result<Vec<_>, _>>()?;
        validate(&texts, &analyses, self.package_id())?;
        work.name_links(&mut analyses)?;
        Ok(Some(analyses))
    }
}

impl LanguageWork {
    fn passage(&self, remaining: &str) -> Result<Vec<AnalyzedToken>, Failure> {
        // Group from the last passage edge, never the requested offset. Keep
        // the full lookahead even when only a few bytes fit in this response.
        let mut passage = Vec::new();
        let mut bytes = 0;
        let limit = boundary(remaining, PASSAGE);
        'spans: while bytes < limit {
            let base = u32::try_from(bytes).map_err(|e| Failure::Operation(e.to_string()))?;
            for mut token in self.verified_span(&remaining[bytes..])? {
                let end = bytes + token.text.len();
                if end > PASSAGE && !passage.is_empty() {
                    break 'spans;
                }
                token.start += base;
                token.end += base;
                passage.push(token);
                bytes = end;
            }
        }
        validate(
            &[&remaining[..bytes]],
            std::slice::from_ref(&passage),
            &self.package.manifest.id,
        )?;
        Ok(passage)
    }

    fn verified_span(&self, remaining: &str) -> Result<Vec<AnalyzedToken>, Failure> {
        let mut from = 0;
        let mut covered = 0;
        loop {
            let end = boundary(remaining, from + PROBE);
            let probe = &remaining[from..end];
            let mut tokens = self.analyze_span(probe)?;
            validate(
                &[probe],
                std::slice::from_ref(&tokens),
                &self.package.manifest.id,
            )?;
            if from == 0 && end == remaining.len() {
                return Ok(tokens);
            }
            // The final token may be just the beginning of a longer word. Retain
            // only a prefix ending inside the probe, leaving lookahead for the
            // package even in scripts without spaces.
            if end < remaining.len() {
                tokens.pop();
            }
            if from == 0 && !tokens.is_empty() {
                let count = tokens.partition_point(|token| token.end <= SPAN);
                tokens.truncate(count.max(1));
                return Ok(tokens);
            }
            // One token filled a probe. Follow it with overlapping calls until
            // the package supplies an end. Neither fragment's words describe
            // the whole run, so keep the source intact and non-interactive.
            for token in tokens {
                let edge = from
                    + usize::try_from(token.end).map_err(|e| Failure::Operation(e.to_string()))?;
                if edge >= covered {
                    return Ok(vec![AnalyzedToken {
                        start: 0,
                        end: u32::try_from(edge).map_err(|e| Failure::Operation(e.to_string()))?,
                        text: remaining[..edge].into(),
                        candidates: Vec::new(),
                        display_text: None,
                        presentation: None,
                        nearby_meaning: None,
                        not_studied: false,
                    }]);
                }
            }
            covered = end;
            from = boundary(remaining, end - PROBE / 2);
        }
    }
}
