import type { BackupCommand, BackupCounts, BackupResult, HistoryEntry, HistoryMaintenance, ProgressObservation, ProgressPage, ProgressQuery, Request, StorageCategory, StorageUsage } from '@mlearn/contracts';
import { isCollectionFilter } from './collectionProtocol';
import { isReviewConditions } from './reviewProtocol';
import { RuntimeError } from './errors';

const categories = new Set<StorageCategory>([
  'review_log', 'presentation', 'traces', 'summaries', 'archive', 'learner',
  'material', 'documents', 'conversations', 'catalogs', 'packages', 'other',
]);
const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const count = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
const text = (value: unknown, max = 512): value is string =>
  typeof value === 'string' && value.length > 0 && new TextEncoder().encode(value).length <= max;

function observation(value: unknown): value is ProgressObservation {
  return object(value) && text(value.targetId) && text(value.capability)
    && (value.assessed === null || typeof value.assessed === 'boolean')
    && (value.quality === null || value.quality === 'missed' || value.quality === 'struggled' || value.quality === 'fluent')
    && (value.method === 'remembered' || value.method === 'worked_out')
    && typeof value.easy === 'boolean' && typeof value.validated === 'boolean';
}

function entry(value: unknown): value is HistoryEntry {
  return object(value) && count(value.at) && count(value.attempts) && value.attempts > 0
    && object(value.period) && (
      (value.period.kind === 'detail' && value.attempts === 1 && text(value.period.attemptId))
      || (value.period.kind === 'summary' && !Object.hasOwn(value.period, 'attemptId')
        && (value.period.days === 1 || value.period.days === 7)))
    && text(value.packageId) && text(value.packageRevision) && (value.materialId === null || text(value.materialId))
    && (value.direction === 'written' || value.direction === 'focused' || value.direction === 'audio')
    && count(value.contract) && value.contract > 0 && text(value.probe, 256)
    && (value.purpose === 'review' || value.purpose === 'practice' || value.purpose === 'calibration' || value.purpose === 'assessment')
    && isReviewConditions(value.conditions) && Array.isArray(value.observations)
    && value.observations.length <= 32 && value.observations.every(observation);
}

function progressPage(value: unknown, query: ProgressQuery): value is ProgressPage {
  return object(value) && count(value.attempts) && count(value.assessed)
    && count(value.fluent) && value.fluent <= value.assessed
    && Array.isArray(value.items) && value.items.length <= 16 && value.items.every(entry)
    && value.items.every(item => (!query.scope?.packageId || item.packageId === query.scope.packageId)
      && (query.capability === null || (item.observations.length > 0
        && item.observations.every(row => row.capability === query.capability))))
    && (value.next === null || (value.items.length > 0 && text(value.next, 256) && value.next !== query.after));
}

function usage(value: unknown): value is StorageUsage {
  return object(value) && Object.keys(value).length === 4
    && [...categories].some(key => key === value.category)
    && count(value.bytes) && (value.budgetBytes === null || count(value.budgetBytes))
    && value.overBudget === (value.budgetBytes !== null && value.bytes > value.budgetBytes);
}

const backupCounts = (value: unknown): value is BackupCounts => object(value)
  && [value.items, value.answers, value.words, value.documents, value.media].every(count);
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

export function createStorageClient(request: (command: Request, signal?: AbortSignal) => Promise<unknown>, commandId: () => string) {
  async function backup<K extends BackupResult['kind']>(command: BackupCommand, kind: K): Promise<Extract<BackupResult, { kind: K }>> {
    const reply = await request({ type: 'backup', command });
    if (!object(reply) || reply.type !== 'backup' || !backupResult(reply.result) || reply.result.kind !== kind)
      throw new RuntimeError('protocol', 'Malformed backup receipt.');
    return reply.result as Extract<BackupResult, { kind: K }>;
  }
  return {
    async progress(input: ProgressQuery, signal?: AbortSignal): Promise<ProgressPage> {
      const query = structuredClone(input);
      if ((query.scope !== null && (query.scope.after !== null || !isCollectionFilter(query.scope.filter)))
        || (query.after !== null && !text(query.after, 256))
        || (query.capability !== null && !text(query.capability))) {
        throw new RuntimeError('invalid_request', 'Invalid history scope.');
      }
      const reply = await request({ type: 'progress', query }, signal);
      if (!object(reply) || reply.type !== 'progress' || !progressPage(reply.page, query))
        throw new RuntimeError('protocol', 'Malformed progress page.');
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
    prepareHistoryMaintenance: (explicit: boolean) => ({ commandId: commandId(), explicit }),
    async compactHistory(command: { readonly commandId: string; readonly explicit: boolean }): Promise<HistoryMaintenance> {
      const reply = await request({ type: 'compact_history', commandId: command.commandId, explicit: command.explicit });
      if (!object(reply) || reply.type !== 'history_maintenance' || !object(reply.result)
        || reply.result.commandId !== command.commandId || typeof reply.result.finished !== 'boolean'
        || !count(reply.result.intervals) || reply.result.intervals > 4294967295) {
        throw new RuntimeError('protocol', 'Malformed history maintenance receipt.');
      }
      return { commandId: command.commandId, finished: reply.result.finished, intervals: reply.result.intervals };
    },
    async storageUsage(signal?: AbortSignal): Promise<StorageUsage[]> {
      const reply = await request({ type: 'storage_usage' }, signal);
      if (!object(reply) || reply.type !== 'storage_usage' || !Array.isArray(reply.categories)
        || reply.categories.length !== categories.size || !reply.categories.every(usage)
        || new Set(reply.categories.map(row => row.category)).size !== categories.size) {
        throw new RuntimeError('protocol', 'Malformed storage usage.');
      }
      return reply.categories;
    },
  };
}
