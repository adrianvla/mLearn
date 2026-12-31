import test from 'node:test';
import assert from 'node:assert/strict';
import type { LinguisticPresentation, TextColoring } from '@mlearn/contracts';
import { worded } from '@mlearn/texts';
import { spokenState } from '@mlearn/ui/spoken-word';
import { wordColor } from '@mlearn/ui/word-color';

const contour = (color: string | null) => ({ id: color ?? 'none', reading: 'あ', units: [{ text: 'あ', height: 1 }],
  followingHeight: null, label: 'Fixture', color, attribution: 'Fixture' });
const word = (contours: ReturnType<typeof contour>[], labels: LinguisticPresentation['labels'] = []): LinguisticPresentation =>
  ({ readings: [], labels, contours });
const onBlack = { text: '#ffffff', page: '#000000' };
const onWhite = { text: '#000000', page: '#ffffff' };
const pitch: TextColoring = { layers: [{ property: 'contour', weight: 1 }], knownFade: 0.5, ink: 0.4 };

test('a word takes its declared layer color as ink, faded once the learner has shown it', () => {
  // 40% of #FF0000 over #FFFFFF text.
  assert.equal(wordColor(pitch, word([contour('#ff0000')]), 'untracked', onBlack), 'rgb(255, 153, 153)');
  // Known first fades the layer halfway to the text color, then applies the same ink, whoever it comes from.
  for (const status of ['known', 'inferred_known'])
    assert.equal(wordColor(pitch, word([contour('#ff0000')]), status, onBlack), 'rgb(255, 204, 204)');
  for (const status of ['unknown', 'inferred_unknown'])
    assert.equal(wordColor(pitch, word([contour('#ff0000')]), status, onBlack), 'rgb(255, 153, 153)');
});

test('layers blend by weight and only properties a word carries count', () => {
  const both: TextColoring = { layers: [{ property: 'contour', weight: 1 }, { property: 'label:org.example:pos', weight: 1 }],
    knownFade: 0, ink: 1 };
  const label = { id: 'org.example:pos:noun', label: 'noun', color: '#0000ff', attribution: 'Fixture' };
  assert.equal(wordColor(both, word([contour('#ff0000')], [label]), 'untracked', onWhite), 'rgb(128, 0, 128)');
  assert.equal(wordColor(both, word([], [label]), 'untracked', onWhite), 'rgb(0, 0, 255)');
  // Properties color a word without being labels; each layer reads only its own kind.
  const byProperty: TextColoring = { layers: [{ property: 'property:org.example:pos', weight: 1 }], knownFade: 0, ink: 1 };
  assert.equal(wordColor(byProperty, { ...word([]), properties: [label] }, 'untracked', onWhite), 'rgb(0, 0, 255)');
  assert.equal(wordColor(byProperty, word([], [label]), 'untracked', onWhite), undefined);
  assert.equal(wordColor(both, { ...word([]), properties: [label] }, 'untracked', onWhite), undefined);
});

test('ambiguous or absent properties leave the neutral text color', () => {
  assert.equal(wordColor(pitch, word([contour('#ff0000'), contour('#00ff00')]), 'untracked', onBlack), undefined);
  assert.equal(wordColor(pitch, word([contour(null)]), 'untracked', onBlack), undefined);
  assert.equal(wordColor(pitch, undefined, 'untracked', onBlack), undefined);
});

test('a coloured word keeps 4.5:1 against its surface by moving toward the neutral ink', () => {
  const full: TextColoring = { layers: [{ property: 'contour', weight: 1 }], knownFade: 0, ink: 1 };
  // Pale green on the light page reads at about 1.6:1 at full ink.
  const color = wordColor(full, word([contour('#7fd36b')]), 'untracked', { text: '#111418', page: '#f3f5f7' });
  const [red, green, blue] = color!.match(/\d+/g)!.map(Number);
  const lum = (c: number) => { const v = c / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const l = 0.2126 * lum(red) + 0.7152 * lum(green) + 0.0722 * lum(blue);
  const page = 0.2126 * lum(0xf3) + 0.7152 * lum(0xf5) + 0.0722 * lum(0xf7);
  assert.ok((page + 0.05) / (l + 0.05) >= 4.5, color);
  // Still the word's hue, not the neutral ink.
  assert.ok(green > red && green > blue, color);
  // A colour that already reads is left alone.
  assert.equal(wordColor(full, word([contour('#0000ff')]), 'untracked', onWhite), 'rgb(0, 0, 255)');
});

test('a screen reader hears where a state comes from, as the screen shows it', () => {
  assert.deepEqual(['known', 'inferred_known', 'unknown', 'inferred_unknown', 'untracked', 'mixed', 'unresolved', 'unavailable'].map(state => worded('en', spokenState(state)).text),
    ['known', 'known?', 'unknown', 'unknown?', 'untracked', 'mixed', 'unresolved', 'unavailable']);
});
