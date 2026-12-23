import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MeetingRecorder, type PreparedMeeting, type Scene } from '../../apps/client/src/features/meeting/recorder';

const word = (start: number, soundShown = false) => ({ soundShown, meaningShown: false, token: {
    start, end: start + 1, text: 'x', candidates: [{ item: `item-${start}`, seen: [], link: null }] } });
const scene = (id: string, words = [word(0)]): Scene => ({ packageId: 'package', at: 'watch',
    source: { id, revision: '1' }, played: [1000, 2000], words });
function recorder() {
    const sent: PreparedMeeting[] = [];
    const clock = { now: 10_000 };
    return { sent, clock, value: new MeetingRecorder(meeting => sent.push(meeting), () => clock.now) };
}

test('a text is one meeting with every word that came into view and what was done meanwhile', () => {
    const { sent, clock, value } = recorder();
    value.show([scene('a', [])]);
    clock.now += 400;
    value.show([scene('a', [word(4), word(2)])]);
    clock.now += 400;
    value.show([scene('a', [word(4, true), word(6)])]);
    value.opened({ ...scene('a', [word(4)]), start: 4 });
    value.replayed([500, 1800]);
    value.replayed([100, 500]);
    assert.equal(sent.length, 0);
    clock.now += 200;
    value.show([scene('b')]);
    assert.equal(sent.length, 1);
    const [meeting] = sent;
    assert.deepEqual([meeting.began, meeting.shownMs, meeting.played], [10_000, 1000, [1000, 2000]]);
    assert.deepEqual(meeting.things.map(met => [met.place[0], met.soundShown]), [[2, false], [4, true], [6, false]]);
    assert.deepEqual(meeting.acts, [{ open: { ms: 800, entry: 1 } }, { replay: { ms: 800, source: [100, 1800] } }]);
});
test('a text that only flew past or has no words is not met', () => {
    const { sent, clock, value } = recorder();
    value.show([scene('a')]);
    clock.now += 499;
    value.show([scene('b', [])]);
    clock.now += 5000;
    value.show([]);
    assert.equal(sent.length, 0);
});
test('a look-up in a text that is not in view is a meeting of its own', () => {
    const { sent, value } = recorder();
    value.opened({ ...scene('old', [word(0), word(3)]), start: 3 });
    assert.deepEqual(sent.map(meeting => [meeting.source.id, meeting.things.length, meeting.acts]),
        [['old', 1, [{ open: { ms: 0, entry: 0 } }]]]);
});
test('the time in the background does not count, and a replay between two texts belongs to the next one', () => {
    const { sent, clock, value } = recorder();
    value.show([scene('a')]);
    clock.now += 1000;
    value.pause();
    clock.now += 60_000;
    value.resume();
    clock.now += 700;
    value.show([]);
    assert.deepEqual(sent.map(meeting => meeting.shownMs), [1000, 700]);
    value.replayed([0, 900]);
    value.show([scene('b')]);
    value.show([]);
    assert.deepEqual(sent.at(-1)?.acts, [{ replay: { ms: 0, source: [0, 900] } }]);
});
test('a very long text becomes several meetings and keeps each look-up with its word', () => {
    const { sent, clock, value } = recorder();
    const long = scene('a', Array.from({ length: 1030 }, (_, index) => word(index)));
    value.show([long]);
    value.opened({ ...long, start: 1026 });
    clock.now += 1000;
    value.show([]);
    assert.deepEqual(sent.map(meeting => [meeting.things.length, meeting.acts]), [[1024, []], [6, [{ open: { ms: 0, entry: 2 } }]]]);
});
