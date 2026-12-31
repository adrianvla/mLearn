import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { enterSession, followSessionState, leaveSession } from '../../apps/client/src/features/watch-together/sessionReads.ts';

const session = { roomCode: 'ABC234' } as WatchTogetherSession;
const settled = () => new Promise<void>(resolve => setImmediate(resolve));

/** A runtime that says when something changed, and answers each read with the next of these. */
function runtime(answers: readonly (WatchTogetherSession | null | Error)[]) {
  const seen: (WatchTogetherSession | null)[] = [], failures: unknown[] = [];
  let reads = 0, count = 0, recovered = 0;
  let told: (count: number) => void = () => undefined;
  return {
    seen, failures, reads: () => reads, recovered: () => recovered,
    change: () => { told(++count); return settled(); },
    client: {
      nextChange: (_topic: string, after: number | null) => after !== count ? Promise.resolve(count)
        : new Promise<number>(resolve => { told = resolve; }),
      watchTogetherState: async () => {
        const answer = answers[reads++] ?? null;
        if (answer instanceof Error) throw answer;
        return answer;
      },
    },
    handlers: { state: (next: WatchTogetherSession | null) => { seen.push(next); },
      failed: (cause: unknown) => { failures.push(cause); }, recovered: () => { recovered++; } },
  };
}

test('no session state is read before the learner creates or joins a room', async () => {
  leaveSession();
  const room = runtime([session]);
  followSessionState(room.client, room.handlers);
  await room.change();
  assert.equal(room.reads(), 0);
});

test('a session is read when it changed, also after a failed read, and no longer once it ends', async () => {
  enterSession();
  const room = runtime([session, new RuntimeError('watch_together_unreachable', 'down'), session, null]);
  followSessionState(room.client, room.handlers);
  await settled();
  assert.equal(room.reads(), 1);
  await room.change();
  assert.equal(room.failures.length, 1);
  await room.change();
  assert.equal(room.recovered(), 1);
  await room.change();
  await room.change();
  assert.deepEqual(room.seen, [session, session, null]);
  assert.equal(room.reads(), 4);

  // Once the runtime reports no session, another screen does not start reading again.
  const later = runtime([session]);
  followSessionState(later.client, later.handlers);
  await settled();
  assert.equal(later.reads(), 0);
});

test('stopping ends the waiting and drops an answer that arrives afterwards', async () => {
  enterSession();
  const room = runtime([session, session]);
  const stop = followSessionState(room.client, room.handlers);
  await settled();
  stop();
  await room.change();
  assert.equal(room.reads(), 1);
  assert.deepEqual(room.seen, [session]);
  leaveSession();
});
