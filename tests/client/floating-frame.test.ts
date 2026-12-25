/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { floatingFrame } from '../../packages/ui/src/floatingFrame';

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
