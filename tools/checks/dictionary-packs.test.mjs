import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

test('the checker that pack authors run keeps its promises', () => {
  const done = spawnSync('python3', ['-I', '-B', '-m', 'unittest', 'discover', '-s', 'dictionary-packs/tests'],
    { cwd: fileURLToPath(new URL('../..', import.meta.url)), encoding: 'utf8', timeout: 60_000 });
  assert.equal(done.status, 0, done.stderr);
});
