/// <reference types="node" />
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStorageClient } from '../src/storageClient';

test('history rejects fabricated detail on summaries and outcomes from another capability', async () => {
  const entry = {
    at: 86400, attempts: 2, period: { kind: 'summary', days: 1 },
    packageId: 'p', packageRevision: 'rev', materialId: null, direction: 'written',
    contract: 1, probe: 'recall', purpose: 'review',
    conditions: { revealed: true, exposureCount: 1, assistance: [], delivery: 'not_required' },
    observations: [{ targetId: 'word', capability: 'meaning', assessed: true,
      quality: 'fluent', method: 'remembered', easy: false, validated: false }],
  };
  const query = { scope: null, capability: 'meaning', after: null };
  const read = (row: unknown) => createStorageClient(async () => ({
    type: 'progress', page: { attempts: 2, assessed: 2, fluent: 2, items: [row], next: null },
  }), () => 'id').progress(query);
  assert.deepEqual((await read(entry)).items, [entry]);
  await assert.rejects(read({ ...entry, period: { ...entry.period, attemptId: 'false-detail' } }), /Malformed/);
  await assert.rejects(read({ ...entry, observations: [{ ...entry.observations[0], capability: 'audio' }] }), /Malformed/);
});
