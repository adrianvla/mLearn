import test from 'node:test';
import assert from 'node:assert/strict';
import type { LinguisticPresentation, TextColoring } from '@mlearn/contracts';
import { wordColor } from '@mlearn/ui/word-color';

const contour = (color: string | null) => ({ id: color ?? 'none', reading: 'あ', units: [{ text: 'あ', height: 1 }],
  followingHeight: null, label: 'Fixture', color, attribution: 'Fixture' });
const word = (contours: ReturnType<typeof contour>[], labels: LinguisticPresentation['labels'] = []): LinguisticPresentation =>
  ({ readings: [], labels, contours });
const pitch: TextColoring = { layers: [{ property: 'contour', weight: 1 }], knownFade: 0.5, ink: 0.4 };

test('a word takes its declared layer color as ink, faded once the learner has shown it', () => {
  // 40% of #FF0000 over #FFFFFF text.
  assert.equal(wordColor(pitch, word([contour('#ff0000')]), 'untracked', '#ffffff'), 'rgb(255, 153, 153)');
  // Shown Knowledge first fades the layer halfway to the text color, then applies the same ink.
  assert.equal(wordColor(pitch, word([contour('#ff0000')]), 'assessed_known', '#ffffff'), 'rgb(255, 204, 204)');
  // A prediction is not shown Knowledge.
  assert.equal(wordColor(pitch, word([contour('#ff0000')]), 'predicted_known', '#ffffff'), 'rgb(255, 153, 153)');
});

test('layers blend by weight and only properties a word carries count', () => {
  const both: TextColoring = { layers: [{ property: 'contour', weight: 1 }, { property: 'label:org.example:pos', weight: 1 }],
    knownFade: 0, ink: 1 };
  const label = { id: 'org.example:pos:noun', label: 'noun', color: '#0000ff', attribution: 'Fixture' };
  assert.equal(wordColor(both, word([contour('#ff0000')], [label]), 'untracked', '#000000'), 'rgb(128, 0, 128)');
  assert.equal(wordColor(both, word([], [label]), 'untracked', '#000000'), 'rgb(0, 0, 255)');
  // Properties color a word without being labels; each layer reads only its own kind.
  const byProperty: TextColoring = { layers: [{ property: 'property:org.example:pos', weight: 1 }], knownFade: 0, ink: 1 };
  assert.equal(wordColor(byProperty, { ...word([]), properties: [label] }, 'untracked', '#000000'), 'rgb(0, 0, 255)');
  assert.equal(wordColor(byProperty, word([], [label]), 'untracked', '#000000'), undefined);
  assert.equal(wordColor(both, { ...word([]), properties: [label] }, 'untracked', '#000000'), undefined);
});

test('ambiguous or absent properties leave the neutral text color', () => {
  assert.equal(wordColor(pitch, word([contour('#ff0000'), contour('#00ff00')]), 'untracked', '#ffffff'), undefined);
  assert.equal(wordColor(pitch, word([contour(null)]), 'untracked', '#ffffff'), undefined);
  assert.equal(wordColor(pitch, undefined, 'untracked', '#ffffff'), undefined);
});
