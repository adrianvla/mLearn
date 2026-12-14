import { test, mock } from 'node:test';
import assert from 'node:assert/strict';
import type { WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { enterSession, followSessionState, leaveSession, SESSION_READ_MS } from '../../apps/client/src/features/watch-together/sessionReads.ts';

const session = { roomCode: 'ABC234' } as WatchTogetherSession;
const settled = () => new Promise<void>(resolve => setImmediate(resolve));

function reads(answers: Array<WatchTogetherSession | null | Error>) {
  const seen: Array<WatchTogetherSession | null> = [];
  const failures: unknown[] = [];
  let calls = 0;
  const read = async () => {
    const answer = answers[Math.min(calls++, answers.length - 1)];
    if (answer instanceof Error) throw answer;
    return answer;
  };
  return { read, seen, failures, calls: () => calls,
    handlers: { state: (next: WatchTogetherSession | null) => { seen.push(next); }, failed: (cause: unknown) => { failures.push(cause); } } };
}

test('no session state is read before the learner creates or joins a room', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    leaveSession();
    const probe = reads([new RuntimeError('unknown_command', 'unsupported')]);
    const stop = followSessionState(probe.read, probe.handlers);
    for (let tick = 0; tick < 4; tick += 1) { mock.timers.tick(SESSION_READ_MS); await settled(); }
    stop();
    assert.equal(probe.calls(), 0);
    assert.deepEqual(probe.failures, []);
    assert.deepEqual(probe.seen, []);
  } finally { mock.timers.reset(); }
});

test('session reads repeat while a session exists and stop once it ends', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    enterSession();
    const probe = reads([session, new RuntimeError('busy', 'busy'), session, null]);
    followSessionState(probe.read, probe.handlers);
    await settled();
    for (let tick = 0; tick < 6; tick += 1) { mock.timers.tick(SESSION_READ_MS); await settled(); }
    assert.equal(probe.calls(), 4);
    assert.deepEqual(probe.seen, [session, session, null]);
    assert.deepEqual(probe.failures, []);

    // Once the runtime reports no session, another screen does not start reading again.
    const later = reads([session]);
    followSessionState(later.read, later.handlers);
    await settled();
    assert.equal(later.calls(), 0);
  } finally { mock.timers.reset(); }
});

test('stopping releases the pending read and drops an answer that arrives afterwards', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    enterSession();
    const probe = reads([session]);
    const stop = followSessionState(probe.read, probe.handlers);
    await settled();
    stop();
    for (let tick = 0; tick < 4; tick += 1) { mock.timers.tick(SESSION_READ_MS); await settled(); }
    assert.equal(probe.calls(), 1);

    let answer: (value: WatchTogetherSession) => void = () => undefined;
    const late = reads([]);
    const stopLate = followSessionState(() => new Promise(resolve => { answer = resolve; }), late.handlers);
    stopLate();
    answer(session);
    await settled();
    assert.deepEqual(late.seen, []);
  } finally { mock.timers.reset(); }
});

test('a failed read is reported once and not retried', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    enterSession();
    const probe = reads([new RuntimeError('watch_together_unreachable', 'down')]);
    followSessionState(probe.read, probe.handlers);
    await settled();
    for (let tick = 0; tick < 4; tick += 1) { mock.timers.tick(SESSION_READ_MS); await settled(); }
    assert.equal(probe.calls(), 1);
    assert.equal(probe.failures.length, 1);
  } finally { mock.timers.reset(); }
});
