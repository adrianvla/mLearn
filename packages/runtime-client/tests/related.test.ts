import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RelatedPage, RelatedQuery } from '@mlearn/contracts';
import { createBoundedReadTestClient, word } from './boundedReadFixture.ts';

const query: RelatedQuery = {
  word: { packageId: word.packageId, item: word.item.item, expectedRevision: word.packageRevision, seen: [] }, after: null,
};
const other = { ...word, states: [], item: { ...word.item, item: 'other',
  links: [{ ...word.item.links[0], link: 'other' }], main: { 'package:meaning': 'other>meaning' },
  facts: [{ label: 'Strokes', values: ['16'], attribution: 'Fixture' }] } };
const page: RelatedPage = {
  word, related: [other], next: 'other', bridges: [{ label: 'Shares a meaning', from: 'target>meaning', to: 'other>meaning' }],
};
const answering = (reply: () => unknown) => createBoundedReadTestClient({
  commandId: () => 'unused', execute: async () => JSON.stringify({ type: 'related', page: reply() }),
});

test('related items keep what the package tells, and a wrong page is refused', async () => {
  let packet: unknown = page;
  const client = answering(() => packet);
  assert.deepEqual(await client.related(query), page);
  for (const invalid of [
    { ...page, word: { ...word, packageId: 'foreign' } },
    { ...page, word: { ...word, packageRevision: 'c'.repeat(64) } },
    { ...page, related: [other, { ...other, packageId: 'foreign' }] },
    { ...page, related: Array.from({ length: 65 }, () => other) },
    { ...page, related: [{ ...other, states: [{ link: 'other>meaning', state: 'inherited' }] }] },
    { ...page, related: [{ ...other, item: { ...other.item, facts: [{ label: 'Strokes', values: [16], attribution: 'Fixture' }] } }] },
    { ...page, bridges: [{ from: 'target>meaning', to: 'other>meaning' }] },
    { ...page, next: 7 },
  ]) {
    packet = invalid;
    await assert.rejects(client.related(query), { code: 'protocol' }, JSON.stringify(invalid).slice(0, 200));
  }
  packet = page;
  await assert.rejects(client.related({ ...query, after: page.next }), { code: 'protocol' }, 'a page that does not move on');
});

test('a held read answers the question that was asked, and stopping it gives nothing back', { timeout: 5000 }, async () => {
  let release = () => {};
  const gate = new Promise<void>(resolve => { release = resolve; });
  const client = createBoundedReadTestClient({ commandId: () => 'unused', execute: async () => {
    await gate;
    return JSON.stringify({ type: 'related', page });
  } });
  const asked = structuredClone(query);
  const pending = client.related(asked);
  asked.word.packageId = 'changed';
  const stop = new AbortController();
  const stopped = assert.rejects(client.related(query, stop.signal), { code: 'cancelled' });
  stop.abort();
  release();
  await stopped;
  assert.deepEqual(await pending, page);
});
