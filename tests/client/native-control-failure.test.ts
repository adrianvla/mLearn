import { test } from 'node:test';
import assert from 'node:assert/strict';
import { RuntimeError } from '@mlearn/runtime-client';
import { nativeControlFailure } from '../../apps/client/src/host/nativeControlFailure';

test('a host hands on what the runtime said, and nothing is made of its prose', () => {
  const answer = { type: 'error', failure: { kind: 'busy' } };
  // The desktop refuses with the answer itself, the modules of the phones can only hand on its text.
  for (const refused of [answer, { code: 'failure', message: JSON.stringify(answer) }])
    assert.throws(() => nativeControlFailure(refused), error => error instanceof RuntimeError && error.failure.kind === 'busy');
  const typed = new RuntimeError('busy', 'Native detail');
  assert.throws(() => nativeControlFailure(typed), error => error === typed);
  for (const error of [
    new Error('busy'), 'busy', null, { code: 'busy', message: 'Native detail' }, { code: 'failure', message: 'busy' },
    { code: 'failure', message: '{"type":"error","failure":{"kind":"new"}}' }, { type: 'error', failure: { kind: 'new' } },
  ]) assert.throws(() => nativeControlFailure(error), actual => actual === error);
});
