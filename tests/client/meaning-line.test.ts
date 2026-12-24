import test from 'node:test';
import assert from 'node:assert/strict';
import { meaningLine, readable, shortMeanings } from '../../apps/client/src/features/linguistic/meaning';

test('all short meanings stand on one line, joined by commas', () => {
  assert.equal(meaningLine('that is to say; that is; in other words'), 'that is to say, that is, in other words');
  assert.equal(meaningLine('  Tokyo  '), 'Tokyo');
  assert.equal(meaningLine(''), '');
});

test('quoted usage examples are no meanings, unless there is nothing else', () => {
  assert.deepEqual(shortMeanings('a young person of either sex; "she writes books for children"; "they\'re just kids"'),
    ['a young person of either sex']);
  assert.deepEqual(shortMeanings('"only an example"'), ['"only an example"']);
});

test('dictionary quote markup reads as typographic quotes', () => {
  assert.equal(meaningLine("(usually followed by `to') having the necessary means or skill"),
    '(usually followed by ‘to’) having the necessary means or skill');
  assert.equal(readable("the learner's own word"), "the learner's own word");
});
