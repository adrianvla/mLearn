import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRuntimeClient } from '@mlearn/runtime-client';

const settled = () => new Promise<void>(resolve => setImmediate(resolve));

/** A client whose calls wait until the test answers them. */
function held(patienceMs?: number) {
  const calls: { readonly type: string; readonly answer: (response: object) => void }[] = [];
  const client = createRuntimeClient({
    commandId: () => 'command',
    execute: request => new Promise(resolve => {
      calls.push({ type: JSON.parse(request).type, answer: response => resolve(JSON.stringify(response)) });
    }),
  }, patienceMs);
  return { client, calls, types: () => calls.map(call => call.type) };
}

test('asking whether the learner is ready holds up nothing, and is asked once for everybody', async () => {
  const { client, calls, types } = held();
  const ready = [client.learnerReady(), client.learnerReady()];
  const learning = client.learning();
  await settled();
  assert.deepEqual(types(), ['learner_ready', 'learning']);
  calls[1].answer({ type: 'learning', report: null });
  assert.equal(await learning, null);
  calls[0].answer({ type: 'learner_ready', ready: true });
  assert.deepEqual(await Promise.all(ready), [true, true]);

  const again = client.learnerReady();
  await settled();
  assert.equal(calls.length, 3);
  calls[2].answer({ type: 'learner_ready', ready: false });
  assert.equal(await again, false);
});

test('a school and a package catalog that take long hold up nothing', async () => {
  const { client, calls, types } = held();
  const synced = client.managed({ kind: 'sync', id: 'north' });
  const packages = client.availablePackages();
  const learning = client.learning();
  await settled();
  assert.deepEqual(types(), ['managed', 'available_packages', 'learning']);
  calls[2].answer({ type: 'learning', report: null });
  assert.equal(await learning, null);
  calls[1].answer({ type: 'packages', packages: [] });
  assert.deepEqual(await packages, []);
  calls[0].answer({ type: 'managed', accounts: [] });
  assert.deepEqual(await synced, []);
});

test('a ninth read waits for its turn and is answered', async () => {
  const { client, calls } = held();
  const reads = Array.from({ length: 12 }, () => client.learning());
  for (let at = 0; at < reads.length; at++) {
    await settled();
    assert.equal(calls.length, at + 1);
    calls[at].answer({ type: 'learning', report: null });
  }
  assert.deepEqual(await Promise.all(reads), Array(12).fill(null));
});

test('a read that nobody waits for any more leaves the queue and is never sent', async () => {
  const { client, calls, types } = held(0);
  const first = client.learning();
  const closed = new AbortController();
  const left = Array.from({ length: 7 }, () => client.learning(closed.signal));
  const refused = Promise.allSettled(left);
  await assert.rejects(client.learning(), { failure: { kind: 'busy' } });
  closed.abort();
  const next = client.learning();
  await settled();
  assert.equal(calls.length, 1);
  calls[0].answer({ type: 'learning', report: null });
  await first;
  assert.deepEqual((await refused).map(result => result.status), Array(7).fill('rejected'));
  await settled();
  assert.deepEqual(types(), ['learning', 'learning']);
  calls[1].answer({ type: 'learning', report: null });
  assert.equal(await next, null);
});
