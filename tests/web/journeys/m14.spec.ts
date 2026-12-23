import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { expect, test } from './fixture';

test('M14 long history is complete after a crash @m14 @review @knowledge @settings', async ({ nativeCore }) => {
  const client = createRuntimeBrowserClient(nativeCore);
  await nativeCore.invoke('seed_review_history', {});
  const query = { scope: null, capability: null, after: null };
  const link = 'x:stable/meaning>end';
  const everything = async () => {
    const newest = await client.evidence({ link, after: null });
    const older = await client.evidence({ link, after: newest.next });
    return { newest, older };
  };
  const before = await everything();
  expect(before.newest.state).toBe('known');
  expect(before.newest.items.map(item => item.now)).toEqual([true, ...Array(15).fill(false)]);
  expect(before.older.items).toHaveLength(8);
  expect(before.older.next).toBeNull();
  expect(new Set([...before.newest.items, ...before.older.items].map(item => item.id)).size).toBe(24);
  const first = await client.progress(query);
  expect(first).toMatchObject({ attempts: 24, assessed: 48, fluent: 24 });
  expect(first.items).toHaveLength(16);
  const second = await client.progress({ ...query, after: first.next });
  expect(second.items).toHaveLength(8);
  expect(second.next).toBeNull();
  expect(new Set([...first.items, ...second.items].map(item => item.id)).size).toBe(24);
  const usage = await client.storageUsage();
  expect(usage.find(row => row.category === 'presentation')?.overBudget).toBe(false);
  await nativeCore.crashRestart();
  expect(await everything()).toEqual(before);
  expect(await client.progress(query)).toEqual(first);
  expect(await client.progress({ ...query, after: first.next })).toEqual(second);
  const scoped = await client.progress({ ...query, capability: 'meaning' });
  expect(scoped).toMatchObject({ attempts: 24, assessed: 24, fluent: 12 });
  expect(scoped.items[0]?.observations).toHaveLength(1);
});
