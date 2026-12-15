import type { HistoryMaintenance, Request, StorageCategory, StorageUsage } from '@mlearn/contracts';
import { RuntimeError } from './errors';

const categories = new Set<StorageCategory>([
  'review_log', 'presentation', 'traces', 'summaries', 'archive', 'learner',
  'material', 'documents', 'conversations', 'catalogs', 'packages', 'other',
]);
const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const count = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;

function usage(value: unknown): value is StorageUsage {
  return object(value) && Object.keys(value).length === 4
    && [...categories].some(key => key === value.category)
    && count(value.bytes) && (value.budgetBytes === null || count(value.budgetBytes))
    && value.overBudget === (value.budgetBytes !== null && value.bytes > value.budgetBytes);
}

export function createStorageClient(request: (command: Request, signal?: AbortSignal) => Promise<unknown>, commandId: () => string) {
  return {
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
