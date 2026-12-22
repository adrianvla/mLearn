import test from 'node:test';
import assert from 'node:assert/strict';
import { firstSense } from '../../apps/client/src/features/inspector/gloss';

test('the one-line gloss is the first sense without quoted usage examples', () => {
  assert.equal(firstSense('a young person of either sex; "she writes books for children"; "they\'re just kids"'),
    'a young person of either sex');
  assert.equal(firstSense('"an example first"; a meaning after it'), 'a meaning after it');
  assert.equal(firstSense('that is to say, that is, in other words'), 'that is to say, that is, in other words');
  assert.equal(firstSense('  Tokyo  '), 'Tokyo');
});
