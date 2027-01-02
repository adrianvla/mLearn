/// <reference types="node" />
import assert from 'node:assert/strict';
import test from 'node:test';
import type { AskedPart } from '@mlearn/contracts';
import { worded } from '@mlearn/texts';
import { toggled, initialRating, keptLabels, learningKeyAllowed, rateAll, ratePart, ratingActions, ratingGrade, ratingKey } from '../../apps/client/src/features/review/rating';

const parts: AskedPart[] = [
  { id: 'reading', label: 'Reading', mnemonic: 'r', link: 'word>reading', ability: null },
  { id: 'meaning', label: 'Meaning', mnemonic: 'm', link: 'word>meaning', ability: null },
  { id: 'pitch', label: 'Pitch', mnemonic: 'p', link: 'word>pitch', ability: null },
];
test('collapsed digits submit compatible rows and Easy remains fluent evidence', () => {
  for (const action of ratingActions) {
    const result = ratingKey(parts, initialRating(), action.key, 10, true);
    assert.deepEqual(result.grades, parts.map(part => ({
      partId: part.id, quality: action.quality, easy: action.easy, way: 'worked_out',
    })));
  }
});
test('expanded double-key All preserves explicit mixed and untested exceptions', () => {
  let state = initialRating(true);
  const missed = ratingKey(parts, state, '1', 10, false);
  assert.equal(missed.grades, null);
  const reading = ratingKey(parts, missed.state, 'r', 11, false);
  assert.equal(reading.grades, null);
  state = ratePart(parts, reading.state, { partId: 'pitch', quality: null, easy: false, way: 'remembered' }).state;
  const armed = ratingKey(parts, state, '4', 20, false);
  assert.equal(armed.grades, null);
  const result = ratingKey(parts, armed.state, '4', 21, false);
  assert.deepEqual(result.grades, [
    { partId: 'reading', quality: 'missed', easy: false, way: 'remembered' },
    { partId: 'meaning', quality: 'fluent', easy: true, way: 'remembered' },
    { partId: 'pitch', quality: null, easy: false, way: 'remembered' },
  ]);
});
test('explicit row actions submit once all parts have an intentional outcome', () => {
  let state = initialRating(true);
  for (const [index, part] of parts.entries()) {
    const result = ratePart(parts, state, ratingGrade(part.id, ratingActions[2], 'remembered'));
    assert.equal(result.grades?.length ?? 0, index === parts.length - 1 ? parts.length : 0);
    state = result.state;
  }
});
test('closing Adjust drops what was chosen in it, so that no grade counts that nobody sees', () => {
  let state = initialRating(true);
  state = ratePart(parts, state, ratingGrade('reading', ratingActions[0], 'remembered')).state;
  state = ratePart(parts, state, { partId: 'pitch', quality: null, easy: false, way: 'remembered' }).state;
  const fluent = parts.map(part => ratingGrade(part.id, ratingActions[2], 'remembered'));
  for (const closed of [toggled(state), ratingKey(parts, state, 'Escape', 20, false).state]) {
    assert.equal(closed.expanded, false);
    assert.deepEqual(rateAll(parts, closed, ratingActions[2], 'remembered'), fluent);
    assert.deepEqual(ratingKey(parts, closed, '3', 30, false).grades, fluent);
  }
});
test('a corrected answer shows its grades in the order of its parts, and one other choice changes only that part', () => {
  const kept = [ratingGrade('reading', ratingActions[2], 'remembered'), ratingGrade('meaning', ratingActions[0], 'worked_out'), { partId: 'pitch', quality: null, easy: false, way: 'remembered' as const }];
  const words = (grades: typeof kept) => keptLabels(parts, grades).map(label => worded('en', label).text);
  assert.deepEqual(words(kept), ['Fluent', 'Missed', 'Skip']);
  assert.deepEqual(words(parts.map(part => ratingGrade(part.id, ratingActions[3], 'remembered'))), ['Easy']);
  assert.deepEqual(words(parts.map(part => ({ partId: part.id, quality: null, easy: false, way: 'remembered' as const }))), []);
  const open = toggled(initialRating(false, kept));
  assert.deepEqual(ratePart(parts, open, ratingGrade('meaning', ratingActions[3], 'remembered')).grades, [kept[0], ratingGrade('meaning', ratingActions[3], 'remembered'), kept[2]]);
  // One grade for all means all, whatever was there before.
  assert.deepEqual(rateAll(parts, open, ratingActions[3], 'remembered'), parts.map(part => ratingGrade(part.id, ratingActions[3], 'remembered')));
});
test('expired chord cannot rate a row or act as a double-key All', () => {
  const armed = ratingKey(parts, initialRating(true), '2', 10, false);
  assert.equal(ratingKey(parts, armed.state, 'm', 1511, false).handled, false);
  const expiredDigit = ratingKey(parts, armed.state, '2', 1511, false);
  assert.equal(expiredDigit.grades, null);
  assert.deepEqual(expiredDigit.state.pending, { key: '2', at: 1511 });
});
test('Escape clears pending before collapsing and duplicate package mnemonics never guess', () => {
  const armed = ratingKey(parts, initialRating(true), '3', 10, false);
  const cleared = ratingKey(parts, armed.state, 'Escape', 20, false);
  assert.equal(cleared.state.expanded, true);
  assert.equal(cleared.state.pending, null);
  assert.equal(ratingKey(parts, cleared.state, 'Escape', 21, false).state.expanded, false);
  const duplicates = parts.map(part => ({ ...part, mnemonic: 'r' }));
  assert.equal(ratingKey(duplicates, armed.state, 'r', 22, false).handled, false);
});
test('expanded All applies only to admitted parts; supplied and unknown rows cannot appear', () => {
  const state = ratePart(parts, initialRating(true), ratingGrade('not-admitted', ratingActions[0], 'remembered')).state;
  assert.deepEqual(rateAll(parts, state, ratingActions[2], 'remembered').map(grade => grade.partId), parts.map(part => part.id));
});
test('learning input suppresses composition, repeat, editable, selection, modal and modified contexts independently', () => {
  const allowed = { repeat: false, composing: false, prevented: false, editable: false, selected: false, modal: false, modified: false };
  assert.equal(learningKeyAllowed(allowed), true);
  for (const name of Object.keys(allowed)) assert.equal(learningKeyAllowed({ ...allowed, [name]: true }), false, name);
});
