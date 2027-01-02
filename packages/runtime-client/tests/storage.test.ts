/// <reference types="node" />
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStorageClient } from '../src/storageClient';

test('progress is refused when a result is not one of the known ones', async () => {
  const entry = { id: 'review:a', at: 86400, environment: 'review', materialId: null, word: null, observations: [{ label: 'Meaning', got: 'right', helped: false }] };
  const read = (row: unknown) => createStorageClient(async () => ({
    type: 'progress', page: { attempts: 1, assessed: 1, fluent: 1, almost: 0, items: [row], next: null },
  })).progress({ scope: null, ability: null, after: null });
  assert.deepEqual((await read(entry)).items, [entry]);
  await assert.rejects(read({ ...entry, observations: [{ label: null, got: 'fluent', helped: false }] }), /Malformed/);
});
