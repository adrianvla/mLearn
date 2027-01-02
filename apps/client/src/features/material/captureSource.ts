import type { MaterialCreate, SourceRecord } from '@mlearn/contracts';
import { candidatesOf, RuntimeError, type RuntimeClient, type CaptureResult } from '@mlearn/runtime-client';
import { cueAnchor, displayedText, emptyMaterial } from './content';

type CaptureClient = Pick<RuntimeClient, 'analyzeTranscript' | 'materialEligibility' | 'inspectItems' |
  'prepareMaterial' | 'captureMaterials'> & {
  /** How the meaning of a word stands on one line, here as everywhere. */
  readonly meaningLine: (texts: readonly string[]) => string;
};

export type SourceCapturePage = {
  readonly saved: number;
  readonly failed: readonly MaterialCreate[];
  readonly results: readonly CaptureResult[];
  readonly next: number | null;
  readonly done: boolean;
};

/** Streams one native page, retaining only one failed group for exact retry. */
export async function captureSourcePage(client: CaptureClient, source: SourceRecord,
  after: number | null, signal: AbortSignal, onSaved?: (count: number) => void): Promise<SourceCapturePage> {
  function check() {
    if (signal.aborted) throw new RuntimeError('cancelled', 'Source capture stopped. Saved Material is retained.');
  }
  check();
  const batch = await client.analyzeTranscript(source.id, after, '');
  check();
  if (batch.sourceId !== source.id || batch.subtitleRevision !== source.subtitleRevision ||
    batch.packageId !== source.packageId || batch.packageVersion !== source.packageVersion)
    throw new RuntimeError('cancelled', 'Source context changed; reopen capture.');
  if (!batch.cues.length) return { saved: 0, failed: [], results: [], next: null, done: true };
  const next = batch.cues.at(-1)?.cue.index;
  if (next === undefined || after !== null && next <= after)
    throw new RuntimeError('bug', 'Source capture page did not advance.');
  type Line = typeof batch.cues[number];
  const candidates = new Map<string, { cue: Line['cue']; tokens: Line['tokens']; token: Line['tokens'][number] }>();
  for (const { cue, tokens } of batch.cues) for (const token of tokens) {
    const target = candidatesOf(token)[0]?.item;
    if (target && !token.notStudied && !candidates.has(target)) candidates.set(target, { cue, tokens, token });
  }
  let saved = 0;
  const targets = [...candidates.keys()];
  // Dictionary reads share the existing six-target native batch. Knowledge is
  // deliberately not eligibility: known words can still be authored.
  for (let offset = 0; offset < targets.length; offset += 6) {
    check();
    const group = targets.slice(offset, offset + 6);
    const eligibility = await client.materialEligibility(group.map(itemId => ({ packageId: source.packageId, itemId })));
    check();
    const eligible = group.filter(id => eligibility.some(item => item.item.itemId === id && item.availability.state === 'eligible'));
    if (!eligible.length) continue;
    const dictionary = await client.inspectItems(source.id, batch.subtitleRevision, batch.packageRevision,
      eligible.flatMap(id => candidatesOf(candidates.get(id)?.token)[0] ?? []));
    check();
    const commands = eligible.map(id => {
      const candidate = candidates.get(id);
      if (!candidate) throw new RuntimeError('bug', 'Missing source capture candidate.');
      const entry = dictionary.items.find(item => item.state === 'available' && item.summary.itemId === id);
      if (!entry || entry.state !== 'available')
        throw new RuntimeError('bug', `Dictionary entry unavailable for ${candidate.token.displayText ?? candidate.token.text}; retry capture.`);
      return client.prepareMaterial({
        ...emptyMaterial(source.packageId), itemId: id, packageRevision: batch.packageRevision,
        phrase: candidate.token.displayText ?? candidate.token.text, meaning: client.meaningLine(entry.summary.meaning), sound: entry.summary.reading ?? '',
        context: displayedText(candidate.cue.text, candidate.tokens),
        source: cueAnchor(source, candidate.cue, candidate.token, Math.max(0, candidate.cue.startMs - source.subtitleOffsetMs)),
      });
    });
    const results = await client.captureMaterials({ packageId: source.packageId, commands });
    const committed = results.filter(result => result.state === 'saved').length;
    saved += committed;
    onSaved?.(committed);
    const failed = commands.filter(command => results.some(result => result.commandId === command.commandId && result.state === 'failed'));
    if (failed.length) return { saved, failed, results, next: after, done: false };
  }
  return { saved, failed: [], results: [], next, done: false };
}
