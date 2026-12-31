import { test } from 'node:test';
import assert from 'node:assert/strict';
import { speakText } from '../../apps/client/src/features/inspector/speakText';

/** Speaks one sentence at a time, and `played` says how each one ended. */
function voice(played: { fraction: number; completed: boolean }[], failsAt = Infinity) {
  const spoken: string[] = [];
  const client = {
    async synthesize(text: string) {
      if (spoken.length === failsAt) throw new Error('voice lost');
      const end = text.indexOf('。') + 1;
      spoken.push(text.slice(0, end));
      return { kind: 'audio' as const, audio: 'AA==', mime: 'audio/wav', model: 'm', voice: 'v', rest: text.slice(end) };
    },
  };
  const speech = { play: () => ({ done: Promise.resolve(played.shift()!), stop: () => {} }) };
  return { client, speech, spoken };
}
const whole = { fraction: 1, completed: true };
const text = '川へ行く。𠮷野で泳ぐ。帰る。';

test('a long reply is heard sentence after sentence, and counted whole', async () => {
  const { client, speech, spoken } = voice([whole, whole, whole]);
  let started = 0;
  const said = await speakText({ client, speech, text, voice: null, signal: new AbortController().signal, onPlaying: () => { started++; } });
  assert.deepEqual(spoken, ['川へ行く。', '𠮷野で泳ぐ。', '帰る。']);
  assert.deepEqual(said, { heard: 14, completed: true, cause: null });
  assert.equal(started, 1);
});

test('an interruption or a lost voice keeps what was heard until then', async () => {
  const signal = new AbortController().signal;
  const stopped = voice([whole, { fraction: 0.5, completed: false }]);
  assert.deepEqual(await speakText({ ...stopped, text, voice: null, signal, onPlaying: () => {} }),
    { heard: 8, completed: false, cause: null });
  assert.equal(stopped.spoken.length, 2);
  const lost = await speakText({ ...voice([whole], 1), text, voice: null, signal, onPlaying: () => {} });
  assert.equal(lost.heard, 5);
  assert.match(String(lost.cause), /voice lost/);
  const never = await speakText({ ...voice([], 0), text, voice: null, signal, onPlaying: () => {} });
  assert.equal(never.heard, null);
});
