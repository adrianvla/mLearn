import type { ReviewCommand, SourceItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import type { CaptureCandidate } from './CaptureList';

/** Freeze finite practice membership through the existing native admission owner. */
export async function prepareSourcePractice(
  client: Pick<RuntimeClient, 'materialEligibility' | 'cuePosition' | 'sourcePractice' | 'prepareReviewStart'>,
  candidates: readonly CaptureCandidate[],
  signal: AbortSignal,
): Promise<ReviewCommand> {
  const words = candidates.flatMap(({ content }) => content.itemId
    ? [{ packageId: content.packageId, itemId: content.itemId }] : []);
  const eligibility = await client.materialEligibility(words);
  if (signal.aborted) throw new Error('Word Practice preparation stopped.');
  const selected: SourceItem[] = [];
  let packageId: string | null = null;
  let packageRevision: string | null = null;
  const positions = new Map<string, number>();
  for (const candidate of candidates) {
    const saved = eligibility.find(item => item.item.packageId === candidate.content.packageId
      && item.item.itemId === candidate.content.itemId)?.availability;
    let source = candidate.content.source;
    if (!saved || saved.state === 'excluded' || saved.state === 'existing' && saved.excluded
      || !source || !candidate.content.itemId) continue;
    if (!candidate.content.packageRevision)
      throw new Error('Refresh the selected source before starting Word Practice.');
    if (packageId !== null && (packageId !== candidate.content.packageId || packageRevision !== candidate.content.packageRevision))
      throw new Error('Word Practice requires one source language package revision.');
    packageId = candidate.content.packageId;
    packageRevision = candidate.content.packageRevision;
    if (selected.some(item => item.itemId === candidate.content.itemId)) continue;
    switch (source.locator.kind) {
      case 'image': {
        const { selectionStart, selectionEnd, contextStart } = source.locator;
        const text = new TextDecoder().decode(new TextEncoder().encode(source.text).subarray(selectionStart, selectionEnd));
        source = { ...source, text, locator: { ...source.locator,
          contextStart: contextStart + selectionStart, selectionStart: 0, selectionEnd: selectionEnd - selectionStart } };
        break;
      }
      case 'video': {
        const locator = source.locator;
        if (candidate.resolveCuePosition && locator.cueIndex !== null && locator.subtitleRevision !== null) {
          const key = JSON.stringify([source.sourceId, locator.subtitleRevision, locator.cueIndex]);
          let position = positions.get(key);
          if (position === undefined) {
            position = await client.cuePosition(source.sourceId, locator.subtitleRevision, locator.cueIndex);
            if (signal.aborted) throw new Error('Word Practice preparation stopped.');
            positions.set(key, position);
          }
          source = { ...source, locator: { ...locator, positionMs: position } };
        }
        break;
      }
      case 'document':
      case 'message':
        break;
    }
    selected.push({ itemId: candidate.content.itemId, source });
  }
  if (!selected.length || packageId === null || packageRevision === null)
    throw new Error('There are no words here for Word Practice.');
  const items = await client.sourcePractice(packageId, packageRevision, selected, signal);
  if (signal.aborted) throw new Error('Word Practice preparation stopped.');
  return client.prepareReviewStart({ kind: 'target_practice', items, scaffolds: ['source'] });
}
