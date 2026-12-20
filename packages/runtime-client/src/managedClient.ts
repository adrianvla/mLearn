import type { ManagedAccount, ManagedAction, Request } from '@mlearn/contracts';
import { RuntimeError } from './errors';

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}

function text(value: unknown, max: number) {
  return typeof value === 'string' && value.length > 0 && value.length <= max;
}

function account(value: unknown): value is ManagedAccount {
  return record(value) && text(value.id, 64) && text(value.issuer, 1024) && text(value.institution, 128)
    && value.role === 'learner' && typeof value.completion === 'boolean' && typeof value.performance === 'boolean'
    && typeof value.detail === 'boolean' && typeof value.pending === 'number' && Number.isSafeInteger(value.pending)
    && value.pending >= 0 && Array.isArray(value.required) && value.required.length <= 8
    && value.required.every(id => text(id, 128)) && Array.isArray(value.assignments) && value.assignments.length <= 64
    && value.assignments.every(item => record(item) && text(item.title, 128)
      && text(item.materialId, 128) && typeof item.completed === 'boolean');
}

export function createManagedClient(request: (command: Request) => Promise<unknown>) {
  async function managed(action: ManagedAction = { kind: 'list' }): Promise<ManagedAccount[]> {
    const result = await request({ type: 'managed', action });
    if (!record(result) || result.type !== 'managed' || !Array.isArray(result.accounts)
      || result.accounts.length > 8 || !result.accounts.every(account))
      throw new RuntimeError('protocol', 'Malformed managed account response.');
    return result.accounts;
  }
  return {
    managed,
    async deliverManaged() {
      const accounts = await managed();
      for (const account of accounts) {
        if (account.pending) {
          // The native queue remains visible in Settings until acknowledged.
          await managed({ kind: 'sync', id: account.id }).catch(() => undefined);
        }
      }
    },
  };
}
