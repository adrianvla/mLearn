import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { patchThemeRefresh } from '../patch-unistyles.mjs';

test('the pinned Unistyles repair is applied, repeats without change, and refuses any other source', () => {
  const dependency = new URL('../../node_modules/react-native-unistyles/', import.meta.url);
  const { version } = JSON.parse(readFileSync(new URL('package.json', dependency), 'utf8'));
  const shipped = readFileSync(new URL('lib/module/web/registry.js', dependency), 'utf8');
  const upstream = shipped.replace("import { UnistyleDependency } from '../specs/NativePlatform';\n", '')
    .replace(/    if \(Object\.values\(createdStylesheet\)\.some\(.*\n/, '');
  assert.notEqual(upstream, shipped);
  assert.equal(patchThemeRefresh(version, upstream), shipped);
  assert.equal(patchThemeRefresh(version, shipped), shipped);
  assert.throws(() => patchThemeRefresh('unreviewed', shipped), Error);
  assert.throws(() => patchThemeRefresh(version, `${shipped}\n`), Error);
});
