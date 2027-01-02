import test from 'node:test';
import assert from 'node:assert/strict';
import { isOtherLanguage } from '../../packages/texts/src/format';

test('a track is in another language only if both are known and differ', () => {
  for (const [track, language] of [['ger', 'de'], ['jpn', 'ja'], ['fre', 'fr'], ['pt-BR', 'pt']] as const)
    assert.equal(isOtherLanguage(track, language), false, track);
  assert.equal(isOtherLanguage('jpn', 'en'), true);
  for (const unknown of [null, 'und', 'xx1', 'not a code']) assert.equal(isOtherLanguage(unknown, 'en'), false, String(unknown));
  assert.equal(isOtherLanguage('eng', 'x-tide'), false);
});
