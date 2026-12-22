import test from 'node:test';
import assert from 'node:assert/strict';
import { firstSense, glossParts, readable } from '../../apps/client/src/features/inspector/gloss';

test('the one-line gloss is the first sense without quoted usage examples', () => {
  assert.equal(firstSense('a young person of either sex; "she writes books for children"; "they\'re just kids"'),
    'a young person of either sex');
  assert.equal(firstSense('"an example first"; a meaning after it'), 'a meaning after it');
  assert.equal(firstSense('that is to say, that is, in other words'), 'that is to say, that is, in other words');
  assert.equal(firstSense('  Tokyo  '), 'Tokyo');
});

test('dictionary quote markup reads as typographic quotes', () => {
  assert.equal(firstSense("(usually followed by `to') having the necessary means or skill"),
    '(usually followed by ‘to’) having the necessary means or skill');
  assert.deepEqual(glossParts("(often followed by `of') full; \"a cup full of water\""),
    { meaning: '(often followed by ‘of’) full', examples: ['"a cup full of water"'] });
  assert.equal(readable("used with `as'"), 'used with ‘as’');
  assert.equal(readable("the learner's own word"), "the learner's own word");
});

test('the full gloss keeps the meaning apart from the inline usage examples', () => {
  assert.deepEqual(glossParts('limited or below average in number; "a little dining room"; "a small car"'),
    { meaning: 'limited or below average in number', examples: ['"a little dining room"', '"a small car"'] });
  assert.deepEqual(glossParts('a bridge; a structure that spans a gap'),
    { meaning: 'a bridge; a structure that spans a gap', examples: [] });
  assert.deepEqual(glossParts('"only an example"'), { meaning: '"only an example"', examples: [] });
});
