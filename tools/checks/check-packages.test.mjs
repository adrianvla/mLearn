import test from 'node:test';
import assert from 'node:assert/strict';
import { classify } from '../check-packages.mjs';

const root = { path: 'Cargo.toml', text: '[workspace]\nmembers = ["crates/core"]\n' };
const core = { path: 'crates/core/Cargo.toml', text: '[package]\nname = "core"\n' };
const own = { path: 'language-plugins/own/Cargo.toml', text: '[package]\nname = "own"\n\n[workspace]\n' };

test('a package with a workspace of its own is found and counts as covered', () => {
  assert.deepEqual(classify([root, core, own], [core.path, own.path]), { separate: [own.path], uncovered: [] });
});

test('a package that no workspace covers is named', () => {
  const stray = { path: 'crates/stray/Cargo.toml', text: '[package]\nname = "stray"\n' };
  assert.deepEqual(classify([root, core, stray], [core.path]).uncovered, [stray.path]);
});
