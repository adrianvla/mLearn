import test from 'node:test';
import assert from 'node:assert/strict';
import { meaningLine } from '../../apps/client/src/features/linguistic/meaning';

test('all that says a meaning stands on one line, and a semicolon in a text belongs to it', () => {
  assert.equal(meaningLine(['that is to say', 'that is', 'in other words']), 'that is to say, that is, in other words');
  assert.equal(meaningLine(['to scoop up (and remove; sand, earth, etc.)']), 'to scoop up (and remove; sand, earth, etc.)');
  assert.equal(meaningLine([]), '');
});
