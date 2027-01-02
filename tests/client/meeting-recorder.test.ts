import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { ScaffoldKind } from '@mlearn/contracts';
import { MeetingRecorder, type LookUp, type PreparedMeeting, type MetText } from '../../apps/client/src/features/meeting/recorder';
import { candidatesOf } from '@mlearn/runtime-client';

const word = (start: number, ...scaffolds: ScaffoldKind[]) => ({ scaffolds, token: {
    start, end: start + 1, text: 'x', content: { kind: 'word' as const, candidates: [{ item: `item-${start}`, seen: [], link: null }] } } });
const text = (id: string, words = [word(0)]): MetText => ({ packageId: 'package', environment: 'watch',
    source: { id, revision: '1' }, played: [1000, 2000], words });
const look = ({ words, ...text }: MetText, start = 0): LookUp => ({ ...text, word: words.find(({ token }) => token.start === start) ?? word(start) });
function recorder() {
    const sent: PreparedMeeting[] = [];
    const kept: (PreparedMeeting & { command: string })[] = [];
    const ended: string[] = [];
    const clock = { now: 10_000 };
    let next = 0;
    let due: (() => void) | undefined;
    const value = new MeetingRecorder((meeting, before, over) => {
        const command = before ?? `command-${++next}`;
        if (over) { sent.push(meeting); ended.push(command); } else kept.push({ ...meeting, command });
        return command;
    }, () => clock.now, run => { due = run; });
    const pass = (ms: number) => { clock.now += ms; const run = due; due = undefined; run?.(); };
    return { sent, kept, ended, clock, pass, value };
}

test('a word without an entry is never met, because nothing could be remembered about it', () => {
    const { sent, clock, value } = recorder();
    const unknown = { scaffolds: [], token: { start: 2, end: 3, text: 'y', content: { kind: 'no_entry' as const } } };
    value.show([{ ...text('a'), words: [word(0), unknown] }]);
    clock.now += 2_000;
    value.show([text('b')]);
    assert.deepEqual(sent[0]?.things.map(thing => thing.place), [[0, 1]]);
});

test('looking up a word without an entry is no meeting, in a text that is in view or not', () => {
    const { sent, kept, value, pass } = recorder();
    const unknown = { scaffolds: [], token: { start: 2, end: 3, text: 'y', content: { kind: 'no_entry' as const } } };
    const { words: _, ...shown } = text('a');
    value.opened({ ...shown, word: unknown })();
    pass(2_000);
    assert.deepEqual([sent, kept], [[], []]);
});

test('a text is one meeting with every word that came into view and what was done meanwhile', () => {
    const { sent, clock, value } = recorder();
    value.show([text('a', [])]);
    clock.now += 400;
    value.show([text('a', [word(4), word(2)])]);
    clock.now += 400;
    value.show([text('a', [word(4, 'sound_above'), word(6)])]);
    value.opened(look(text('a', [word(4)]), 4));
    value.replayed([500, 1800]);
    value.replayed([100, 500]);
    assert.equal(sent.length, 0);
    clock.now += 200;
    value.show([text('b')]);
    assert.equal(sent.length, 1);
    const [meeting] = sent;
    assert.deepEqual([meeting.began, meeting.shownMs, meeting.played], [10_000, 1000, [1000, 2000]]);
    assert.deepEqual(meeting.things.map(met => [met.place[0], met.scaffolds]), [[2, []], [4, ['sound_above']], [6, []]]);
    assert.deepEqual(meeting.acts, [{ open: { ms: 800, entry: 1 } }, { replay: { ms: 800, source: [100, 1800] } }]);
});
test('a meeting says in which writing its text was drawn, also if the system says later that it could', () => {
    const { sent, kept, clock, pass, value } = recorder();
    value.show([{ ...text('a'), look: 'zh-Hant' }]);
    pass(1000);
    assert.equal('writing' in kept[0], false);
    value.show([{ ...text('a'), look: 'zh-Hant', writing: 'zh-Hant' }]);
    pass(1000);
    assert.equal(kept.at(-1)?.writing, 'zh-Hant');
    clock.now += 100;
    value.show([]);
    assert.equal(sent[0].writing, 'zh-Hant');
});
test('a text that was drawn in other shapes for a while is one meeting that claims no writing', () => {
    const { sent, kept, ended, clock, pass, value } = recorder();
    const right = { ...text('a'), look: 'zh-Hant', writing: 'zh-Hant' };
    value.show([text('a')]);
    pass(8000);
    value.show([right]);
    value.opened(look(right));
    clock.now += 2000;
    value.show([]);
    assert.deepEqual(sent.map(meeting => [meeting.shownMs, 'writing' in meeting]), [[10_000, false]]);
    assert.deepEqual(new Set([...kept.map(meeting => meeting.command), ...ended]), new Set(['command-1']));

    value.show([right]);
    pass(1000);
    assert.equal(kept.at(-1)?.writing, 'zh-Hant');
    value.show([text('a')]);
    value.show([right]);
    value.show([]);
    assert.equal('writing' in sent[1], false, 'nor after its language was forgotten for a moment');
});
test('a text whose look is known before it could be met counts from then on', () => {
    const { sent, clock, value } = recorder();
    value.show([text('a')]);
    clock.now += 300;
    value.show([{ ...text('a'), look: 'zh-Hant', writing: 'zh-Hant' }]);
    clock.now += 1000;
    value.show([]);
    assert.deepEqual(sent.map(meeting => [meeting.began, meeting.shownMs, meeting.writing]), [[10_300, 1000, 'zh-Hant']]);
});
test('a text that only flew past or has no words is not met', () => {
    const { sent, clock, value } = recorder();
    value.show([text('a')]);
    clock.now += 499;
    value.show([text('b', [])]);
    clock.now += 5000;
    value.show([]);
    assert.equal(sent.length, 0);
});
test('a look-up in a text that is not in view is a meeting of its own', () => {
    const { sent, value } = recorder();
    value.opened(look(text('old', [word(0), word(3)]), 3));
    assert.deepEqual(sent.map(meeting => [meeting.source.id, meeting.things.length, meeting.acts]),
        [['old', 1, [{ open: { ms: 0, entry: 0 } }]]]);
});
test('the time in the background does not count, and a replay between two texts belongs to the next one', () => {
    const { sent, clock, value } = recorder();
    value.show([text('a')]);
    clock.now += 1000;
    value.pause();
    clock.now += 60_000;
    value.resume();
    clock.now += 700;
    value.show([]);
    assert.deepEqual(sent.map(meeting => meeting.shownMs), [1000, 700]);
    value.replayed([0, 900]);
    value.show([text('b')]);
    value.show([]);
    assert.deepEqual(sent.at(-1)?.acts, [{ replay: { ms: 0, source: [0, 900] } }]);
});
test('a very long text becomes several meetings and keeps each look-up with its word', () => {
    const { sent, clock, value } = recorder();
    const long = text('a', Array.from({ length: 1030 }, (_, index) => word(index)));
    value.show([long]);
    value.opened(look(long, 1026));
    clock.now += 1000;
    value.show([]);
    assert.deepEqual(sent.map(meeting => [meeting.things.length, meeting.acts]), [[1024, []], [6, [{ open: { ms: 0, entry: 2 } }]]]);
});
test('a text that stays in view is kept as far as it went, and ends under the same name', () => {
    const { sent, kept, ended, pass, value } = recorder();
    value.show([text('a')]);
    assert.equal(kept.length, 0);
    pass(500);
    assert.deepEqual(kept.map(meeting => meeting.things.length), [1]);
    value.show([text('a')]);
    pass(500);
    assert.equal(kept.length, 1, 'nothing new came into view');
    value.show([text('a', [word(2)])]);
    value.opened(look(text('a', [word(2)]), 2));
    assert.deepEqual([kept.at(-1)?.things.length, kept.at(-1)?.acts], [2, [{ open: { ms: 1000, entry: 1 } }]]);
    value.pause();
    assert.equal(sent.length, 1);
    assert.deepEqual(new Set([...kept.map(meeting => meeting.command), ...ended]), new Set(['command-1']));
    value.resume();
    pass(500);
    assert.equal(kept.at(-1)?.command, 'command-2');
});
test('a word says where it was opened and which help has stood around it, also after its text left', () => {
    const { value } = recorder();
    const translated = word(0, 'meaning_beside');
    value.show([text('a', [translated])]);
    const openedAt = value.opened(look(text('a')));
    const thing = { place: [0, 1], candidates: candidatesOf(word(0).token), scaffolds: ['meaning_beside'] };
    assert.deepEqual(openedAt(), { environment: 'watch', thing });
    value.show([text('a', [word(0, 'sound_above')])]);
    value.show([]);
    assert.deepEqual(openedAt(), { environment: 'watch', thing: { ...thing, scaffolds: ['meaning_beside', 'sound_above'] } });
});
test('a word opened from a card that shows its meaning is met with that help', () => {
    const { sent, value } = recorder();
    const card = { ...look(text('old')), word: word(0, 'meaning_beside') };
    assert.deepEqual(value.opened(card)().thing.scaffolds, ['meaning_beside']);
    value.show([text('a')]);
    value.opened({ ...card, source: text('a').source });
    value.show([]);
    assert.deepEqual(sent.map(meeting => meeting.things.map(met => met.scaffolds)), [[['meaning_beside']], [['meaning_beside']]]);
});
