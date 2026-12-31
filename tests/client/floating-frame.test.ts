/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { floatingFrame, narrowFrame } from '../../packages/ui/src/floatingFrame';

type Box = { x: number; y: number; width: number; height: number };
const window = { width: 1280, height: 900 };
const place = (line: Box, right = window.width) => floatingFrame({ window, right, line, textScale: 1 });
const covers = (frame: ReturnType<typeof place>, line: Box) => line.x < frame.left + frame.width && line.x + line.width > frame.left
  && line.y < frame.top + frame.height && line.y + line.height > frame.top;

test('a floating panel stands at the upper left, a third of the window wide', () => {
  assert.deepEqual(place({ x: 900, y: 300, width: 30, height: 200 }), { left: 12, top: 64, width: 427, height: 792 });
});

test('it leaves the explained line uncovered wherever that stands', () => {
  const cases: [string, Box, 'left' | 'right'][] = [
    ['a subtitle across the window', { x: 0, y: 720, width: 1280, height: 60 }, 'left'],
    ['a line of a page, low', { x: 200, y: 500, width: 880, height: 30 }, 'left'],
    ['a line of a page, high', { x: 200, y: 150, width: 880, height: 30 }, 'left'],
    ['a message at the upper left', { x: 330, y: 200, width: 260, height: 40 }, 'right'],
  ];
  for (const [name, line, side] of cases) {
    const frame = place(line);
    assert.equal(covers(frame, line), false, name);
    assert.equal(frame.left === 12 ? 'left' : 'right', side, name);
    assert.ok(frame.height >= 320, `${name}: ${frame.height}`);
  }
});

test('at the right it stays beside a docked sidebar', () => {
  const frame = place({ x: 20, y: 200, width: 200, height: 40 }, 960);
  assert.equal(frame.left + frame.width, 948);
});

test('a text too tall to stand clear of still gets a readable panel, away from where its lines begin', () => {
  const frame = place({ x: 320, y: 110, width: 700, height: 690 });
  assert.deepEqual(frame, { left: 841, top: 64, width: 427, height: 792 });
});

test('a second area, such as the field the learner writes in, stays free too, and the panel only gets shorter for it', () => {
  for (const width of [1100, 1280, 1440, 1728]) for (const height of [900, 700]) {
    const window = { width, height };
    const keep = { x: 301, y: height - 132, width: width - 301, height: 132 };
    const lines: [string, Box][] = [
      ['a word high in the text', { x: 320, y: 200, width: 365, height: 60 }],
      ['a word lower down', { x: 320, y: 470, width: 700, height: 80 }],
      ['a text too tall to stand clear of', { x: 320, y: 70, width: width - 400, height: height - 220 }],
    ];
    for (const [name, line] of lines) {
      const alone = floatingFrame({ window, right: width, line, textScale: 1 });
      const frame = floatingFrame({ window, right: width, line, keep, textScale: 1 });
      const at = `${name}, ${width}x${height}`;
      assert.equal(covers(frame, keep), false, at);
      assert.ok(frame.height >= 160, `${at}: ${frame.height}`);
      assert.equal(frame.width, alone.width, at);
      if (!name.startsWith('a text')) assert.equal(covers(frame, line), false, at);
    }
  }
});

test('a second area the panel does not reach changes nothing', () => {
  const line = { x: 900, y: 300, width: 30, height: 200 };
  assert.deepEqual(floatingFrame({ window, right: window.width, line, keep: { x: 600, y: 760, width: 680, height: 140 }, textScale: 1 }), place(line));
});

test('on a narrow window the panel stands next to its line, clear of the field, and folds only while the learner writes without room', () => {
  const on = (height: number, line: Box, field: number, writing: boolean) => narrowFrame({ window: { width: 390, height }, top: 0, line,
    keep: { x: 0, y: field, width: 390, height: height - field }, writing, textScale: 1 });
  const low = { x: 20, y: 580, width: 200, height: 44 }, high = { x: 20, y: 100, width: 200, height: 44 };
  for (const writing of [true, false]) for (const line of [low, high]) {
    const frame = on(844, line, 700, writing);
    assert.equal(frame.isFolded, false);
    assert.ok(frame.height >= 200 && frame.top >= 12 && frame.top + frame.height <= 688);
    assert.equal(covers(frame, line), false);
  }
  const tight = { x: 20, y: 140, width: 200, height: 44 };
  const folded = on(508, tight, 243, true);
  assert.equal(folded.isFolded, true);
  assert.equal(covers(folded, tight), false);
  assert.ok(folded.top + folded.height <= 231);
  const whole = on(508, tight, 243, false);
  assert.deepEqual([whole.isFolded, whole.top, whole.height], [false, 12, 219]);
});

test('the folded panel leaves the header of the source free as well, wherever the line stands between it and the field', () => {
  const headerEnd = 64, field = { x: 0, y: 243, width: 390, height: 265 };
  for (let y = headerEnd; y + 44 <= field.y; y += 1) {
    const line = { x: 20, y, width: 200, height: 44 };
    const frame = narrowFrame({ window: { width: 390, height: 508 }, top: 0, headerEnd, line, keep: field, writing: true, textScale: 1 });
    assert.equal(frame.isFolded, true);
    assert.ok(frame.top >= headerEnd && !covers(frame, line) && frame.top + frame.height <= field.y, `a line at ${y}: ${frame.top}`);
  }
});
