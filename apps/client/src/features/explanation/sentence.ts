import { useEffect, useState } from 'react';
import type { AnalyzedToken, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { contextParts } from './answer';

type Status = { readonly tokenStart: number; readonly status: string };
export interface Sentence { readonly tokens: AnalyzedToken[]; readonly annotations: Status[] }

/** The words of the source's own analysis, with offsets in its original text; null where it has none. */
async function analyzed(client: RuntimeClient, { sourceId, locator, ...source }: SourceAnchor): Promise<Sentence | null> {
  switch (locator.kind) {
    case 'message': {
      const batch = await client.analyzeConversationSource({ sourceId, locator, ...source });
      return { tokens: batch.messages[0].tokens, annotations: batch.annotations };
    }
    case 'image': {
      const page = await client.readOcr(sourceId, locator.resourceId, locator.ocrRevision);
      const batch = page && await client.analyzeOcr(page, [locator.regionId]);
      return batch && { tokens: batch.regions[0].tokens, annotations: batch.annotations };
    }
    case 'document': {
      const { parserRevision, resource, blockId, contextStart } = locator;
      const batch = await client.analyzeDocument(sourceId, { parserRevision, resource, blockId, offset: contextStart });
      const own = (item: { resource: string; blockId: string }) => item.resource === resource && item.blockId === blockId;
      return { tokens: batch.blocks.filter(own).flatMap(block => block.tokens), annotations: batch.annotations.filter(own) };
    }
    case 'video': {
      const batch = await client.analyzeSource(sourceId, locator.positionMs);
      const cue = batch.subtitleRevision === locator.subtitleRevision
        ? batch.cues.find(item => item.cue.index === locator.cueIndex) : undefined;
      return cue ? { tokens: cue.tokens, annotations: batch.annotations.filter(item => item.cueIndex === locator.cueIndex) } : null;
    }
  }
}

/** The words that make up exactly the source's text, counted from its start. */
function within(source: SourceAnchor, sentence: Sentence): Sentence | null {
  const start = source.locator.kind === 'video' ? 0 : source.locator.contextStart;
  const end = start + new TextEncoder().encode(source.text).length;
  const tokens = sentence.tokens.filter(token => token.start >= start && token.end <= end)
    .map(token => ({ ...token, start: token.start - start, end: token.end - start }));
  if (tokens.map(token => token.text).join('') !== source.text) return null;
  return { tokens, annotations: sentence.annotations.map(item => ({ tokenStart: item.tokenStart - start, status: item.status })) };
}

/** The source text around its selection, without marks. */
function plain(source: SourceAnchor): Sentence {
  const { selectionStart, selectionEnd } = source.locator;
  const { before, selected, after } = contextParts(source.text, selectionStart, selectionEnd);
  return { annotations: [], tokens: [[before, 0, selectionStart], [selected, selectionStart, selectionEnd], [after, selectionEnd, Infinity]]
    .flatMap(([text, start, end]) => text ? [{ text: String(text), start: Number(start), end: Number(end), content: { kind: 'text' as const } }] : []) };
}

/** The explained sentence as its source shows it. Marks and colours are a layer over readable text, so a sentence whose
 * analysis cannot be read stays plain; the source itself reports that failure. */
export function useSentence(client: RuntimeClient, source: SourceAnchor): Sentence {
  const identity = JSON.stringify(source);
  const [read, setRead] = useState<{ readonly identity: string; readonly sentence: Sentence } | null>(null);
  useEffect(() => {
    let live = true;
    analyzed(client, source).then(value => {
      const sentence = value && within(source, value);
      if (live && sentence) setRead({ identity, sentence });
    }, () => undefined);
    return () => { live = false; };
  }, [client, identity]);
  return read?.identity === identity ? read.sentence : plain(source);
}
