/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { shortPartOfSpeech } from '../../apps/client/src/features/inspector/partOfSpeech';

test('dictionary abbreviations and qualified labels read as plain words', () => {
  assert.equal(shortPartOfSpeech('n.'), 'noun');
  assert.equal(shortPartOfSpeech('adj'), 'adjective');
  assert.equal(shortPartOfSpeech('noun (common)'), 'noun');
  assert.equal(shortPartOfSpeech('V.'), 'verb');
});

test('a label the package supplied in words, or one the table does not know, passes through', () => {
  assert.equal(shortPartOfSpeech('adverb'), 'adverb');
  assert.equal(shortPartOfSpeech('godan verb'), 'godan verb');
});
