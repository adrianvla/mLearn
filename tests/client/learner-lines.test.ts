import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { LearningLine, LinkChance } from '@mlearn/contracts';
import { worded } from '@mlearn/texts';
import { chanceLine } from '../../apps/client/src/features/learner/chance';
import { learningChange, learningLines } from '../../apps/client/src/features/learner/learning';

const DAY = 86_400_000;
// Noon where the test runs: what is told in days of the calendar stays on its day.
const now = new Date(2026, 11, 26, 12).getTime();
const chance = (change: Partial<LinkChance>): LinkChance => ({ link: 'x:word/sense>end', manages: 0.9, between: [0.8, 0.95], basis: 'answers',
    answers: 60, misses: 25, last: { at: now - 3 * DAY, got: 'right', said: false }, through: [], ...change });
const said = (change: Partial<LinkChance>) => worded('en', chanceLine(chance(change), now), now).text;

test('the reason is what carries the chance: the last answer, and the misses only where they explain a low one', () => {
    assert.equal(said({}), 'You’d know it about 9 in 10 times: you had it right 3 days ago');
    assert.match(said({ last: { at: now - 5, got: 'wrong', said: false } }), /9 in 10 times: mostly right, but missed today$/);
    assert.match(said({ manages: 0.2, last: { at: now - DAY, got: 'wrong', said: false } }), /2 in 10 times: you missed it yesterday$/);
    assert.match(said({ manages: 0.3, last: { at: now - 200 * DAY, got: 'right', said: false } }), /3 in 10 times: you had it right 6 months ago$/);
    assert.match(said({ manages: 0.3, answers: 4, misses: 3 }), /3 in 10 times: 3 of 4 missed$/);
    assert.match(said({ last: undefined }), /60 answers$/);
    // The learner’s own word is no answer, however the chance counts it.
    assert.match(said({ manages: 0.98, answers: 1, misses: 0, last: { at: now, got: 'right', said: true } }), /nearly always: you said so today$/);
});
test('an answer that was only just right, or right in part, is called neither right nor missed', () => {
    const today = (got: 'shaky' | 'part', change: Partial<LinkChance> = {}) => said({ answers: 1, misses: 0, last: { at: now, got, said: false }, ...change });
    assert.match(today('shaky'), /: you only just had it right today$/);
    assert.match(today('part', { misses: 0.5 }), /: you had part of it right today$/);
    // Older misses do not turn it into one.
    assert.match(today('shaky', { answers: 3, misses: 2 }), /: you only just had it right today$/);
});
test('a miss that the chance leaves out, because its answer was just shown, still makes nothing mostly right', () => {
    const missed = { misses: 0, last: { at: now - 60_000, got: 'wrong' as const, said: false } };
    for (const answers of [0, 1]) {
        assert.equal(said({ ...missed, answers }), 'You missed it today, and the answer is still fresh');
        assert.match(said({ ...missed, answers, manages: 0.3 }), /3 in 10 times: you missed it today$/);
    }
    assert.match(said({ ...missed, answers: 5 }), /: mostly right, but missed today$/);
});
test('the line never claims more than is known', () => {
    assert.match(said({ basis: 'usual', answers: 0, misses: 0, last: undefined }), /not asked yet/);
    assert.doesNotMatch(said({ between: [0.01, 0.99] }), /in 10/);
});
test('a word that was asked but never recalled is not called one that was not asked', () => {
    const none = { answers: 0, misses: 0, last: undefined };
    assert.match(said({ ...none, basis: 'worked_out' }), /: asked, but worked out each time, so what is usual for you$/);
    assert.match(said({ ...none, basis: 'unproven' }), /: asked, but not yet recalled without help, so what is usual for you$/);
});
test('while a miss is so fresh that its answer carries the chance, that is said and no frequency', () => {
    const missed = { answers: 1, misses: 1, last: { at: now - 60_000, got: 'wrong' as const, said: false } };
    assert.equal(said({ ...missed, manages: 0.99 }), 'You missed it today, and the answer is still fresh');
    assert.equal(said({ ...missed, manages: 0.7, last: { ...missed.last, at: now - DAY } }), 'You missed it yesterday, and the answer is still fresh');
    assert.equal(said({ ...missed, manages: 0.6, last: { ...missed.last, at: now - 5 * DAY } }), 'You’d know it about 6 in 10 times: you missed it 5 days ago');
    // The learner's own word shows no answer.
    assert.match(said({ ...missed, manages: 0.9, last: { ...missed.last, said: true } }), /: you said you don’t know it today$/);
});
test('what a word could be worked out from stands apart from the chance', () => {
    const helped = worded('en', chanceLine(chance({}), now, ['walk']), now).text;
    assert.ok(helped.startsWith(said({})) && helped.endsWith('worked out from walk'));
});

const line = (value: number, error: number, before: LearningLine['before'], tooLittle = false): LearningLine =>
    ({ about: 'holds', packageId: null, label: null, now: { value, error }, before, tooLittle });

test('a change is only named when it is larger than the doubt', () => {
    // What is older than a year says nothing about how it is going.
    const before = [{ at: now - 900 * DAY, value: 3, error: 0.1 }, { at: now - 200 * DAY, value: 0, error: 0.2 }];
    const [sure, unsure] = [learningChange(line(1, 0.2, before), now), learningChange(line(0.3, 0.2, before), now)];
    assert.match(worded('en', sure.line).text, /7 in 10.*more than in June 2026/);
    assert.match(worded('en', unsure.line).text, /No clear change/);
    assert.deepEqual(sure.points.map(point => [point.at, Math.round(point.value * 100)]), [[now - 200 * DAY, 50], [now, 73]]);
    assert.ok(sure.points.every(point => point.low < point.value && point.value < point.high));
});
test('only what has enough data is shown: the average first, then the surest kind of question', () => {
    const kind = (label: string | null, packageId: string | null, error: number, tooLittle = false): LearningLine =>
        ({ ...line(0, error, [], tooLittle), label, packageId });
    const report = { pause: null, lines: [kind('Speaking', 'x', 0.7, true), kind('Listening', 'x', 0.4), kind('Meaning', 'x', 0.2),
        kind('Meaning', 'y', 0.1), kind(null, null, 0.5), { ...kind('Meaning', 'x', 0.1), about: 'known_before' as const }] };
    const shown = (packageId: string | null) => learningLines(report, packageId).map(item => [item.packageId, item.label]);
    assert.deepEqual(shown('x'), [[null, null], ['x', 'Meaning'], ['x', 'Listening']]);
    assert.deepEqual(shown(null).at(1), ['y', 'Meaning']);
    assert.deepEqual(learningLines({ pause: null, lines: [kind('Speaking', 'x', 0.7, true)] }, null), []);
});
