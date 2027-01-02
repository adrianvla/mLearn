import type { AnsweredWord, BackupCommand, BackupCounts, BackupResult, HistoryEntry, ProgressObservation, ProgressPage, ProgressQuery, Request, StorageCategory, StorageUsage } from '@mlearn/contracts';
import { isCollectionFilter } from './collectionProtocol';
import { isEnvironment, isGot } from './knowledgeProtocol';
import { RuntimeError } from './errors';
import { isItemSummary } from './watchProtocol';

const categories = new Set<StorageCategory>([
  'presentation', 'traces', 'learner',
  'material', 'documents', 'conversations', 'catalogs', 'packages', 'other',
]);
const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const count = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
const text = (value: unknown, max = 512): value is string =>
  typeof value === 'string' && value.length > 0 && new TextEncoder().encode(value).length <= max;

function observation(value: unknown): value is ProgressObservation {
  return object(value) && (value.label === null || text(value.label)) && isGot(value.got) && typeof value.helped === 'boolean';
}

function answeredWord(value: unknown): value is AnsweredWord {
  if (!object(value) || !text(value.packageId)) return false;
  return value.kind === 'listed' ? isItemSummary(value.summary) : value.kind === 'saved' && typeof value.phrase === 'string';
}
function entry(value: unknown): value is HistoryEntry {
  return object(value) && text(value.id) && Number.isSafeInteger(value.at) && isEnvironment(value.environment)
    && (value.materialId === null || text(value.materialId)) && (value.word === null || answeredWord(value.word))
    && Array.isArray(value.observations) && value.observations.length <= 32 && value.observations.every(observation);
}

function progressPage(value: unknown, query: ProgressQuery): value is ProgressPage {
  return object(value) && count(value.attempts) && count(value.assessed)
    && count(value.fluent) && count(value.almost) && value.fluent + value.almost <= value.assessed
    && Array.isArray(value.items) && value.items.length <= 16 && value.items.every(entry)
    && (value.next === null || (value.items.length > 0 && text(value.next, 256) && value.next !== query.after));
}

function usage(value: unknown): value is StorageUsage {
  return object(value) && Object.keys(value).length === 4
    && [...categories].some(key => key === value.category)
    && count(value.bytes) && (value.budgetBytes === null || count(value.budgetBytes))
    && value.overBudget === (value.budgetBytes !== null && value.bytes > value.budgetBytes);
}

const backupCounts = (value: unknown): value is BackupCounts => object(value)
  && [value.items, value.answers, value.links, value.documents, value.media].every(count);
function backupResult(value: unknown): value is BackupResult {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'status': return value.previousAtMs === null || count(value.previousAtMs);
    case 'created': return backupCounts(value.counts) && count(value.missing);
    case 'checked': return backupCounts(value.counts) && Number.isSafeInteger(value.createdAtMs);
    case 'restored': return backupCounts(value.counts);
    default: return false;
  }
}

export function createStorageClient(request: (command: Request, signal?: AbortSignal) => Promise<unknown>) {
  async function backup<K extends BackupResult['kind']>(command: BackupCommand, kind: K): Promise<Extract<BackupResult, { kind: K }>> {
    const reply = await request({ type: 'backup', command });
    if (!object(reply) || reply.type !== 'backup' || !backupResult(reply.result) || reply.result.kind !== kind)
      throw new RuntimeError('bug', 'Malformed backup receipt.');
    return reply.result as Extract<BackupResult, { kind: K }>;
  }
  return {
    async progress(input: ProgressQuery, signal?: AbortSignal): Promise<ProgressPage> {
      const query = structuredClone(input);
      if ((query.scope !== null && (query.scope.after !== null || !isCollectionFilter(query.scope.filter)))
        || (query.after !== null && !text(query.after, 256))
        || (query.ability !== null && !text(query.ability))) {
        throw new RuntimeError('declined', 'Invalid history scope.');
      }
      const reply = await request({ type: 'progress', query }, signal);
      if (!object(reply) || reply.type !== 'progress' || !progressPage(reply.page, query))
        throw new RuntimeError('bug', 'Malformed progress page.');
      return reply.page;
    },
    backupStatus: async () => (await backup({ kind: 'status' }, 'status')).previousAtMs,
    async createBackup(path: string) {
      const { counts, missing } = await backup({ kind: 'create', path }, 'created');
      return { counts, missing };
    },
    /** Checks a backup completely and says when it was made and what is in it. */
    async checkBackup(path: string) {
      const { counts, createdAtMs } = await backup({ kind: 'check', path }, 'checked');
      return { counts, createdAtMs };
    },
    /** Replaces the profile by a backup, or by the profile from before the last restore. */
    restoreBackup: async (path: string | null) => (await backup({ kind: 'restore', path }, 'restored')).counts,
    async storageUsage(signal?: AbortSignal): Promise<StorageUsage[]> {
      const reply = await request({ type: 'storage_usage' }, signal);
      if (!object(reply) || reply.type !== 'storage_usage' || !Array.isArray(reply.categories)
        || reply.categories.length !== categories.size || !reply.categories.every(usage)
        || new Set(reply.categories.map(row => row.category)).size !== categories.size) {
        throw new RuntimeError('bug', 'Malformed storage usage.');
      }
      return reply.categories;
    },
  };
}
