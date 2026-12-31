import { test } from 'node:test';
import assert from 'node:assert/strict';
import { follow, RuntimeError } from '../src/client';

const settled = () => new Promise<void>(resolve => setImmediate(resolve));

/** A runtime whose changes the test makes. `pass` lets a moment go by without one. */
function runtime() {
  let count = 0;
  let waiting: { readonly after: number | null; readonly answer: (count: number) => void } | null = null;
  const answer = () => { const asked = waiting; waiting = null; asked?.answer(count); };
  return {
    client: { nextChange: (_topic: string, after: number | null) => after === null || after !== count ? Promise.resolve(count)
      : new Promise<number>(resolve => { waiting = { after, answer: resolve }; }) },
    isAsked: () => waiting !== null,
    change: () => { count++; answer(); return settled(); },
    pass: () => { answer(); return settled(); },
  };
}

function following(answers: readonly (string | Error)[]) {
  const { client, ...changes } = runtime();
  const seen: string[] = [], failures: unknown[] = [];
  const left = new AbortController();
  let reads = 0, recovered = 0;
  const ended = follow(client, 'answers', async () => {
    const answer = answers[reads++];
    if (answer instanceof Error) throw answer;
    return answer;
  }, { signal: left.signal, failed: cause => { failures.push(cause); }, recovered: () => { recovered++; },
    told: value => { seen.push(value); return value === 'end' ? 'done' : undefined; } });
  return { ...changes, seen, failures, left, ended, reads: () => reads, recovered: () => recovered };
}

test('something is read again when it changed, and not before', async () => {
  const work = following(['begun', 'half', 'end']);
  await settled();
  assert.deepEqual(work.seen, ['begun']);
  await work.pass();
  assert.equal(work.reads(), 1);
  await work.change();
  assert.deepEqual(work.seen, ['begun', 'half']);
  await work.change();
  await work.ended;
  assert.deepEqual(work.seen, ['begun', 'half', 'end']);
  assert.equal(work.isAsked(), false);
});

test('a failed read is told and does not end the waiting', async () => {
  const work = following(['begun', new Error('lost'), new RuntimeError('busy', 'busy'), 'end']);
  await settled();
  await work.change();
  assert.equal(work.failures.length, 1);
  await work.pass();
  assert.equal(work.reads(), 3);
  assert.equal(work.failures.length, 1);
  await work.change();
  await work.ended;
  assert.deepEqual(work.seen, ['begun', 'end']);
  assert.equal(work.recovered(), 1);
});

test('who leaves is told nothing more', async () => {
  const work = following(['begun', 'late']);
  await settled();
  work.left.abort();
  await work.change();
  await work.ended;
  assert.deepEqual(work.seen, ['begun']);
  assert.equal(work.reads(), 1);
});
