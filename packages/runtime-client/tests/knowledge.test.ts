/// <reference types="node" />
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { EvidencePage, EvidenceQuery } from '@mlearn/contracts';
import { createBoundedReadTestClient as createRuntimeClient, knownItem, metItem } from './boundedReadFixture.ts';

function fixture(): { query: EvidenceQuery; page: EvidencePage } {
  const event = { environment: 'review' as const, imported: false, undone: false, corrected: false, now: false };
  return {
    query: { link: 'target>meaning', after: null },
    page: {
      link: 'target>meaning', state: 'known', next: null,
      items: [
        { ...event, id: 'b'.repeat(32), t: 200, environment: 'reader', now: true, what: { kind: 'said', said: 'known' } },
        { ...event, id: 'a'.repeat(32), t: 100, undone: true,
          what: { kind: 'answered', got: 'wrong', judge: 'check', helped: false, worked: false, response: 'typed' } },
      ],
    },
  };
}

test('evidence of another link and malformed, repeated or unbounded events are refused', async () => {
  const { query, page } = fixture();
  let packet: unknown = page;
  const client = createRuntimeClient({
    commandId: () => 'unused', execute: async () => JSON.stringify({ type: 'evidence', page: packet }),
  });
  assert.deepEqual(await client.evidence(query), page);
  const [tap, answer] = page.items;
  for (const malformed of [
    { ...page, link: 'other>meaning' },
    { ...page, state: 'claimed_known' },
    { ...page, items: [tap, tap] },
    { ...page, items: Array.from({ length: 17 }, (_, n) => ({ ...answer, id: String(n) })) },
    { ...page, items: [tap, { ...answer, now: true }] },
    { ...page, items: [{ ...answer, what: { ...answer.what, got: 'maybe' } }] },
    { ...page, items: [{ ...answer, what: { ...answer.what, helped: null } }] },
    { ...page, items: [{ ...tap, what: { kind: 'said', said: 'perhaps' } }] },
    { ...page, items: [{ ...tap, t: 1.5 }] },
    { ...page, next: tap.id },
  ]) {
    packet = malformed;
    await assert.rejects(client.evidence(query), { failure: { kind: 'bug', number: null } }, JSON.stringify(malformed).slice(0, 160));
  }
  packet = page;
  await assert.rejects(client.evidence({ ...query, after: answer.id }), { failure: { kind: 'bug', number: null } }, 'the next page does not repeat its start');
});

test('evidence keeps the link it was asked for before awaiting a held native receipt', { timeout: 5000 }, async () => {
  const { query, page } = fixture();
  let entered = () => {};
  let release = () => {};
  const admitted = new Promise<void>(resolve => { entered = resolve; });
  const gate = new Promise<void>(resolve => { release = resolve; });
  let submitted = '';
  const client = createRuntimeClient({
    commandId: () => 'unused',
    execute: async raw => { submitted = raw; entered(); await gate; return JSON.stringify({ type: 'evidence', page }); },
  });
  const expected = structuredClone(query);
  const pending = client.evidence(query);
  await admitted;
  query.link = 'another>meaning';
  release();
  assert.deepEqual(await pending, page);
  assert.deepEqual(JSON.parse(submitted), { type: 'evidence', query: expected });
});

test('a late evidence page cannot publish into a replaced source session', { timeout: 5000 }, async () => {
  const { query, page } = fixture();
  let entered = () => {};
  let release = () => {};
  const admitted = new Promise<void>(resolve => { entered = resolve; });
  const gate = new Promise<void>(resolve => { release = resolve; });
  const client = createRuntimeClient({
    commandId: () => 'unused',
    execute: async () => { entered(); await gate; return JSON.stringify({ type: 'evidence', page }); },
  });
  const pending = client.evidence(query);
  const cancelled = assert.rejects(pending, { failure: { kind: 'cancelled' } });
  await admitted;
  await client.cancelSourceOpen();
  release();
  await cancelled;
});

test('held evidence permits one bounded replacement and does not block ordinary Knowledge reads', { timeout: 5000 }, async () => {
  const { query, page } = fixture();
  let release = () => {};
  let entered = () => {};
  const held = new Promise<void>(resolve => { release = resolve; });
  const admitted = new Promise<void>(resolve => { entered = resolve; });
  let evidenceReads = 0;
  const client = createRuntimeClient({
    commandId: () => 'unused',
    execute: async raw => {
      const request = JSON.parse(raw);
      if (request.type === 'look_up') return JSON.stringify({ type: 'item', item: knownItem });
      evidenceReads++;
      if (evidenceReads === 2) entered();
      await held;
      return JSON.stringify({ type: 'evidence', page });
    },
  }, 0);
  const first = client.evidence(query);
  const second = client.evidence(query);
  try {
    await admitted;
    await assert.rejects(client.evidence(query), { failure: { kind: 'busy' } });
    assert.deepEqual(await client.lookUp(metItem), knownItem);
  } finally {
    release();
    await Promise.all([first, second]);
  }
});
