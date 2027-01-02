/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import type { DocumentBlock, DocumentWindow } from '@mlearn/contracts';
import { byteLength, byteSlice, documentSegments, joinWindow, sliceSegments } from '../../apps/client/src/features/reader/documentFlow';
import { piecesBetween, sheetFor, stretchFrom, stretchTo } from '../../apps/client/src/features/reader/pageFlow';

const block = (id: string, text: string, resource = 'one'): DocumentBlock =>
  ({ resource, id, kind: 'p', text, readings: [], image: null, page: null, writingMode: null });
const textOf = (pieces: ReturnType<typeof stretchFrom>['pieces']) => pieces.map(piece => byteSlice(piece.block.text, piece.start, piece.end)).join('');

test('a stretch of text begins and ends anywhere in it, and never passes the end of a chapter', () => {
  const blocks = [block('a', '小さな舟が港を出た。'.repeat(20)), block('b', 'short'), block('c', 'next', 'two')];
  const whole = stretchFrom(blocks, { index: 0, offset: 0 }, 10, 1000, false);
  assert.equal(whole.edge, 'chapter');
  assert.equal(textOf(whole.pieces), blocks[0].text + 'short');
  const some = stretchFrom(blocks, { index: 0, offset: byteLength('小さな') }, 10, 3, false);
  assert.equal(some.edge, 'enough');
  assert.equal(textOf(some.pieces), blocks[0].text.slice(3, 33));
  assert.equal(stretchFrom(blocks, { index: 2, offset: 0 }, 10, 5, true).edge, 'loaded');
  assert.equal(stretchFrom(blocks, { index: 2, offset: 0 }, 10, 5, false).edge, 'book');

  const back = stretchTo(blocks, { index: 0, offset: byteLength(blocks[0].text.slice(0, 50)) }, 10, 2, false);
  assert.equal(textOf(back.pieces), blocks[0].text.slice(30, 50));
  // Before the first passage of a chapter lies the end of the one before it.
  const chapter = stretchTo(blocks, { index: 2, offset: 0 }, 10, 1000, true);
  assert.equal(textOf(chapter.pieces), blocks[0].text + 'short');
  assert.equal(chapter.edge, 'loaded');
});

test('a page ends inside a passage or before it', () => {
  const blocks = [block('a', 'first'), block('b', 'second')];
  const { pieces } = stretchFrom(blocks, { index: 0, offset: 2 }, 10, 100, false);
  const until = (blockId: string, offset: number) => textOf(piecesBetween(pieces, { parserRevision: '', resource: 'one', blockId, offset }));
  assert.equal(until('b', 3), 'rstsec');
  assert.equal(until('b', 0), 'rst');
  assert.equal(until('a', 4), 'rs');
});

test('a word that a page end goes through keeps what it is and loses only its place in one piece', () => {
  const passage = { ...block('a', '東京へ'), readings: [{ start: 0, end: 6, text: 'とうきょう' }] };
  const token = { start: 0, end: 6, text: '東京', content: { kind: 'word' as const, candidates: [{ item: 'tokyo', seen: [], link: 'tokyo/reading>sound' }] } };
  const segments = documentSegments(passage, [{ resource: 'one', blockId: 'a', start: 0, text: passage.text, tokens: [token] }]);
  const [head, tail] = [sliceSegments(segments, 0, 3), sliceSegments(segments, 3, 9)];
  assert.deepEqual(head.map(segment => segment.text), ['東']);
  assert.deepEqual(tail.map(segment => segment.text), ['京', 'へ']);
  assert.deepEqual([head[0].phrases[0].token, head[0].phrases[0].cut], [token, true]);
  assert.deepEqual(sliceSegments(segments, 0, 9), segments);
});

test('reading on keeps the open passage and lets go of what is far from it', () => {
  const window = (from: number, count: number): DocumentWindow => ({ source: { parserRevision: 'r' } as DocumentWindow['source'], firstOrdinal: from,
    blocks: Array.from({ length: count }, (_, index) => block(`p${from + index}`, 'x')),
    previous: from ? { parserRevision: 'r', resource: 'one', blockId: `p${from - 1}`, offset: 0 } : null,
    next: { parserRevision: 'r', resource: 'one', blockId: `p${from + count}`, offset: 0 } });
  let strip = window(0, 8);
  for (let from = 8; from < 1000; from += 64) strip = joinWindow(strip, window(from, 64), false, { parserRevision: 'r', resource: 'one', blockId: `p${from}`, offset: 0 });
  assert.ok(strip.blocks.length <= 257);
  assert.equal(strip.blocks[0].id, `p${strip.firstOrdinal}`);
  assert.equal(strip.previous?.blockId, `p${strip.firstOrdinal - 1}`);
  assert.equal(strip.next?.blockId, `p${strip.firstOrdinal + strip.blocks.length}`);
  const back = joinWindow(strip, window(strip.firstOrdinal - 64, 64), true, { parserRevision: 'r', resource: 'one', blockId: strip.blocks[0].id, offset: 0 });
  assert.equal(back.firstOrdinal, strip.firstOrdinal - 64);
  assert.equal(back.previous?.blockId, `p${back.firstOrdinal - 1}`);
});

test('two pages stand side by side only where each has room for a readable line', () => {
  const at = (width: number, letter = 24) => sheetFor({ width, height: 800 }, true, false, letter, letter * 1.6, false);
  assert.equal(at(1280).double, true);
  assert.equal(at(390).double, false);
  assert.equal(at(1000, 48).double, false);
  assert.ok(at(1280).sheet.width * 2 <= 1280);
  assert.equal(sheetFor({ width: 1280, height: 800 }, false, true, 24, 38, false).sheet.width, 1280);
});
