import type { ExchangeFormat, ImportedKnowledge } from '@mlearn/contracts';

const sources: Record<ExchangeFormat, string> = {
  mlearn_v2: 'mLearn 2 profile',
  mlearn_archive: 'mLearn archive',
  anki: 'Anki',
};

export function importedBasis(imported: ImportedKnowledge): string {
  const basis = imported.kind === 'inference'
    ? imported.status ? `inferred ${imported.status}`
      : imported.seen == null ? 'tracked' : `seen ${imported.seen} times`
    : `marked ${imported.status ?? 'tracked'}${imported.exact ? '' : ' for the word, not this meaning'}`;
  const when = imported.atMs == null ? '' : ` · ${new Date(imported.atMs).toLocaleDateString(undefined, { dateStyle: 'medium' })}`;
  return `${sources[imported.format]}: ${basis}${when}`;
}
