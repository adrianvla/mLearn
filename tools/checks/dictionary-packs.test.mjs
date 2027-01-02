import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

for (const [what, tests] of [
  ['the checker that pack authors run keeps its promises', 'dictionary-packs/tests'],
  ['the German words and packs are built by their rules', 'language-plugins/german/prepare/tests'],
  ['a Japanese meaning keeps its name when its English is corrected', 'language-plugins/japanese/tests'],
]) test(what, () => {
  const done = spawnSync('python3', ['-I', '-B', '-m', 'unittest', 'discover', '-s', tests],
    { cwd: fileURLToPath(new URL('../..', import.meta.url)), encoding: 'utf8', timeout: 60_000 });
  assert.equal(done.status, 0, done.stderr);
});
