import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RelatedPage, RelatedQuery } from '@mlearn/contracts';
import { createBoundedReadTestClient, knownItem } from './boundedReadFixture.ts';

const query: RelatedQuery = {
  met: { packageId: knownItem.packageId, item: knownItem.item.item, expectedRevision: knownItem.packageRevision, seen: [] }, after: null,
};
const other = { ...knownItem, states: [], item: { ...knownItem.item, item: 'other',
  links: [{ ...knownItem.item.links[0], link: 'other' }], main: { 'package:meaning': 'other>meaning' },
  facts: [{ label: 'Strokes', values: ['16'], attribution: 'Fixture' }] } };
const page: RelatedPage = {
  center: knownItem, related: [other], next: 'other', bridges: [{ label: 'Shares a meaning', from: 'target>meaning', to: 'other>meaning' }],
};
const answering = (reply: () => unknown) => createBoundedReadTestClient({
  commandId: () => 'unused', execute: async () => JSON.stringify({ type: 'related', page: reply() }),
});

test('related items keep what the package tells, and a wrong page is refused', async () => {
  let packet: unknown = page;
  const client = answering(() => packet);
  assert.deepEqual(await client.related(query), page);
  for (const invalid of [
    { ...page, center: { ...knownItem, packageId: 'foreign' } },
    { ...page, center: { ...knownItem, packageRevision: 'c'.repeat(64) } },
    { ...page, related: [other, { ...other, packageId: 'foreign' }] },
    { ...page, related: Array.from({ length: 65 }, () => other) },
    { ...page, related: [{ ...other, states: [{ link: 'other>meaning', state: 'inherited' }] }] },
    { ...page, related: [{ ...other, item: { ...other.item, facts: [{ label: 'Strokes', values: [16], attribution: 'Fixture' }] } }] },
    { ...page, bridges: [{ from: 'target>meaning', to: 'other>meaning' }] },
    { ...page, next: 7 },
  ]) {
    packet = invalid;
    await assert.rejects(client.related(query), { failure: { kind: 'bug', number: null } }, JSON.stringify(invalid).slice(0, 200));
  }
  packet = page;
  await assert.rejects(client.related({ ...query, after: page.next }), { failure: { kind: 'bug', number: null } }, 'a page that does not move on');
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
  asked.met.packageId = 'changed';
  const stop = new AbortController();
  const stopped = assert.rejects(client.related(query, stop.signal), { failure: { kind: 'cancelled' } });
  stop.abort();
  release();
  await stopped;
  assert.deepEqual(await pending, page);
});
