/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { showsFocusRing } from '../../packages/ui/src/primitives/InteractionState';

const focusOn = (visible: boolean) => ({ target: { matches: (selector: string) => selector === ':focus-visible' && visible } });

test('keyboard focus draws the ring and pointer focus does not', () => {
  assert.equal(showsFocusRing(focusOn(true)), true);
  assert.equal(showsFocusRing(focusOn(false)), false);
});

test('the target is read from the native event too', () => {
  assert.equal(showsFocusRing({ nativeEvent: focusOn(false) }), false);
});

test('a platform without focus-visible keeps every focus', () => {
  assert.equal(showsFocusRing({ target: {} }), true);
  assert.equal(showsFocusRing(undefined), true);
});
