import type { Environment, EvidencePage, Got } from '@mlearn/contracts';
import { isKnowledgeState } from './watchProtocol';

const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const text = (value: unknown, max = 512): value is string =>
  typeof value === 'string' && value.length > 0 && value.length <= max;
const one = (value: unknown, of: readonly string[]) => typeof value === 'string' && of.includes(value);
export const isGot = (value: unknown): value is Got => one(value, ['wrong', 'part', 'shaky', 'right', 'skip', 'unjudged']);
const environments: Record<Environment, true> = { review: true, practice: true, assessment: true, word_sync: true, reader: true,
  watch: true, messenger: true, knowledge: true, outside: true };
/** Nothing if a newer version of mLearn saved it somewhere this one does not know. */
export const isEnvironment = (value: unknown): value is Environment | null =>
  value === null || typeof value === 'string' && Object.hasOwn(environments, value);
function kind(value: unknown): boolean {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'said': return one(value.said, ['known', 'unknown', 'withdraw', 'wrong']);
    case 'answered': return isGot(value.got)
      && one(value.judge, ['check', 'self', 'outside']) && typeof value.helped === 'boolean' && typeof value.worked === 'boolean'
      && (value.response === null || typeof value.response === 'string');
    case 'given': return true;
    default: return false;
  }
}
function evidence(value: unknown): boolean {
  return object(value) && text(value.id) && Number.isSafeInteger(value.t) && isEnvironment(value.environment) && kind(value.what)
    && [value.imported, value.undone, value.corrected, value.now].every(flag => typeof flag === 'boolean');
}

export function isEvidencePage(value: unknown): value is EvidencePage {
  if (!object(value) || !text(value.link, 2048) || !isKnowledgeState(value.state)
    || !Array.isArray(value.items) || value.items.length > 16 || !value.items.every(evidence)
    || value.next !== null && value.next !== value.items.at(-1)?.id) return false;
  return new Set(value.items.map(item => item.id)).size === value.items.length
    && value.items.filter(item => item.now).length <= 1;
}
