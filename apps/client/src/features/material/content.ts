import type { AnalyzedToken, Cue, MaterialContent, SourceAnchor, SourceRecord } from '@mlearn/contracts';

export function emptyMaterial(packageId: string): MaterialContent {
  return { packageId, targetId: null, packageRevision: null, sense: null, phrase: '', reading: '', meaning: '',
    context: '', notes: '', examples: [], source: null, attachments: [] };
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The cue as the learner reads it: tokens with a display form (authored reading
 * notation removed) replace their exact source bytes; everything else is kept. */
export function displayedText(text: string, tokens: readonly Pick<AnalyzedToken, 'start' | 'end' | 'displayText'>[]): string {
  const bytes = encoder.encode(text);
  let cursor = 0;
  let shown = '';
  for (const token of tokens) {
    if (token.displayText == null || token.start < cursor) continue;
    shown += decoder.decode(bytes.subarray(cursor, token.start)) + token.displayText;
    cursor = token.end;
  }
  return shown + decoder.decode(bytes.subarray(cursor));
}

/** The offsets are package-produced UTF-8 byte coordinates in the untouched cue. */
export function cueAnchor(source: SourceRecord, cue: Cue, token: Pick<AnalyzedToken, 'start' | 'end'>, positionMs: number): SourceAnchor {
  return { sourceId: source.id, contentRevision: source.mediaRevision, packageId: source.packageId,
    packageVersion: source.packageVersion, text: cue.text,
    locator: { kind: 'video', subtitleRevision: source.subtitleRevision, cueIndex: cue.index,
      selectionStart: token.start, selectionEnd: token.end, positionMs: Math.round(positionMs),
      subtitleOffsetMs: source.subtitleOffsetMs, playbackRate: source.playbackRate } };
}
